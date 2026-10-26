//! One program's declared SQL names over the caller's opaque session-owned handles.
//! No CLOSE/transaction/retry on Drop, no adoption of foreign or ended handles.
use super::{Commands, Diagnostic, invalid};
use l400_rpg_frontend::sql::{
    HostFrame, InstructionKind as I, SqlInstruction, SqlPlan, SqlProgram,
};
use l400_sql_session::{Cursor, SqlState};
use std::collections::BTreeMap;
pub(super) struct Program {
    instructions: Vec<SqlInstruction>,
    declarations: BTreeMap<String, SqlPlan>,
    open: BTreeMap<String, Cursor>,
    status: Option<String>,
}
impl Program {
    pub fn new(p: &SqlProgram, status: Option<&str>) -> Result<Self, Diagnostic> {
        if let Some(h) = status {
            p.validate_global_status_host(h)?;
        }
        let instructions: Vec<_> = p.instructions().into_iter().cloned().collect();
        let declarations = instructions
            .iter()
            .filter_map(|i| match i.kind() {
                I::DeclareCursor { name, query } => Some((name.clone(), query.clone())),
                _ => None,
            })
            .collect();
        Ok(Self {
            instructions,
            declarations,
            open: BTreeMap::new(),
            status: status.map(str::to_owned),
        })
    }
    pub fn execute<C: Commands + ?Sized>(
        &mut self,
        caller: &mut C,
        i: &SqlInstruction,
        frame: &mut HostFrame,
    ) -> Result<(), Diagnostic> {
        if !self.instructions.iter().any(|s| {
            s.line() == i.line() && s.column() == i.column() && format!("{s:?}") == format!("{i:?}")
        }) {
            return Err(invalid("SQL instruction not owned by this RPG binding"));
        }
        // Transaction changes outside this body are observed; never adopt/reopen.
        let mut ended = Vec::new();
        for (n, c) in &self.open {
            if !caller.owns_sql(c)? {
                ended.push(n.clone());
            }
        }
        for n in ended {
            self.open.remove(&n);
        }
        let state = match i.kind() {
            I::DeclareCursor { .. } => None,
            I::Statement(_) | I::Transaction(_) => caller.sql(i, frame)?,
            I::OpenCursor { name } => {
                if self.open.contains_key(name) {
                    return Err(invalid(
                        "SQLSTATE24000: cursor already open; explicit CLOSE required",
                    ));
                }
                let p = self
                    .declarations
                    .get(name)
                    .ok_or_else(|| invalid("SQLSTATE24000: declaration unavailable"))?;
                let c = caller.open_sql(p, frame)?;
                self.open.insert(name.clone(), c);
                Some(SqlState::SUCCESS)
            }
            I::FetchCursor { name, output } => {
                let c = self.open.get(name).ok_or_else(|| {
                    invalid("SQLSTATE24000: cursor closed, foreign or transaction ended")
                })?;
                Some(caller.fetch_sql(c, output, frame)?.state)
            }
            I::CloseCursor { name } => {
                let c = self
                    .open
                    .get(name)
                    .ok_or_else(|| invalid("SQLSTATE24000: cursor is not open in this program"))?;
                caller.close_sql(c)?;
                self.open.remove(name);
                Some(SqlState::SUCCESS)
            }
        };
        if let (Some(h), Some(s)) = (&self.status, state) {
            frame.set(h, s.as_str())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpg_records::tests::caller_fixture;
    use l400_sql_session::Transaction;
    fn program() -> SqlProgram {
        SqlProgram::precompile("**free\ndcl-s Price packed(18:2) inz(99.25);dcl-s N int(5);dcl-s State char(5);exec sql declare C cursor for select amount from cursor_fixture;exec sql open C;exec sql fetch C into :Price:N;exec sql close C;exec sql commit;").unwrap()
    }
    #[test]
    fn duplicate_closed_foreign_and_ended_handles_fail_before_cursor_dispatch() {
        let p = program();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let ops = p.instructions();
        let (mut session, data) = caller_fixture();
        session.transaction(Transaction::Begin).unwrap();
        let mut b = Program::new(&p, Some("STATE")).unwrap();
        b.execute(&mut session, ops[0], &mut f).unwrap();
        b.execute(&mut session, ops[1], &mut f).unwrap();
        let count = data.trace().len();
        assert!(
            b.execute(&mut session, ops[1], &mut f)
                .unwrap_err()
                .message
                .contains("24000")
        );
        assert_eq!(data.trace().len(), count);
        b.execute(&mut session, ops[3], &mut f).unwrap();
        let count = data.trace().len();
        assert!(b.execute(&mut session, ops[2], &mut f).is_err());
        assert_eq!(data.trace().len(), count);
        b.execute(&mut session, ops[1], &mut f).unwrap();
        session.transaction(Transaction::Commit).unwrap();
        let count = data.trace().len();
        assert!(b.execute(&mut session, ops[2], &mut f).is_err());
        assert_eq!(data.trace().len(), count);
        session.transaction(Transaction::Begin).unwrap();
        b.execute(&mut session, ops[1], &mut f).unwrap();
        let (mut foreign, other) = caller_fixture();
        foreign.transaction(Transaction::Begin).unwrap();
        let count = other.trace().len();
        assert!(b.execute(&mut foreign, ops[2], &mut f).is_err());
        assert_eq!(other.trace().len(), count);
    }
    #[test]
    fn null_without_indicator_preserves_every_host_and_does_not_replay_fetch() {
        let p=SqlProgram::precompile("**free\ndcl-s Price packed(18:2) inz(99.25);exec sql declare C cursor for select amount from cursor_fixture;exec sql open C;exec sql fetch C into :Price;").unwrap();
        let ops = p.instructions();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        let (mut s, data) = caller_fixture();
        s.transaction(Transaction::Begin).unwrap();
        let mut b = Program::new(&p, None).unwrap();
        b.execute(&mut s, ops[1], &mut f).unwrap();
        b.execute(&mut s, ops[2], &mut f).unwrap();
        assert_eq!(f.text("PRICE").unwrap(), "71.25");
        let count = data.trace().len();
        let e = b.execute(&mut s, ops[2], &mut f).unwrap_err();
        assert!(e.to_string().contains("22002"));
        assert_eq!(f.text("PRICE").unwrap(), "71.25");
        assert_eq!(data.trace().len(), count + 1);
        assert_eq!(
            s.transaction_state(),
            l400_sql_session::TransactionState::Active
        );
    }
}
