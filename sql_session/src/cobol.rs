//! Scoped COBSQL2 dispatch for a real compiled COBOL caller. No installed runtime.
use crate::{Cursor, Driver, Embedded, Failure, Session, StepCompletion};
use l400_rpg_frontend::cobol_sql::CobolSqlProgram;
use std::{
    collections::BTreeMap,
    ffi::c_void,
    marker::PhantomData,
    panic::{AssertUnwindSafe, catch_unwind},
};

/// C layout shared with generated bridge. Fields cannot be constructed by safe callers.
#[repr(C)]
pub struct Context {
    abi_version: u32,
    contract: *const u8,
    contract_length: u32,
    data: *mut c_void,
    step: unsafe extern "C" fn(*mut c_void, u32, *mut u8, u32) -> u32,
}
/// Borrowed same-thread context, valid only inside `with_cobol`'s closure.
pub struct NativeContext<'a> {
    raw: Context,
    _borrow: PhantomData<&'a mut ()>,
}
impl NativeContext<'_> {
    /// Passing this to foreign code is unsafe: do not retain, transfer threads,
    /// reenter dispatch, mutate the context, or supply invalid/aliased record spans.
    pub fn as_ptr(&self) -> *const Context {
        &self.raw
    }
}
#[derive(Debug)]
pub struct Step {
    pub index: usize,
    pub result: Result<StepCompletion, Failure>,
}
#[derive(Debug)]
pub struct Report<T> {
    pub returned: T,
    pub steps: Vec<Step>,
    /// Bridge/host errors are separate from backend statement results.
    pub local_errors: Vec<String>,
    /// Explicit handoff; no CLOSE/COMMIT/ROLLBACK on return or Drop.
    pub open_cursors: BTreeMap<String, Cursor>,
}
pub struct Binding<'a, D> {
    program: &'a CobolSqlProgram,
    binding: Embedded<'a, D>,
    steps: Vec<Step>,
    errors: Vec<String>,
    unavailable: bool,
}
impl<'a, D: Driver> Binding<'a, D> {
    pub fn new(program: &'a CobolSqlProgram, session: &'a mut Session<D>) -> Self {
        Self {
            program,
            binding: session.bind_program(program.sql_program()),
            steps: vec![],
            errors: vec![],
            unavailable: false,
        }
    }
    pub fn step(&mut self, index: usize, bytes: &mut [u8]) -> u32 {
        if self.unavailable {
            return 3;
        }
        step_buffer(self, index, bytes)
    }
    pub fn execute_command<C>(&mut self, command: C) -> Result<D::Output, Failure>
    where
        D: crate::CommandDriver<C>,
    {
        self.binding.execute_command(command)
    }
    pub fn is_usable(&self) -> bool {
        !self.unavailable && self.binding.session.is_usable()
    }
    pub fn transaction_state(&self) -> crate::TransactionState {
        self.binding.session.transaction_state()
    }
    pub fn reject_uncertain(&mut self) {
        self.unavailable = true;
        self.binding.session.reject_uncertain();
    }
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    pub fn local_errors(&self) -> &[String] {
        &self.errors
    }
    pub fn into_report<T>(self, returned: T) -> Report<T> {
        Report {
            returned,
            steps: self.steps,
            local_errors: self.errors,
            open_cursors: self.binding.into_cursors(),
        }
    }
}
/// Uses precisely the supplied session. No connect/commit/rollback/retry/close is
/// added by the bridge. The callback closure invokes the compiled program's ABI.
pub fn with_cobol<D: Driver, T>(
    program: &CobolSqlProgram,
    session: &mut Session<D>,
    call: impl FnOnce(&NativeContext<'_>) -> T,
) -> Report<T> {
    let contract = program.contract();
    let mut state = Binding::new(program, session);
    let context = NativeContext {
        raw: Context {
            abi_version: 1,
            contract: contract.as_ptr(),
            contract_length: contract.len() as u32,
            data: (&mut state as *mut Binding<'_, D>).cast(),
            step: dispatch::<D>,
        },
        _borrow: PhantomData,
    };
    let returned = call(&context);
    state.into_report(returned)
}
unsafe extern "C" fn dispatch<D: Driver>(
    data: *mut c_void,
    index: u32,
    record: *mut u8,
    length: u32,
) -> u32 {
    if data.is_null() {
        return 3;
    }
    // SAFETY: generated bridge forwards the scoped caller-owned context unchanged.
    let state = unsafe { &mut *data.cast::<Binding<'_, D>>() };
    if state.unavailable {
        return 3;
    }
    // A Rust unwind must never cross the C ABI. This is boundary containment,
    // not a replay or recovery mechanism; the session is unavailable afterward.
    match catch_unwind(AssertUnwindSafe(|| {
        step(state, index as usize, record, length as usize)
    })) {
        Ok(code) => code,
        Err(_) => {
            state.unavailable = true;
            state.binding.session.usable = false;
            state.binding.session.cursors.clear();
            state
                .errors
                .push("Rust unwind contained at foreign-call boundary; session unavailable".into());
            3
        }
    }
}
fn step<D: Driver>(
    state: &mut Binding<'_, D>,
    index: usize,
    record: *mut u8,
    length: usize,
) -> u32 {
    let local = |state: &mut Binding<'_, D>, message: String| {
        state.errors.push(message);
        2
    };
    if record.is_null() || length != state.program.record().record_len() {
        return local(state, "Invalid COBSQL2 record span".into());
    }
    if index >= state.program.sql_program().instructions().len() {
        return local(state, "Invalid COBSQL2 instruction index".into());
    }
    // SAFETY: foreign caller guarantees exclusive writable storage of `length`
    // bytes, valid for this call; shape is checked above before constructing view.
    let bytes = unsafe { std::slice::from_raw_parts_mut(record, length) };
    step_buffer(state, index, bytes)
}
fn step_buffer<D: Driver>(state: &mut Binding<'_, D>, index: usize, bytes: &mut [u8]) -> u32 {
    let outcome = record_step(state.program, index, bytes, |i, f| state.binding.step(i, f));
    if let Some(step) = outcome.step {
        state.steps.push(step);
    }
    if let Some(error) = outcome.local_error {
        state.errors.push(error);
    }
    outcome.code
}
/// Pure COBSQL2 buffer boundary shared by retained Session and checked resource
/// ports. The callback dispatches one typed instruction, never another session.
pub struct RecordStep {
    pub code: u32,
    pub step: Option<Step>,
    pub local_error: Option<String>,
}
pub fn record_step(
    program: &CobolSqlProgram,
    index: usize,
    bytes: &mut [u8],
    dispatch: impl FnOnce(
        usize,
        &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<StepCompletion, Failure>,
) -> RecordStep {
    let local = |message| RecordStep {
        code: 2,
        step: None,
        local_error: Some(message),
    };
    if bytes.len() != program.record().record_len() {
        return local("Invalid COBSQL2 record span".into());
    }
    if index >= program.sql_program().instructions().len() {
        return local("Invalid COBSQL2 instruction index".into());
    }
    let mut frame = match program.decode_frame(bytes) {
        Ok(frame) => frame,
        Err(e) => return local(e.to_string()),
    };
    let result = dispatch(index, &mut frame);
    let sqlstate = match &result {
        Ok(c) => c.sqlstate(),
        Err(e) => e.state,
    };
    if let Some(s) = sqlstate
        && let Err(e) = frame.set(program.sqlstate_alias(), s.as_str())
    {
        return RecordStep {
            code: 2,
            step: Some(Step { index, result }),
            local_error: Some(e.to_string()),
        };
    }
    let output = program.encode_frame(&frame);
    let code = u32::from(result.is_err());
    let step = Some(Step { index, result });
    match output {
        Ok(output) => {
            bytes.copy_from_slice(&output);
            RecordStep {
                code,
                step,
                local_error: None,
            }
        }
        Err(e) => RecordStep {
            code: 3,
            step,
            local_error: Some(format!("COBSQL2 output binding after dispatch: {e}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostType, Reply, Request};
    use std::collections::BTreeMap;
    struct NoDispatch;
    impl Driver for NoDispatch {
        fn backend(&self) -> &str {
            "no-dispatch"
        }
        fn placeholder(&self, _: usize, _: HostType) -> Result<String, Failure> {
            unreachable!("must not bind malformed record")
        }
        fn execute(&mut self, _: Request<'_>) -> Result<Reply, Failure> {
            unreachable!("must not execute malformed record")
        }
    }
    #[test]
    fn invalid_record_index_and_signed_indicator_never_dispatch_or_mutate_bytes() {
        let program = CobolSqlProgram::precompile(
            include_str!("../../rpg_frontend/examples/sql_hosts.cob"),
            "CSQL",
        )
        .unwrap();
        let frame = program.sql_program().host_frame(&BTreeMap::new()).unwrap();
        let original = program.encode_frame(&frame).unwrap();
        let mut session = Session::new(NoDispatch);
        let report = with_cobol(&program, &mut session, |c| {
            let mut bytes = original.clone();
            bytes[0] ^= 1;
            let saved = bytes.clone();
            let invoke = |i, b: &mut [u8]| unsafe {
                (c.raw.step)(c.raw.data, i, b.as_mut_ptr(), b.len() as u32)
            };
            assert_eq!(invoke(0, &mut bytes), 2);
            assert_eq!(bytes, saved);
            let mut bytes = original.clone();
            assert_eq!(invoke(999, &mut bytes), 2);
            assert_eq!(bytes, original);
            let mut bytes = original.clone();
            let field = &program.record().fields()[2];
            let offset = field.offset();
            bytes[offset..offset + 2].copy_from_slice(&5u16.to_le_bytes());
            bytes[offset + 2..offset + 7].copy_from_slice(b"32768");
            let saved = bytes.clone();
            assert_eq!(invoke(0, &mut bytes), 2);
            assert_eq!(bytes, saved);
        });
        assert!(report.steps.is_empty());
        assert_eq!(report.local_errors.len(), 3);
        assert!(session.is_usable());
    }
}
