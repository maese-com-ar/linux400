//! Compiled RPG control flow over the existing in-process record adapter.
//! This is a Rust module contract, not a persistent PF/LF or installed runtime.
use super::{Decimal, SqlBinding};
use crate::{
    Class, Diagnostic, ExecutionLimits, Program, Span, Value, fail,
    io::{self, InputOperation, IoProgram, RecordFiles, Status},
    runtime,
    sql::HostFrame,
};
use std::collections::BTreeMap;

/// A key evaluated by the generated body, before dispatching record I/O.
#[derive(Clone)]
pub struct IoKey(Value);
impl IoKey {
    pub fn character(value: String) -> Self {
        Self(Value::Text(value))
    }
    pub fn decimal(value: Decimal) -> Self {
        Self(Value::Number(value.0))
    }
}
pub type IoEntry = fn(&mut IoContext<'_>, ExecutionLimits) -> Result<(), Diagnostic>;
#[derive(Clone)]
pub struct NativeIoProgram {
    metadata: IoProgram,
    contract: String,
    entry: IoEntry,
}
impl NativeIoProgram {
    /// Require the exact typed program used by the compiler for this module.
    pub fn new(metadata: &IoProgram, expected: &str, entry: IoEntry) -> Result<Self, Diagnostic> {
        let contract = metadata.native_contract();
        if contract != expected {
            return Err(fail(
                Span::START,
                "Native I/O module differs from its precompiled program; rebuild required",
            ));
        }
        Ok(Self {
            metadata: metadata.clone(),
            contract,
            entry,
        })
    }
    pub fn validate_program(&self, program: &IoProgram) -> Result<(), Diagnostic> {
        self.validate(&program.program)
    }
    fn validate(&self, program: &Program) -> Result<(), Diagnostic> {
        if self.contract
            != (IoProgram {
                program: program.clone(),
            })
            .native_contract()
        {
            return Err(fail(
                Span::START,
                "Native I/O entry and session program differ",
            ));
        }
        Ok(())
    }
    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        self.metadata.host_frame(inputs)
    }
    pub(crate) fn execute(
        &self,
        program: &Program,
        frame: &mut HostFrame,
        limits: ExecutionLimits,
        files: &mut dyn RecordFiles,
    ) -> Result<(), Diagnostic> {
        self.validate(program)?;
        runtime::validate_frame(program, frame)?;
        runtime::Budget::new(limits)?;
        let mut context = IoContext {
            program,
            instructions: io::instructions(program).into_iter().cloned().collect(),
            frame,
            files,
        };
        (self.entry)(&mut context, limits)
    }
}

