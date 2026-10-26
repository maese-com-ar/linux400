//! Explicit session resources; never a transaction or cursor operation in Drop.
use crate::{Completion, Driver, Effect, Failure, Origin, Request, Session, SqlState};
use l400_rpg_frontend::sql::{HostFrame, Mode, RowBinding, SqlPlan};
use std::{fmt, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionState {
    Idle,
    Active,
    Failed,
    /// Driver cannot provide a reliable current transaction state.
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transaction {
    Begin,
    Commit,
    Rollback,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionCompletion {
    pub operation: Transaction,
    pub state: SqlState,
    pub transaction: TransactionState,
    pub backend: String,
}
/// Generated identifier, never caller SQL. Scoped to one exclusively owned driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CursorName(pub(crate) u64);
impl fmt::Display for CursorName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "l400_sql_cursor_{}", self.0)
    }
}
/// Opaque session-bound handle; cloning it does not create or advance a cursor.
#[derive(Debug, Clone)]
pub struct Cursor {
    pub(crate) owner: Arc<()>,
    pub(crate) name: CursorName,
}
pub(crate) fn unsupported<T>() -> Result<T, Failure> {
    Err(local(
        SqlState::UNSUPPORTED,
        "Driver does not support explicit transaction/cursor operations",
    ))
}
fn local(state: SqlState, text: &str) -> Failure {
    Failure::new(Some(state), Origin::Session, Effect::NotSent, text)
}
fn unexpected() -> Failure {
    Failure::new(
        Some(SqlState::PROTOCOL),
        Origin::Session,
        Effect::Unknown,
        "Driver acknowledged an operation with an incompatible transaction state",
    )
}
impl<D: Driver> Session<D> {
    /// Metadata only; this does not dispatch SQL, infer autocommit or change state.
    pub fn transaction_state(&self) -> TransactionState {
        if self.is_usable() {
            self.driver.transaction_state()
        } else {
            TransactionState::Unknown
        }
    }
    pub fn transaction(
        &mut self,
        operation: Transaction,
    ) -> Result<TransactionCompletion, Failure> {
        let result = self.transaction_inner(operation);
        self.finish(result)
    }
    fn transaction_inner(
        &mut self,
        operation: Transaction,
    ) -> Result<TransactionCompletion, Failure> {
        self.available()?;
        let state = self.driver.transaction_state();
        match (operation, state) {
            (_, TransactionState::Unknown) => return unsupported(),
            (Transaction::Begin, TransactionState::Idle)
            | (Transaction::Commit, TransactionState::Active)
            | (Transaction::Rollback, TransactionState::Active | TransactionState::Failed) => (),
            (Transaction::Begin, _) => {
                return Err(local(
                    SqlState::ACTIVE_TRANSACTION,
                    "Nested BEGIN is unsupported; transaction unchanged",
                ));
            }
            (_, TransactionState::Idle) => {
                return Err(local(
                    SqlState::NO_TRANSACTION,
                    "No active transaction; no control command sent",
                ));
            }
            (_, TransactionState::Failed) => {
                return Err(local(
                    SqlState::FAILED_TRANSACTION,
                    "Failed transaction requires an explicit ROLLBACK; COMMIT was not sent",
                ));
            }
        }
        self.driver.transaction(operation)?;
        let expected = match operation {
            Transaction::Begin => TransactionState::Active,
            _ => TransactionState::Idle,
        };
        if self.driver.transaction_state() != expected {
            return Err(unexpected());
        }
        Ok(TransactionCompletion {
            operation,
            state: SqlState::SUCCESS,
            transaction: expected,
            backend: self.backend().into(),
        })
    }
    pub(crate) fn active(&self) -> Result<(), Failure> {
        self.available()?;
        match self.driver.transaction_state() {
            TransactionState::Active => Ok(()),
            TransactionState::Idle => Err(local(
                SqlState::NO_TRANSACTION,
                "Cursor operations require an explicit active transaction",
            )),
            TransactionState::Failed => Err(local(
                SqlState::FAILED_TRANSACTION,
                "Transaction failed; no cursor operation sent",
            )),
            TransactionState::Unknown => unsupported(),
        }
    }
    /// Open a SELECT INTO plan as a forward-only WITHOUT HOLD cursor. Parameters
    /// are bound once now; its INTO schema is used atomically for each fetch.
    pub fn open_cursor(&mut self, plan: &SqlPlan, frame: &HostFrame) -> Result<Cursor, Failure> {
        let result = self.open_inner(plan, frame);
        self.finish(result)
    }
    fn open_inner(&mut self, plan: &SqlPlan, frame: &HostFrame) -> Result<Cursor, Failure> {
        self.active()?;
        if !matches!(plan.mode(), Mode::SelectInto | Mode::CursorSelect) {
            return Err(local(
                SqlState::ARGUMENT,
                "Only SELECT plans can define this cursor",
            ));
        }
        if self.cursors.len() + self.raw_cursors.len() >= 64 {
            return Err(local(
                SqlState::LIMIT,
                "At most 64 open cursors per session",
            ));
        }
        let (query, parameters) = self.prepare(plan, frame)?;
        let name = CursorName(self.next_cursor);
        self.next_cursor = self
            .next_cursor
            .checked_add(1)
            .ok_or_else(|| local(SqlState::LIMIT, "Cursor identifier space exhausted"))?;
        self.driver.open_cursor(
            name,
            Request {
                query: query.trim(),
                parameters: &parameters,
                mode: plan.mode(),
                expected_columns: plan.targets().len(),
                limits: self.limits,
            },
        )?;
        if self.driver.transaction_state() != TransactionState::Active {
            return Err(unexpected());
        }
        self.cursors.insert(name, plan.clone());
        Ok(Cursor {
            owner: self.owner.clone(),
            name,
        })
    }
    pub(crate) fn has_cursor(&self, cursor: &Cursor) -> bool {
        Arc::ptr_eq(&self.owner, &cursor.owner) && self.cursors.contains_key(&cursor.name)
    }
    fn cursor_plan(&self, cursor: &Cursor) -> Result<SqlPlan, Failure> {
        if !Arc::ptr_eq(&self.owner, &cursor.owner) {
            return Err(local(
                SqlState::CURSOR,
                "Cursor belongs to a different session",
            ));
        }
        self.cursors
            .get(&cursor.name)
            .cloned()
            .ok_or_else(|| local(SqlState::CURSOR, "Cursor closed or transaction ended"))
    }
    /// FETCH NEXT only. A completed fetch advances even if host conversion fails;
    /// hosts remain unchanged, and no retry/refetch is performed implicitly.
    pub fn fetch_next(
        &mut self,
        cursor: &Cursor,
        frame: &mut HostFrame,
    ) -> Result<Completion, Failure> {
        let result = self.fetch_inner(cursor, frame);
        self.finish(result)
    }
    /// FETCH into a schema from the precompiled FETCH statement. Parameters of
    /// the declared query are still captured only by OPEN.
    pub fn fetch_next_into(
        &mut self,
        cursor: &Cursor,
        output: &RowBinding,
        frame: &mut HostFrame,
    ) -> Result<Completion, Failure> {
        let result = (|| {
            self.available()?;
            let plan = self.cursor_plan(cursor)?.for_fetch(output).map_err(|e| {
                Failure::new(
                    Some(SqlState::ARGUMENT),
                    Origin::HostBinding,
                    Effect::NotSent,
                    e.to_string(),
                )
            })?;
            self.fetch_plan(cursor, &plan, frame)
        })();
        self.finish(result)
    }
    fn fetch_inner(
        &mut self,
        cursor: &Cursor,
        frame: &mut HostFrame,
    ) -> Result<Completion, Failure> {
        self.available()?;
        let plan = self.cursor_plan(cursor)?;
        self.fetch_plan(cursor, &plan, frame)
    }
    fn fetch_plan(
        &mut self,
        cursor: &Cursor,
        plan: &SqlPlan,
        frame: &mut HostFrame,
    ) -> Result<Completion, Failure> {
        self.active()?;
        if plan.targets().is_empty() {
            return Err(local(
                SqlState::ARGUMENT,
                "FETCH requires a nonempty INTO list",
            ));
        }
        if plan.targets().len() > self.limits.columns {
            return Err(local(
                SqlState::LIMIT,
                "FETCH INTO exceeds the session column limit",
            ));
        }
        plan.validate_output_frame(frame).map_err(|e| {
            Failure::new(
                Some(SqlState::DATA),
                Origin::HostBinding,
                Effect::NotSent,
                e.to_string(),
            )
        })?;
        let reply = self
            .driver
            .fetch_cursor(cursor.name, plan.targets().len(), self.limits)?;
        if self.driver.transaction_state() != TransactionState::Active {
            return Err(unexpected());
        }
        self.complete(plan, frame, reply)
    }
    pub fn close_cursor(&mut self, cursor: &Cursor) -> Result<Completion, Failure> {
        let result = self.close_inner(cursor);
        self.finish(result)
    }
    fn close_inner(&mut self, cursor: &Cursor) -> Result<Completion, Failure> {
        self.available()?;
        self.cursor_plan(cursor)?;
        self.active()?;
        self.driver.close_cursor(cursor.name)?;
        if self.driver.transaction_state() != TransactionState::Active {
            return Err(unexpected());
        }
        self.cursors.remove(&cursor.name);
        Ok(Completion {
            state: SqlState::SUCCESS,
            affected_rows: 0,
            rows_assigned: 0,
            backend: self.backend().into(),
        })
    }
}
