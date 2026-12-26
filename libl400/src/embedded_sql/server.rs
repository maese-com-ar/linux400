//! Pure request/resource state machine; a backend borrows an already owned job.
use super::wire::*;
use std::collections::BTreeMap;
pub trait Backend {
    fn record(&mut self, _raw: &str) -> Result<Reply, Fault> {
        Err(Fault::local("0A000", "Record capability unavailable"))
    }
    fn transaction_state(&mut self) -> Result<Tx, Fault>;
    fn usable(&self) -> bool;
    fn execute(&mut self, query: &Query) -> Result<Reply, Fault>;
    fn transaction(&mut self, control: Control) -> Result<(), Fault>;
    fn open(&mut self, name: &str, query: &Query) -> Result<usize, Fault>;
    fn fetch(&mut self, name: &str, columns: usize, bounds: &Bounds) -> Result<Reply, Fault>;
    fn close(&mut self, name: &str) -> Result<(), Fault>;
}
#[derive(Default)]
pub struct Server {
    issued: u64,
    cursors: BTreeMap<(u64, String), usize>,
}
fn actual_name(scope: u64, cursor: &str) -> String {
    format!(
        "l400_cobsql_{scope}_{}",
        cursor.strip_prefix("l400_sql_cursor_").unwrap()
    )
}
impl Server {
    #[cfg(test)]
    pub(super) fn issued_for_test(&self) -> u64 {
        self.issued
    }