pub struct IoContext<'a> {
    program: &'a Program,
    instructions: Vec<InputOperation>,
    frame: &'a mut HostFrame,
    files: &'a mut dyn RecordFiles,
}
impl IoContext<'_> {
    pub fn character(&self, name: &str) -> Result<String, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Text(v)) => Ok(v.clone()),
            _ => Err(fail(Span::START, "Native I/O global CHAR not found")),
        }
    }
    pub fn decimal(&self, name: &str) -> Result<Decimal, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Number(v)) => Ok(Decimal(*v)),
            _ => Err(fail(Span::START, "Native I/O global number not found")),
        }
    }
    pub fn indicator(&self, name: &str) -> Result<bool, Diagnostic> {
        match self.frame.inner.values.get(name) {
            Some(Value::Boolean(v)) => Ok(*v),
            _ => Err(fail(Span::START, "Native I/O global IND not found")),
        }
    }
    pub fn status(&self, file: &str, status: Status) -> Result<bool, Diagnostic> {
        if !self.program.files.contains_key(file) {
            return Err(fail(Span::START, "Native I/O status file is not declared"));
        }
        Ok(self.files.status(file, status))
    }
    pub fn scope(
        &self,
        name: Option<&str>,
        bindings: &[SqlBinding],
    ) -> Result<IoScope, Diagnostic> {
        runtime::Scope::native(self.program, name, bindings).map(IoScope)
    }
    /// Preserve completed scalar assignments on ordinary RPG errors, like the
    /// interpreter. No rollback, resource operation or implicit rewind occurs.
    pub fn write_globals(&mut self, bindings: &[SqlBinding]) -> Result<(), Diagnostic> {
        let scope = runtime::Scope::native(self.program, None, bindings)?;
        self.frame.inner.values = scope.global_values(self.program, self.frame);
        Ok(())
    }
}
pub struct IoScope(runtime::Scope);
impl IoScope {
    pub fn operate(
        &mut self,
        context: &mut IoContext<'_>,
        index: usize,
        keys: &[IoKey],
    ) -> Result<(), Diagnostic> {
        let instruction = context
            .instructions
            .get(index)
            .ok_or_else(|| fail(Span::START, "Native I/O instruction index out of range"))?;
        operate(
            &mut self.0,
            context.program,
            context.frame,
            context.files,
            instruction,
            keys,
        )
    }
}
pub(super) fn operate(
    scope: &mut runtime::Scope,
    program: &Program,
    frame: &mut HostFrame,
    files: &mut dyn RecordFiles,
    instruction: &InputOperation,
    keys: &[IoKey],
) -> Result<(), Diagnostic> {
    if keys.len() != instruction.key.len()
        || keys.iter().zip(&instruction.key).any(|(value, expr)| {
            !matches!(
                (&value.0, expr.class),
                (Value::Text(_), Class::Text) | (Value::Number(_), Class::Number)
            )
        })
    {
        return Err(fail(
            instruction.span,
            "Native I/O key arguments differ from typed instruction",
        ));
    }
    runtime::dispatch_record(
        program,
        frame,
        scope,
        files,
        instruction,
        keys.iter().map(|key| key.0.clone()).collect(),
    )
}

#[cfg(test)]
mod local_scope_tests {
    use super::*;
    use crate::io::InputFile;
    use l400_format_bindings::{Kind, RecordBinding};
    use l400_prtf::Values;

    fn wrong_scope(context: &mut IoContext<'_>, _: ExecutionLimits) -> Result<(), Diagnostic> {
        let mut global = context.scope(None, &[])?;
        global.operate(context, 0, &[])
    }

    #[test]
    fn native_record_operand_in_a_different_scope_fails_before_cursor_or_data_changes() {
        let p = IoProgram::compile("**free\ndcl-f Orders usage(*input);P();dcl-proc P;dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;read Orders Row;end-proc;").unwrap();
        let layout = RecordBinding::compile(
            Kind::Printer,
            include_str!("../../examples/record_input.dds"),
            "LINE",
        )
        .unwrap();
        let row = layout
            .encode(&Values::from([
                ("DEPT".into(), "A".into()),
                ("ID".into(), "1".into()),
                ("AMOUNT".into(), "2.50".into()),
            ]))
            .unwrap();
        let binding = p
            .bind_file_scoped("Orders", Some("P"), "Row", &layout, &[])
            .unwrap();
        let mut session = p
            .bind_inputs(vec![
                InputFile::from_records(&binding, std::slice::from_ref(&row)).unwrap(),
            ])
            .unwrap();
        let mut frame = p.host_frame(&BTreeMap::new()).unwrap();
        let native = NativeIoProgram::new(&p, &p.native_contract(), wrong_scope).unwrap();
        let before = session.file_status("Orders").unwrap();
        let error = session.execute_native(&native, &mut frame).unwrap_err();
        assert!(error.message.contains("active procedure scope"), "{error}");
        assert_eq!(session.file_status("Orders").unwrap(), before);
        assert_eq!(session.records("Orders").unwrap(), [row]);
        // The failed wrong-scope dispatch did not consume the first row.
        session.execute(&mut frame).unwrap();
        assert!(!session.file_status("Orders").unwrap().eof);
        session.execute(&mut frame).unwrap();
        assert!(session.file_status("Orders").unwrap().eof);
    }
}
