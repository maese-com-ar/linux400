//! Checked service resource access for a linked RPG body. Every SQL/record
//! request consumes the existing shared budget and revalidates A3/E2.
use super::*;
use crate::rpg_records::Commands;
use l400_rpg_frontend::{
    Diagnostic,
    sql::{InstructionKind as I, SqlInstruction, TransactionControl as T},
};
fn diagnostic(e: impl std::fmt::Display) -> Diagnostic {
    Diagnostic {
        line: 1,
        column: 1,
        message: e.to_string(),
    }
}
struct Caller<'a, 'b, 'c, S>(&'a mut Context<'b, 'c, S>);
impl<S> Commands for Caller<'_, '_, '_, S> {
    fn state(&mut self) -> Result<sql::TransactionState, Diagnostic> {
        self.0.transaction_state().map_err(diagnostic)
    }
    fn record(&mut self, raw: &str) -> Result<crate::service::CommandOutput, Diagnostic> {
        self.0
            .access(true, None, |r| r.record(raw))
            .map_err(diagnostic)
    }
    fn reject(&mut self) {
        // Fail-closed local state reduction is unconditional, including after
        // budget exhaustion/revocation. It sends no command and grants nothing.
        self.0.inner.budget.rejected = true;
        if let Some(access) = self.0.inner.resources {
            let _ = access.reject_record();
        }
    }
    fn open_sql(
        &mut self,
        p: &l400_rpg_frontend::sql::SqlPlan,
        f: &HostFrame,
    ) -> Result<sql::Cursor, Diagnostic> {
        self.0.open_cursor(p, f).map_err(diagnostic)
    }
    fn fetch_sql(
        &mut self,
        c: &sql::Cursor,
        o: &l400_rpg_frontend::sql::RowBinding,
        f: &mut HostFrame,
    ) -> Result<sql::Completion, Diagnostic> {
        self.0.fetch_into(c, o, f).map_err(diagnostic)
    }
    fn close_sql(&mut self, c: &sql::Cursor) -> Result<(), Diagnostic> {
        self.0.close_cursor(c).map(|_| ()).map_err(diagnostic)
    }
    fn owns_sql(&mut self, c: &sql::Cursor) -> Result<bool, Diagnostic> {
        self.0.owns_cursor(c).map_err(diagnostic)
    }
    fn sql(
        &mut self,
        i: &SqlInstruction,
        f: &mut HostFrame,
    ) -> Result<Option<sql::SqlState>, Diagnostic> {
        match i.kind() {
            I::Statement(p) => self.0.sql(p, f).map(|c| Some(c.state)),
            I::Transaction(t) => self
                .0
                .transaction(match t {
                    T::Begin => sql::Transaction::Begin,
                    T::Commit => sql::Transaction::Commit,
                    T::Rollback => sql::Transaction::Rollback,
                })
                .map(|c| Some(c.state)),
            _ => return Err(diagnostic("Shared cursor SQL outside this record profile")),
        }
        .map_err(diagnostic)
    }
}
impl<S> Context<'_, '_, S> {
    pub(in crate::service) fn with_rpg_record_commands<R>(
        &mut self,
        body: impl FnOnce(&mut dyn Commands) -> Result<R, String>,
    ) -> Result<R, String> {
        body(&mut Caller(self))
    }
}