    pub(crate) fn check_scope(&self, scope: u64) -> Result<(), Fault> {
        if scope == 0 || scope > self.issued {
            Err(Fault::local("24000", "Unknown SQL scope; not sent"))
        } else {
            Ok(())
        }
    }
    /// Observe effects of an explicit command, without issuing a new scope or
    /// cleaning up backend resources. Names are filtered against owned portals.
    pub(crate) fn observe_command(
        &mut self,
        scope: u64,
        state: Tx,
        live: Option<&std::collections::BTreeSet<String>>,
    ) -> Result<Vec<String>, Fault> {
        self.check_scope(scope)?;
        if state == Tx::Idle {
            self.cursors.clear();
        }
        if let Some(live) = live {
            self.cursors
                .retain(|(s, c), _| live.contains(&actual_name(*s, c)));
        }
        Ok(self
            .cursors
            .keys()
            .filter(|(s, _)| *s == scope)
            .map(|(_, c)| c.clone())
            .collect())
    }
    pub fn dispatch(&mut self, backend: &mut impl Backend, request: Request) -> Envelope {
        let mut state = Tx::Unknown;
        let mut scope = request.scope;
        let result = (|| {
            if request.version != VERSION {
                return Err(Fault::local("0A000", "Unsupported job SQL wire version"));
            }
            state = backend.transaction_state()?;
            if state == Tx::Idle {
                self.cursors.clear();
            }
            if !backend.usable() {
                return Err(Fault::unknown("Job SQL connection unavailable"));
            }
            if matches!(request.operation, Op::Status) {
                if scope != 0 {
                    return Err(Fault::local("22023", "New SQL context requires scope0"));
                }
                self.issued = self
                    .issued
                    .checked_add(1)
                    .ok_or_else(|| Fault::local("54000", "SQL context identifier exhausted"))?;
                scope = self.issued;
                return Ok(Reply::Status);
            }
            if scope == 0 || scope > self.issued {
                return Err(Fault::local(
                    "24000",
                    "SQL context belongs to another job or is unknown",
                ));
            }
            match &request.operation {
                Op::Record { raw } => {
                    record_request(raw)?;
                    let result = backend.record(raw)?;
                    validate_record(&result)?;
                    Ok(result)
                }
                Op::Execute(q) => {
                    q.validate()?;
                    if q.rows && q.columns == 0 {
                        return Err(Fault::local("07002", "SELECT INTO requires output columns"));
                    }
                    let r = backend.execute(q)?;
                    validate_reply(&r, &q.bounds)?;
                    Ok(r)
                }
                Op::Transaction(c) => {
                    match (c, state) {
                        (Control::Begin, Tx::Idle)
                        | (Control::Commit, Tx::Active)
                        | (Control::Rollback, Tx::Active | Tx::Failed) => (),
                        (_, Tx::Unknown) => {
                            return Err(Fault::local("0A000", "Transaction state unavailable"));
                        }
                        (Control::Begin, _) => {
                            return Err(Fault::local("25001", "Nested transaction unsupported"));
                        }
                        (_, Tx::Idle) => {
                            return Err(Fault::local("25P01", "No active transaction"));
                        }
                        _ => return Err(Fault::local("25P02", "Explicit rollback required")),
                    };
                    backend.transaction(*c)?;
                    self.cursors.clear();
                    Ok(Reply::Command { affected_rows: 0 })
                }
                Op::Open {
                    cursor: c,
                    query: q,
                } => {
                    active(state)?;
                    cursor(c)?;
                    q.validate()?;
                    if !q.rows
                        || self.cursors.contains_key(&(scope, c.clone()))
                        || self.cursors.len() >= 64
                    {
                        return Err(Fault::local("24000", "Invalid, duplicate or excess cursor"));
                    }
                    let columns = backend.open(&actual_name(scope, c), q)?;
                    if columns == 0 || columns > q.bounds.columns {
                        return Err(Fault::unknown("Backend opened incompatible cursor"));
                    }
                    self.cursors.insert((scope, c.clone()), columns);
                    Ok(Reply::Opened { columns })
                }
                Op::Fetch {
                    cursor: c,
                    columns,
                    bounds,
                } => {
                    active(state)?;
                    cursor(c)?;
                    bounds.validate()?;
                    let actual = self.cursors.get(&(scope, c.clone())).ok_or_else(|| {
                        Fault::local("24000", "Cursor not owned by this SQL context")
                    })?;
                    if *columns != *actual {
                        return Err(Fault::local(
                            "07002",
                            "FETCH output width differs; cursor not advanced",
                        ));
                    }
                    let r = backend.fetch(&actual_name(scope, c), *columns, bounds)?;
                    validate_reply(&r, bounds)?;
                    Ok(r)
                }
                Op::Close { cursor: c } => {
                    active(state)?;
                    cursor(c)?;
                    if !self.cursors.contains_key(&(scope, c.clone())) {
                        return Err(Fault::local(
                            "24000",
                            "Cursor not owned by this SQL context",
                        ));
                    }
                    backend.close(&actual_name(scope, c))?;
                    self.cursors.remove(&(scope, c.clone()));
                    Ok(Reply::Command { affected_rows: 0 })
                }
                Op::Status => unreachable!(),
            }
        })();
        let mut result = result;
        // Metadata failure ends the context; independently reported statement failures keep their SQLSTATE/origin/effect.
        if !matches!(request.operation, Op::Status) {
            match backend.transaction_state() {
                Ok(s) => {
                    state = s;
                    if s == Tx::Idle {
                        self.cursors.clear();
                    }
                }
                Err(e) => {
                    state = Tx::Unknown;
                    result = Err(match result {
                        Err(mut prior) => {
                            prior.message = Fault::unknown(format!(
                                "Transaction metadata unavailable: {}; original diagnostic: {}",
                                e.message, prior.message
                            ))
                            .message;
                            prior
                        }
                        Ok(_) => Fault::unknown(format!(
                            "Job transaction state unavailable after operation: {}",
                            e.message
                        )),
                    });
                }
            }
        }
        let usable = state != Tx::Unknown
            && backend.usable()
            && !matches!(&result,Err(e) if e.effect=="Unknown");
        let mut reply = Envelope {
            version: VERSION,
            scope,
            backend: BACKEND.into(),
            transaction: state,
            usable,
            result,
        };
        if encode(&reply).is_err() {
            reply.usable = false;
            reply.result = Err(Fault::unknown(
                "Job SQL result exceeds wire bound; inspect effects before any explicit retry",
            ));
        }
        reply
    }
}
fn active(state: Tx) -> Result<(), Fault> {
    match state {
        Tx::Active => Ok(()),
        Tx::Failed => Err(Fault::local("25P02", "Explicit rollback required")),
        Tx::Idle => Err(Fault::local(
            "25P01",
            "Cursor requires an explicit transaction",
        )),
        Tx::Unknown => Err(Fault::local("0A000", "Transaction state unavailable")),
    }
}
