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
    fn sql(&mut self, _index: usize, _bytes: &mut [u8]) -> Result<u32, Fault> {
        Err(Fault {
            status: *b"30",
            fatal: true,
            message: "Caller lacks explicit shared SQL capability".into(),
        })
    }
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
/// Explicit combined-context ABI2; ABI1 layout remains unchanged.
#[repr(C)]
pub struct Context2 {
    base: Context,
    sql: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> u32,
}
#[derive(Debug)]
pub struct Report<T> {
    /// Raw foreign return. GnuCOBOL 3.2 INITIAL may clear RETURN-CODE on exit.
    pub returned: T,
    pub program_return: Option<i32>,
    pub steps: usize,
    pub sql_steps: usize,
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
    sql_steps: usize,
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
        sql_steps: 0,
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
        sql_steps: scope.sql_steps,
        faults: scope.faults,
    }
}
/// Same single borrowed capability for SQL and records; no second context/session.
/// Only the explicitly versioned combined program may use this entry.
pub fn with_io_sql<T>(
    program: &Program,
    io: &mut dyn Io,
    call: impl FnOnce(&mut Context2) -> T,
) -> Result<Report<T>, Diagnostic> {
    if program.sql().is_none() {
        return Err(error("COBRECSQL1 program required for context ABI2"));
    }
    let mut scope = Scope {
        program,
        io,
        steps: 0,
        sql_steps: 0,
        faults: vec![],
        failed: false,
        complete: None,
    };
    let mut context = Context2 {
        base: Context {
            version: 2,
            contract: program.contract.as_ptr(),
            contract_len: program.contract.len() as u32,
            data: (&mut scope as *mut Scope<'_>).cast(),
            step,
            finish,
        },
        sql: sql_step,
    };
    let returned = call(&mut context);
    Ok(Report {
        returned,
        program_return: scope.complete,
        steps: scope.steps,
        sql_steps: scope.sql_steps,
        faults: scope.faults,
    })
}
// SAFETY: exact ABI2 bridge, same-thread scope, exclusive live byte span.
unsafe extern "C" fn sql_step(data: *mut c_void, index: u32, record: *mut u8, len: u32) -> u32 {
    let scope = unsafe { &mut *data.cast::<Scope<'_>>() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        if scope.failed || scope.complete.is_some() || scope.steps >= 4096 {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: "Combined scope failed/completed or shared budget exhausted".into(),
            });
        }
        let program = scope.program.sql().ok_or_else(|| Fault {
            status: *b"30",
            fatal: true,
            message: "No SQL contract".into(),
        })?;
        if index as usize >= program.sql_program().instructions().len()
            || len as usize != program.record().record_len()
        {
            return Err(Fault {
                status: *b"39",
                fatal: true,
                message: "SQL span/index contract differs".into(),
            });
        }
        scope.steps += 1;
        scope.sql_steps += 1;
        let bytes = unsafe { std::slice::from_raw_parts_mut(record, len as usize) };
        let mut staged = bytes.to_vec();
        let code = scope.io.sql(index as usize, &mut staged)?;
        if code > 1 {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: format!("Shared SQL binding status {code}; no native copy-out"),
            });
        }
        bytes.copy_from_slice(&staged);
        Ok(code)
    }));
    match result {
        Ok(Ok(code)) => code,
        Ok(Err(fault)) => {
            scope.failed |= fault.fatal;
            scope.faults.push(fault);
            3
        }
        Err(_) => {
            scope.io.reject_uncertain();
            scope.failed = true;
            scope.faults.push(Fault {
                status: *b"30",
                fatal: true,
                message: "Rust unwind contained at combined callback; no replay".into(),
            });
            3
        }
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
        let values = match op {
            5 => scope.program.decode_key(bytes),
            6 | 7 => scope.program.decode(bytes, flags),
            _ => Ok(BTreeMap::new()),
        }
        .map_err(|e| Fault::local(*b"44", e.to_string()))?;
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
    fn keyed_read_ignores_unrelated_native_storage_but_validates_its_key() {
        struct KeySource {
            calls: usize,
            rejected: bool,
        }
        impl Io for KeySource {
            fn command(
                &mut self,
                op: u32,
                values: &BTreeMap<String, Option<String>>,
            ) -> Result<Outcome, Fault> {
                self.calls += 1;
                assert_eq!(op, 5);
                assert_eq!(
                    values,
                    &BTreeMap::from([("ORDNO".into(), Some("2".into()))])
                );
                Ok(Outcome {
                    status: *b"00",
                    record: Some(BTreeMap::from([
                        ("ORDNO".into(), Some("2".into())),
                        ("AMOUNT".into(), None),
                    ])),
                })
            }
            fn reject_uncertain(&mut self) {
                self.rejected = true;
            }
        }
        let p = program();
        let mut source = KeySource {
            calls: 0,
            rejected: false,
        };
        let mut bytes = vec![0xff; p.length()];
        bytes[..6].copy_from_slice(b"00002+");
        let before = bytes.clone();
        let mut flags = *b"BAD!!";
        let mut status = *b"??";
        let report = with_io(&p, &mut source, |c| unsafe {
            assert_eq!(
                (c.step)(
                    c.data,
                    5,
                    bytes.as_mut_ptr(),
                    25,
                    flags.as_mut_ptr(),
                    5,
                    status.as_mut_ptr(),
                ),
                0
            );
            (c.finish)(c.data, 0)
        });
        assert!(report.succeeded());
        assert_eq!(status, *b"00");
        assert_eq!(bytes, before); // NULL copy-out preserves the previous FD.
        assert_eq!(flags, *b"0001-");
        assert_eq!(source.calls, 1);
        assert!(!source.rejected);

        bytes[0] = b'?';
        let before = bytes.clone();
        let report = with_io(&p, &mut source, |c| unsafe {
            (c.step)(
                c.data,
                5,
                bytes.as_mut_ptr(),
                25,
                flags.as_mut_ptr(),
                5,
                status.as_mut_ptr(),
            )
        });
        assert_eq!(report.returned, 0);
        assert_eq!(status, *b"44");
        assert_eq!(bytes, before);
        assert_eq!(flags, *b"0001-");
        assert_eq!(source.calls, 1); // No dispatch with an invalid RECORD KEY.
        assert!(!source.rejected);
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
    #[test]
    fn combined_keyed_read_preserves_null_storage_without_dispatching_sql() {
        let p = Program::compile(
            include_str!("../../../cob400_compiler/tests/record_programs/scansql.cob"),
            Config::decode(include_bytes!(
                "../../../cob400_compiler/tests/record_programs/scansql.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let mut source = Source {
            row: BTreeMap::from([("ORDNO".into(), Some("2".into())), ("AMOUNT".into(), None)]),
            calls: 0,
            rejected: false,
        };
        let mut bytes = vec![0xff; p.length()];
        bytes[..6].copy_from_slice(b"00002+");
        let before = bytes.clone();
        let mut flags = *b"BAD!!";
        let mut status = *b"??";
        let report = with_io_sql(&p, &mut source, |c| unsafe {
            assert_eq!(
                (c.base.step)(
                    c.base.data,
                    5,
                    bytes.as_mut_ptr(),
                    bytes.len() as u32,
                    flags.as_mut_ptr(),
                    5,
                    status.as_mut_ptr(),
                ),
                0
            );
            (c.base.finish)(c.base.data, 0)
        })
        .unwrap();
        assert!(report.succeeded());
        assert_eq!(report.steps, 1);
        assert_eq!(report.sql_steps, 0);
        assert_eq!(status, *b"00");
        assert_eq!(bytes, before);
        assert_eq!(flags, *b"0001-");
        assert_eq!(source.calls, 1);
        assert!(!source.rejected);
    }
    #[test]
    fn combined_sql_errors_keep_entire_native_buffer_and_stop_record_dispatch() {
        struct Shared {
            records: usize,
            sql: usize,
        }
        impl Io for Shared {
            fn command(
                &mut self,
                _: u32,
                _: &BTreeMap<String, Option<String>>,
            ) -> Result<Outcome, Fault> {
                self.records += 1;
                Ok(Outcome {
                    status: *b"00",
                    record: None,
                })
            }
            fn reject_uncertain(&mut self) {}
            fn sql(&mut self, _: usize, bytes: &mut [u8]) -> Result<u32, Fault> {
                self.sql += 1;
                bytes.fill(b'X');
                Err(Fault {
                    status: *b"30",
                    fatal: true,
                    message: "synthetic unknown SQL receipt".into(),
                })
            }
        }
        let p = Program::compile(
            include_str!("../../../cob400_compiler/tests/record_programs/scansql.cob"),
            Config::decode(include_bytes!(
                "../../../cob400_compiler/tests/record_programs/scansql.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let sql = p.sql().unwrap();
        let frame = sql.sql_program().host_frame(&BTreeMap::new()).unwrap();
        let mut bytes = sql.encode_frame(&frame).unwrap();
        let before = bytes.clone();
        let mut io = Shared { records: 0, sql: 0 };
        let report = with_io_sql(&p, &mut io, |c| unsafe {
            assert_eq!(
                (c.sql)(c.base.data, 1, bytes.as_mut_ptr(), bytes.len() as u32),
                3
            );
            let mut record = vec![b'0'; p.length()];
            let mut flags = *b"0000+";
            let mut status = *b"??";
            assert_eq!(
                (c.base.step)(
                    c.base.data,
                    1,
                    record.as_mut_ptr(),
                    record.len() as u32,
                    flags.as_mut_ptr(),
                    5,
                    status.as_mut_ptr()
                ),
                1
            );
            (c.base.finish)(c.base.data, 1)
        })
        .unwrap();
        assert_eq!(bytes, before);
        assert_eq!(report.sql_steps, 1);
        assert_eq!(report.steps, 1);
        assert!(!report.succeeded());
        assert_eq!(report.program_return, Some(1));
        assert_eq!(io.sql, 1);
        assert_eq!(io.records, 0);
        let legacy = program();
        let mut called = false;
        assert!(
            with_io_sql(&legacy, &mut io, |_| {
                called = true;
                0
            })
            .is_err()
        );
        assert!(!called);
    }
}
