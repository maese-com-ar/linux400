//! One body, one caller port. No second SQL session or automatic transactions.
use super::*;
use crate::sql::{BodyError, InstructionKind, SqlInstruction, SqlProgram};
use std::cell::RefCell;
pub trait SqlPort: Port {
    fn sql(
        &mut self,
        instruction: &SqlInstruction,
        frame: &mut HostFrame,
    ) -> Result<(), Diagnostic>;
}
pub struct SqlRecordProgram {
    sql: SqlProgram,
    records: RecordProgram,
}
impl SqlProgram {
    /// Explicit shared record/SQL profile. Cursor SQL remains outside this finite
    /// profile; reject it before opening a record, even in unreachable branches.
    pub fn bind_record_port(
        &self,
        bindings: Vec<FileBinding>,
    ) -> Result<SqlRecordProgram, Diagnostic> {
        if self.program.files.is_empty() || crate::sql::instructions(&self.program).is_empty() {
            return Err(fail(
                Span::START,
                "Shared SQL/record body requires both profiles",
            ));
        }
        for i in self.instructions() {
            if !matches!(
                i.kind(),
                InstructionKind::Statement(_) | InstructionKind::Transaction(_)
            ) {
                return Err(fail(
                    i.span(),
                    "SQL cursors require an explicit shared cursor binding; no effects",
                ));
            }
        }
        let records = IoProgram {
            program: self.program.clone(),
        }
        .bind_port_profile(bindings, true)?;
        Ok(SqlRecordProgram {
            sql: self.clone(),
            records,
        })
    }
}
struct Loan<'a, 'p, P: ?Sized>(&'a RefCell<&'p mut P>);
impl<P: SqlPort + ?Sized> Port for Loan<'_, '_, P> {
    fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        self.0
            .try_borrow_mut()
            .map_err(|_| fail(Span::START, "Caller port busy"))?
            .prepare(files)
    }
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Diagnostic> {
        self.0
            .try_borrow_mut()
            .map_err(|_| fail(Span::START, "Caller port busy"))?
            .execute(request)
    }
    fn reject_uncertain(&mut self) {
        if let Ok(mut p) = self.0.try_borrow_mut() {
            p.reject_uncertain();
        }
    }
}
impl SqlRecordProgram {
    pub fn files(&self) -> &[File] {
        self.records.files()
    }
    pub fn host_frame(&self, values: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        self.sql.host_frame(values)
    }
    pub fn execute<P: SqlPort + ?Sized>(
        &self,
        frame: &mut HostFrame,
        port: &mut P,
        limits: crate::ExecutionLimits,
    ) -> Result<(), BodyError<Diagnostic>> {
        self.run(None, frame, port, limits)
    }
    pub fn execute_native<P: SqlPort + ?Sized>(
        &self,
        native: &crate::native::NativeSqlProgram,
        frame: &mut HostFrame,
        port: &mut P,
        limits: crate::ExecutionLimits,
    ) -> Result<(), BodyError<Diagnostic>> {
        native.validate_program(&self.sql)?;
        self.run(Some(native), frame, port, limits)
    }
    fn run<P: SqlPort + ?Sized>(
        &self,
        native: Option<&crate::native::NativeSqlProgram>,
        frame: &mut HostFrame,
        port: &mut P,
        limits: crate::ExecutionLimits,
    ) -> Result<(), BodyError<Diagnostic>> {
        runtime::validate_frame(&self.sql.program, frame)?;
        runtime::Budget::new(limits)?;
        let shared = RefCell::new(port);
        let mut loan = Loan(&shared);
        let mut records = self.records.borrowed(&mut loan)?;
        let mut sql = |i: &SqlInstruction, f: &mut HostFrame| {
            shared
                .try_borrow_mut()
                .map_err(|_| fail(i.span(), "Caller port busy"))?
                .sql(i, f)
        };
        if let Some(native) = native {
            native.execute_borrowed(frame, &mut records, limits, &mut sql)
        } else {
            runtime::execute_sql_records(
                &self.sql.program,
                frame,
                limits,
                Some(&mut records),
                &mut sql,
            )
        }
    }
}

#[cfg(test)]
mod tests;
