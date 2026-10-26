use super::*;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
};
#[derive(Debug, Clone)]
pub struct Fault {
    pub status: [u8; 2],
    pub fatal: bool,
    pub message: String,
}
impl Fault {
    pub fn local(status: [u8; 2], message: impl Into<String>) -> Self {
        Self {
            status,
            fatal: false,
            message: message.into(),
        }
    }
}
pub struct Outcome {
    pub status: [u8; 2],
    pub record: Option<BTreeMap<String, Option<String>>>,
}
/// Trusted adapter over the existing caller, not a connection factory. OPEN and
/// CLOSE are explicit operations; returning/dropping never cleans up effects.
pub trait Io {
    fn command(
        &mut self,
        op: u32,
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<Outcome, Fault>;
    fn reject_uncertain(&mut self);
}
#[repr(C)]
pub struct Context {
    version: u32,
    contract: *const u8,
    contract_len: u32,
    data: *mut c_void,
    finish: unsafe extern "C" fn(*mut c_void, i32) -> u32,
    step: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32, *mut u8, u32, *mut u8) -> u32,
}
#[derive(Debug)]
pub struct Report<T> {
    /// Raw foreign return. GnuCOBOL 3.2 INITIAL may clear RETURN-CODE on exit.
    pub returned: T,
    pub program_return: Option<i32>,
    pub steps: usize,
    pub faults: Vec<Fault>,
}
impl<T> Report<T> {
    pub fn succeeded(&self) -> bool {
        self.program_return == Some(0) && !self.faults.iter().any(|f| f.fatal)
    }
}
struct Scope<'a> {
    program: &'a Program,
    io: &'a mut dyn Io,
    steps: usize,
    faults: Vec<Fault>,
    failed: bool,
    complete: Option<i32>,
}
/// Borrowed synchronous native callback scope. Native code must obey the exact
/// generated ABI: same thread, no retention/reentry/aliasing/unwind, live spans.
/// This scope neither initializes libcob nor creates/adopts any job or session.
pub fn with_io<T>(
    program: &Program,
    io: &mut dyn Io,
    call: impl FnOnce(&mut Context) -> T,
) -> Report<T> {
    let mut scope = Scope {
        program,
        io,
        steps: 0,
        faults: vec![],
        failed: false,
        complete: None,
    };
    let mut ctx = Context {
        version: 1,
        contract: program.contract.as_ptr(),
        contract_len: program.contract.len() as u32,
        data: (&mut scope as *mut Scope<'_>).cast(),
        step,
        finish,
    };
    let returned = call(&mut ctx);
    Report {
        returned,
        program_return: scope.complete,
        steps: scope.steps,
        faults: scope.faults,
    }
}
// SAFETY: same scoped native caller as step; no access to file resources here.
unsafe extern "C" fn finish(data: *mut c_void, value: i32) -> u32 {
    let scope = unsafe { &mut *data.cast::<Scope<'_>>() };
    if scope.complete.is_some() || value < 0 {
        scope.failed = true;
        scope.faults.push(Fault {
            status: *b"30",
            fatal: true,
            message: "Repeated/invalid native completion".into(),
        });
        return 1;
    }
    scope.complete = Some(value);
    0
}
// SAFETY: only the generated bridge under with_io invokes this callback. Native
// callers are responsible for aligned, distinct live buffers of these lengths.
unsafe extern "C" fn step(
    data: *mut c_void,
    op: u32,
    record: *mut u8,
    len: u32,
    flags: *mut u8,
    flen: u32,
    status: *mut u8,
) -> u32 {
    let scope = unsafe { &mut *data.cast::<Scope<'_>>() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        if scope.failed || scope.complete.is_some() || scope.steps >= 4096 {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: "Native file scope failed or step budget exhausted".into(),
            });
        }
        scope.steps += 1;
        if len as usize != scope.program.length || flen as usize != scope.program.flags_length() {
            return Err(Fault {
                status: *b"39",
                fatal: true,
                message: "Native span contract differs".into(),
            });
        }
        let bytes = unsafe { std::slice::from_raw_parts_mut(record, len as usize) };
        let flags = unsafe { std::slice::from_raw_parts_mut(flags, flen as usize) };
        let values = if op >= 5 {
            scope
                .program
                .decode(bytes, flags)
                .map_err(|e| Fault::local(*b"44", e.to_string()))?
        } else {
            BTreeMap::new()
        };
        let out = scope.io.command(op, &values)?;
        if let Some(row) = out.record {
            if !matches!(op, 4 | 5) || out.status != *b"00" {
                scope.io.reject_uncertain();
                return Err(Fault {
                    status: *b"30",
                    fatal: true,
                    message: "Unexpected native record reply".into(),
                });
            }
            let (staged, mask) = scope.program.encode(&row, bytes).map_err(|e| {
                scope.io.reject_uncertain();
                Fault {
                    status: *b"39",
                    fatal: true,
                    message: e.to_string(),
                }
            })?;
            bytes.copy_from_slice(&staged);
            flags.copy_from_slice(&mask);
        } else if matches!(op, 4 | 5) && out.status == *b"00" {
            scope.io.reject_uncertain();
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: "Successful read lacks record".into(),
            });
        }
        Ok(out.status)
    }));
    let (code, rc) = match result {
        Ok(Ok(code)) => (code, 0),
        Ok(Err(fault)) => {
            let code = fault.status;
            let fatal = fault.fatal;
            scope.faults.push(fault);
            scope.failed |= fatal;
            (code, u32::from(fatal))
        }
        Err(_) => {
            scope.io.reject_uncertain();
            scope.failed = true;
            scope.faults.push(Fault {
                status: *b"30",
                fatal: true,
                message: "Native file callback panicked; no replay".into(),
            });
            (*b"30", 1)
        }
    };
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), status, 2) };
    rc
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Source {
        row: BTreeMap<String, Option<String>>,
        calls: usize,
        rejected: bool,
    }
    impl Io for Source {
        fn command(
            &mut self,
            _: u32,
            _: &BTreeMap<String, Option<String>>,
        ) -> Result<Outcome, Fault> {
            self.calls += 1;
            Ok(Outcome {
                status: *b"00",
                record: Some(self.row.clone()),
            })
        }
        fn reject_uncertain(&mut self) {
            self.rejected = true;
        }
    }
    fn program() -> Program {
        Program::compile(
            include_str!("../../../cob400_compiler/tests/record_programs/scanrec.cob"),
            Config::decode(include_bytes!(
                "../../../cob400_compiler/tests/record_programs/scanrec.json"
            ))
            .unwrap(),
        )
        .unwrap()
    }
    #[test]
    fn invalid_read_never_copies_any_field_or_indicator() {
        let p = program();
        let mut source = Source {
            row: BTreeMap::from([
                ("ORDNO".into(), Some("9".into())),
                ("AMOUNT".into(), Some("1.005".into())),
            ]),
            calls: 0,
            rejected: false,
        };
        let mut bytes = b"00001+900719925474099203+".to_vec();
        let before = bytes.clone();
        let mut flags = *b"0001-";
        let mut status = *b"??";
        let r = with_io(&p, &mut source, |c| unsafe {
            (c.step)(
                c.data,
                4,
                bytes.as_mut_ptr(),
                25,
                flags.as_mut_ptr(),
                5,
                status.as_mut_ptr(),
            )
        });
        assert_eq!(r.returned, 1);
        assert_eq!(status, *b"39");
        assert_eq!(bytes, before);
        assert_eq!(flags, *b"0001-");
        assert!(source.rejected);
        assert_eq!(source.calls, 1);
    }
    #[test]
    fn bad_write_indicator_is_not_sent_and_null_read_preserves_field() {
        let p = program();
        let mut source = Source {
            row: BTreeMap::from([("ORDNO".into(), Some("2".into())), ("AMOUNT".into(), None)]),
            calls: 0,
            rejected: false,
        };
        let mut bytes = b"00001+900719925474099203+".to_vec();
        let mut flags = *b"0002+";
        let mut status = *b"??";
        let r = with_io(&p, &mut source, |c| unsafe {
            (c.step)(
                c.data,
                6,
                bytes.as_mut_ptr(),
                25,
                flags.as_mut_ptr(),
                5,
                status.as_mut_ptr(),
            )
        });
        assert_eq!(r.returned, 0);
        assert_eq!(status, *b"44");
        assert_eq!(source.calls, 0);
        let r = with_io(&p, &mut source, |c| unsafe {
            (c.step)(
                c.data,
                4,
                bytes.as_mut_ptr(),
                25,
                flags.as_mut_ptr(),
                5,
                status.as_mut_ptr(),
            )
        });
        assert_eq!(r.returned, 0);
        assert_eq!(status, *b"00");
        assert_eq!(&bytes[..6], b"00002+");
        assert_eq!(&bytes[6..], b"900719925474099203+");
        assert_eq!(flags, *b"0001-");
        assert_eq!(source.calls, 1);
    }
    #[test]
    fn missing_or_repeated_completion_never_means_success() {
        let p = program();
        let mut source = Source {
            row: BTreeMap::new(),
            calls: 0,
            rejected: false,
        };
        let report = with_io(&p, &mut source, |_| 0);
        assert_eq!(report.returned, 0);
        assert!(!report.succeeded());
        assert_eq!(report.program_return, None);
        let report = with_io(&p, &mut source, |c| unsafe {
            assert_eq!((c.finish)(c.data, 0), 0);
            assert_eq!((c.finish)(c.data, 0), 1);
            0
        });
        assert_eq!(report.program_return, Some(0));
        assert!(!report.succeeded());
        assert_eq!(source.calls, 0);
        let report = with_io(&p, &mut source, |c| unsafe { (c.finish)(c.data, 17) });
        assert_eq!(report.program_return, Some(17));
        assert!(!report.succeeded());
    }
}
