use super::wire::*;
use l400_rpg_frontend::sql::{HostType, Mode};
use l400_sql_session::{self as sql, Driver, Effect, Failure, Origin, SqlState};
/// An explicitly supplied transport. Tests can use in-process state; no endpoint discovery.
pub trait Transport {
    fn exchange(&mut self, request: &Request) -> Result<Envelope, String>;
}
pub struct InheritedJob {
    descriptor: std::ffi::OsString,
}
impl InheritedJob {
    pub fn configured() -> Result<Self, Failure> {
        let descriptor=std::env::var_os("L400_RUNTIME_FD").ok_or_else(||local("08003","COBOL SQL requires the inherited authenticated job channel; no new socket or database connection opened"))?;
        Ok(Self { descriptor })
    }
}
impl Transport for InheritedJob {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        let response = crate::ffi::execute_inherited_command(
            &self.descriptor,
            "RUNSQL",
            &arguments(r).map_err(|e| e.message)?,
        )
        .map_err(|e| e.to_string())?;
        if response.version != crate::service::PROTOCOL_VERSION
            || !response.succeeded()
            || !response.tables.is_empty()
        {
            return Err(format!(
                "Job SQL command did not acknowledge an outcome: {} {}",
                response.code, response.message
            ));
        }
        decode(&response.message).map_err(|e| e.message)
    }
}
pub struct JobDriver<T> {
    transport: T,
    scope: u64,
    state: Tx,
    usable: bool,
    observed_cursors: Option<std::collections::BTreeSet<String>>,
}
/// Opaque parked wire state, never a new SQL context or a reset/reconnect API.
/// No Clone/Deserialize and no operations while the transport is absent.
pub(crate) struct ParkedDriver {
    scope: u64,
    state: Tx,
    usable: bool,
    observed_cursors: Option<std::collections::BTreeSet<String>>,
}
impl ParkedDriver {
    pub(crate) fn attach<T: Transport>(self, transport: T) -> JobDriver<T> {
        JobDriver {
            transport,
            scope: self.scope,
            state: self.state,
            usable: self.usable,
            observed_cursors: self.observed_cursors,
        }
    }
}
fn local(state: &str, m: impl Into<String>) -> Failure {
    Failure::new(
        SqlState::parse(state).ok(),
        Origin::Session,
        Effect::NotSent,
        m,
    )
}
fn lost(m: impl Into<String>) -> Failure {
    Failure::new(None, Origin::Transport, Effect::Unknown, m)
}
fn tx(s: Tx) -> sql::TransactionState {
    match s {
        Tx::Idle => sql::TransactionState::Idle,
        Tx::Active => sql::TransactionState::Active,
        Tx::Failed => sql::TransactionState::Failed,
        Tx::Unknown => sql::TransactionState::Unknown,
    }
}
impl<T: Transport> JobDriver<T> {
    pub fn new(transport: T) -> Result<Self, Failure> {
        let mut d = Self {
            transport,
            scope: 0,
            state: Tx::Unknown,
            usable: true,
            observed_cursors: None,
        };
        if !matches!(d.send(Op::Status)?, Reply::Status) {
            return Err(lost("Job SQL status reply missing"));
        }
        if d.state == Tx::Unknown {
            return Err(local("0A000", "Job SQL transaction metadata unavailable"));
        }
        Ok(d)
    }
    pub(crate) fn park(self) -> (ParkedDriver, T) {
        (
            ParkedDriver {
                scope: self.scope,
                state: self.state,
                usable: self.usable,
                observed_cursors: self.observed_cursors,
            },
            self.transport,
        )
    }
    pub(crate) fn context_scope(&self) -> u64 {
        self.scope
    }
    pub fn into_transport(self) -> T {
        self.transport
    }
    fn send(&mut self, operation: Op) -> Result<Reply, Failure> {
        if !self.usable {
            return Err(local(
                "08003",
                "Job SQL driver ended; no request/replay sent",
            ));
        }
        let status = matches!(operation, Op::Status);
        let r = Request {
            version: VERSION,
            scope: self.scope,
            operation,
        };
        encode(&r).map_err(|e| e.failure().unwrap_or_else(lost))?;
        let result = (|| {
            let e = self.transport.exchange(&r).map_err(lost)?;
            if e.version != VERSION
                || e.backend != BACKEND
                || (e.scope == 0 && (!status || e.result.is_ok()))
                || (!status && e.scope != self.scope)
            {
                return Err(lost("Job SQL reply version/backend/context mismatch"));
            }
            self.scope = e.scope;
            self.state = e.transaction;
            self.usable = e.usable;
            if !e.usable && e.result.is_ok() {
                return Err(lost("Job SQL result has unavailable session"));
            }
            match e.result {
                Ok(reply) => {
                    if let Some(live) = &mut self.observed_cursors {
                        match &r.operation {
                            Op::Open { cursor, .. } => {
                                live.insert(cursor.clone());
                            }
                            Op::Close { cursor } => {
                                live.remove(cursor);
                            }
                            _ => (),
                        }
                        if self.state == Tx::Idle || matches!(r.operation, Op::Transaction(_)) {
                            live.clear();
                        }
                    }
                    Ok(reply)
                }
                Err(e) => Err(e.failure().map_err(lost)?),
            }
        })();
        if matches!(&result,Err(e) if e.effect==Effect::Unknown) {
            self.usable = false;
            self.state = Tx::Unknown;
        }
        result
    }
    fn request(r: sql::Request<'_>) -> Query {
        Query {
            sql: r.query.into(),
            parameters: r.parameters.iter().map(|p| p.text.clone()).collect(),
            rows: matches!(r.mode, Mode::SelectInto | Mode::CursorSelect),
            columns: r.expected_columns,
            bounds: Bounds {
                columns: r.limits.columns,
                cell_bytes: r.limits.cell_bytes,
                result_bytes: r.limits.result_bytes.min(131072),
            },
        }
    }
    fn reply(&mut self, reply: Reply, bounds: &Bounds) -> Result<sql::Reply, Failure> {
        if let Err(e) = validate_reply(&reply, bounds) {
            self.usable = false;
            return Err(e.failure().map_err(lost)?);
        }
        match reply {
            Reply::Command { affected_rows } => Ok(sql::Reply::Command { affected_rows }),
            Reply::Rows { columns, rows } => Ok(sql::Reply::Rows { columns, rows }),
            _ => {
                self.usable = false;
                Err(lost("Unexpected job SQL result kind"))
            }
        }
    }
    fn control_reply(&mut self, reply: Reply) -> Result<(), Failure> {
        if matches!(reply, Reply::Command { affected_rows: 0 }) {
            Ok(())
        } else {
            self.usable = false;
            Err(lost("Unexpected job SQL control reply"))
        }
    }
}
impl<T: Transport> Driver for JobDriver<T> {
    fn backend(&self) -> &str {
        BACKEND
    }
    fn is_usable(&self) -> bool {
        self.usable
    }
    fn transaction_state(&self) -> sql::TransactionState {
        if self.usable {
            tx(self.state)
        } else {
            sql::TransactionState::Unknown
        }
    }
    fn cursor_is_open(&self, name: sql::CursorName) -> bool {
        self.observed_cursors
            .as_ref()
            .is_none_or(|live| live.contains(&name.to_string()))
    }
    fn placeholder(&self, n: usize, kind: HostType) -> Result<String, Failure> {
        if !(1..=256).contains(&n) {
            return Err(local("22023", "Invalid parameter ordinal"));
        }
        let base = format!("(${n}::text)");
        Ok(match kind {
            HostType::Character(_) => base,
            HostType::Decimal { .. } => format!("{base}::numeric"),
            HostType::SmallInt => format!("{base}::smallint"),
            HostType::Boolean => format!("{base}::boolean"),
        })
    }
    fn execute(&mut self, r: sql::Request<'_>) -> Result<sql::Reply, Failure> {
        let q = Self::request(r);
        q.validate().map_err(|e| e.failure().unwrap_or_else(lost))?;
        let b = q.bounds.clone();
        let rows = q.rows;
        let columns = q.columns;
        let reply = self.send(Op::Execute(q))?;
        if !matches!(&reply,Reply::Rows{columns:c,..} if rows && *c==columns)
            && !matches!(&reply,Reply::Command{..} if !rows)
        {
            self.usable = false;
            return Err(lost("Job SQL result mode/width mismatch"));
        }
        self.reply(reply, &b)
    }
    fn transaction(&mut self, c: sql::Transaction) -> Result<(), Failure> {
        let c = match c {
            sql::Transaction::Begin => Control::Begin,
            sql::Transaction::Commit => Control::Commit,
            sql::Transaction::Rollback => Control::Rollback,
        };
        let r = self.send(Op::Transaction(c))?;
        let expected = if c == Control::Begin {
            Tx::Active
        } else {
            Tx::Idle
        };
        if self.state != expected {
            self.usable = false;
            return Err(lost(
                "Job SQL control did not acknowledge expected transaction state",
            ));
        }
        self.control_reply(r)
    }
    fn open_cursor(&mut self, c: sql::CursorName, r: sql::Request<'_>) -> Result<(), Failure> {
        let q = Self::request(r);
        q.validate().map_err(|e| e.failure().unwrap_or_else(lost))?;
        let expected = q.columns;
        let limit = q.bounds.columns;
        match self.send(Op::Open {
            cursor: c.to_string(),
            query: q,
        })? {
            Reply::Opened { columns }
                if columns > 0 && columns <= limit && (expected == 0 || columns == expected) =>
            {
                Ok(())
            }
            _ => {
                self.usable = false;
                Err(lost("Job SQL OPEN acknowledgement mismatch"))
            }
        }
    }
    fn fetch_cursor(
        &mut self,
        c: sql::CursorName,
        columns: usize,
        l: sql::Limits,
    ) -> Result<sql::Reply, Failure> {
        let b = Bounds {
            columns: l.columns,
            cell_bytes: l.cell_bytes,
            result_bytes: l.result_bytes.min(131072),
        };
        let r = self.send(Op::Fetch {
            cursor: c.to_string(),
            columns,
            bounds: b.clone(),
        })?;
        if !matches!(&r,Reply::Rows{columns:c,..} if *c==columns) {
            self.usable = false;
            return Err(lost("Job SQL FETCH result kind/width mismatch"));
        }
        self.reply(r, &b)
    }
    fn close_cursor(&mut self, c: sql::CursorName) -> Result<(), Failure> {
        let r = self.send(Op::Close {
            cursor: c.to_string(),
        })?;
        self.control_reply(r)
    }
}

impl<T: Transport> JobDriver<T> {
    pub(crate) fn command(
        &mut self,
        command: &str,
        raw: &str,
    ) -> Result<crate::service::CommandOutput, Failure>
    where
        T: super::commands::CommandTransport,
    {
        if !self.usable || self.state == Tx::Unknown {
            return Err(local(
                "08003",
                "Shared data session unavailable; no command sent",
            ));
        }
        if !super::commands::handles(command) {
            return Err(local("0A000", "Not a shared data command; no command sent"));
        }
        let result = (|| {
            let ack = self
                .transport
                .command(self.scope, command, raw)
                .map_err(|f| f.failure().unwrap_or_else(lost))?;
            let live: std::collections::BTreeSet<_> = ack.cursors.iter().cloned().collect();
            if ack.scope != self.scope
                || live.len() != ack.cursors.len()
                || live.len() > 64
                || live.iter().any(|n| cursor(n).is_err())
                || (ack.transaction == Tx::Idle && !live.is_empty())
            {
                return Err(lost("Shared data acknowledgement scope/cursors mismatch"));
            }
            self.state = ack.transaction;
            self.usable = ack.usable && ack.transaction != Tx::Unknown;
            self.observed_cursors = Some(live);
            if !self.usable {
                return Err(lost(
                    "Shared data outcome unavailable; inspect effects; no replay",
                ));
            }
            ack.result.map_err(|f| f.failure().unwrap_or_else(lost))
        })();
        if matches!(&result, Err(e) if e.effect == Effect::Unknown) {
            self.usable = false;
            self.state = Tx::Unknown;
        }
        result
    }
}
