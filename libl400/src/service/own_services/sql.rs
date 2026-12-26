//! Authenticated caller's structured RUNSQL BIND over the same retained facade.
//! Cursor aliases cannot forge/adopt native handles. No second STATUS/connection,
//! transaction cleanup, replay, inferred database backend or untyped result schema.
use super::*;
use crate::embedded_sql::wire::{self, Op};
use l400_rpg_frontend::sql::{HostType, Mode, Parameter};
use l400_sql_session as sql;
fn fault(f: sql::Failure) -> wire::Fault {
    let mut message = f.message;
    if message.len() > 8192 {
        let mut n = 8192;
        while !message.is_char_boundary(n) {
            n -= 1;
        }
        message.truncate(n);
    }
    wire::Fault {
        state: f.state.map(|s| s.to_string()),
        origin: format!("{:?}", f.origin),
        effect: format!("{:?}", f.effect),
        message,
    }
}
fn fail(f: wire::Fault) -> sql::Failure {
    f.failure().unwrap_or_else(|_| {
        sql::Failure::new(
            None,
            sql::Origin::Session,
            sql::Effect::NotSent,
            "Invalid local SQL fault",
        )
    })
}
fn parameters(q: &wire::Query) -> Vec<Parameter> {
    q.parameters
        .iter()
        .enumerate()
        .map(|(n, p)| Parameter {
            host: format!("P{}", n + 1),
            kind: HostType::Character(65536),
            text: p.clone(),
        })
        .collect()
}
fn limits(b: &wire::Bounds) -> sql::Limits {
    sql::Limits {
        columns: b.columns,
        cell_bytes: b.cell_bytes,
        result_bytes: b.result_bytes,
    }
}
fn request<'a>(q: &'a wire::Query, p: &'a [Parameter]) -> sql::Request<'a> {
    sql::Request {
        query: &q.sql,
        parameters: p,
        mode: if q.rows {
            Mode::SelectInto
        } else {
            Mode::Insert
        },
        expected_columns: q.columns,
        limits: limits(&q.bounds),
    }
}
fn tx(s: sql::TransactionState) -> wire::Tx {
    match s {
        sql::TransactionState::Idle => wire::Tx::Idle,
        sql::TransactionState::Active => wire::Tx::Active,
        sql::TransactionState::Failed => wire::Tx::Failed,
        sql::TransactionState::Unknown => wire::Tx::Unknown,
    }
}
fn result(r: sql::Reply) -> wire::Reply {
    match r {
        sql::Reply::Command { affected_rows } => wire::Reply::Command { affected_rows },
        sql::Reply::Rows { columns, rows } => wire::Reply::Rows { columns, rows },
    }
}
impl Job {
    pub(super) fn wire_sql(
        &mut self,
        session: &mut Session,
        r: wire::Request,
    ) -> io::Result<wire::Envelope> {
        if r.version != wire::VERSION {
            return Err(invalid("Unsupported shared SQL protocol"));
        }
        wire::encode(&r).map_err(|e| invalid(e.message))?;
        // Reject malformed shapes before opening even the caller facade.
        let validation = match &r.operation {
            Op::Record { raw } => wire::record_request(raw),
            Op::Execute(q) => q.validate(),
            Op::Open { cursor, query } => wire::cursor(cursor).and_then(|_| query.validate()),
            Op::Fetch { cursor, bounds, .. } => {
                wire::cursor(cursor).and_then(|_| bounds.validate())
            }
            Op::Close { cursor } => wire::cursor(cursor),
            _ => Ok(()),
        };
        let validation = validation.err().or_else(|| {
            if !matches!(r.operation, Op::Status) && self.sql_scope.is_none() {
                Some(wire::Fault::local(
                    "08003",
                    "Shared SQL STATUS required; no context adoption",
                ))
            } else {
                None
            }
        });
        if let Some(fault) = validation {
            if self.sql_scope.is_none() {
                return Ok(wire::Envelope {
                    version: wire::VERSION,
                    scope: 0,
                    backend: wire::BACKEND.into(),
                    transaction: wire::Tx::Unknown,
                    usable: false,
                    result: Err(fault),
                });
            }
            return self
                .with_sql(session, |s| {
                    Ok(wire::Envelope {
                        version: wire::VERSION,
                        scope: s.driver().context_scope(),
                        backend: s.backend().into(),
                        transaction: tx(s.transaction_state()),
                        usable: s.is_usable(),
                        result: Err(fault),
                    })
                })
                .map_err(invalid);
        }
        let mut aliases = std::mem::take(&mut self.sql_aliases);
        let mut scope = self.sql_scope;
        let out = self.with_sql(session, |s| {
            let actual = s.driver().context_scope();
            scope = Some(actual);
            aliases.retain(|_, c| s.owns_cursor(c));
            if s.transaction_state() == sql::TransactionState::Idle {
                aliases.clear();
            }
            let operation = (|| -> Result<wire::Reply, sql::Failure> {
                if (!matches!(r.operation, Op::Status) && r.scope != actual)
                    || (matches!(r.operation, Op::Status) && r.scope != 0 && r.scope != actual)
                {
                    return Err(fail(wire::Fault::local(
                        "08003",
                        "Foreign SQL context; no request sent",
                    )));
                }
                Ok(match &r.operation {
                    Op::Status => wire::Reply::Status,
                    Op::Record { raw } => {
                        let out = s.execute_command(crate::embedded_sql::commands::Command {
                            name: "L400RCD",
                            raw,
                        })?;
                        wire::record_reply(out).map_err(fail)?
                    }
                    Op::Execute(q) => {
                        let p = parameters(q);
                        result(s.execute_raw(request(q, &p))?)
                    }
                    Op::Transaction(c) => {
                        s.transaction(match c {
                            wire::Control::Begin => sql::Transaction::Begin,
                            wire::Control::Commit => sql::Transaction::Commit,
                            wire::Control::Rollback => sql::Transaction::Rollback,
                        })?;
                        wire::Reply::Command { affected_rows: 0 }
                    }
                    Op::Open { cursor, query } => {
                        if aliases.contains_key(cursor) || aliases.len() >= 64 {
                            return Err(fail(wire::Fault::local(
                                "24000",
                                "Duplicate/excess caller cursor",
                            )));
                        }
                        let p = parameters(query);
                        let c = s.open_raw(request(query, &p))?;
                        aliases.insert(cursor.clone(), c);
                        wire::Reply::Opened {
                            columns: query.columns,
                        }
                    }
                    Op::Fetch {
                        cursor,
                        columns,
                        bounds,
                    } => {
                        let c = aliases.get(cursor).ok_or_else(|| {
                            fail(wire::Fault::local(
                                "24000",
                                "Cursor not owned by caller ingress",
                            ))
                        })?;
                        result(s.fetch_raw(c, *columns, limits(bounds))?)
                    }
                    Op::Close { cursor } => {
                        let c = aliases.get(cursor).ok_or_else(|| {
                            fail(wire::Fault::local(
                                "24000",
                                "Cursor not owned by caller ingress",
                            ))
                        })?;
                        s.close_raw(c)?;
                        aliases.remove(cursor);
                        wire::Reply::Command { affected_rows: 0 }
                    }
                })
            })();
            if s.transaction_state() == sql::TransactionState::Idle || !s.is_usable() {
                aliases.clear();
            }
            let mut e = wire::Envelope {
                version: wire::VERSION,
                scope: actual,
                backend: s.backend().into(),
                transaction: tx(s.transaction_state()),
                usable: s.is_usable(),
                result: operation.map_err(fault),
            };
            if wire::encode(&e).is_err() {
                e.usable = false;
                e.transaction = wire::Tx::Unknown;
                e.result = Err(wire::Fault::unknown("Shared SQL result cannot be encoded"));
                s.reject_uncertain();
                return Ok(e);
            }
            Ok(e)
        });
        self.sql_aliases = aliases;
        self.sql_scope = scope;
        out.or_else(|e| {
            Ok(wire::Envelope {
                version: wire::VERSION,
                scope: scope.unwrap_or(0),
                backend: wire::BACKEND.into(),
                transaction: wire::Tx::Unknown,
                usable: false,
                result: Err(wire::Fault::local(
                    "08003",
                    format!("Shared facade unavailable; current request not sent: {e}"),
                )),
            })
        })
    }
}
pub(in crate::service) fn route(
    job: &mut Job,
    session: &mut Session,
    request: &super::super::Request,
    catalog: &RwLock<()>,
    guard: Option<&super::super::KernelGuard>,
) -> Option<io::Result<super::super::Response>> {
    let name = request.command.trim().to_ascii_uppercase();
    if !["RUNSQL", "STRCMTCTL", "COMMIT", "ROLLBACK"].contains(&name.as_str())
        || !(job.shared_sql || job.bound() || session.resource_job.is_some())
        || (session.database.is_none() && !job.bound() && session.resource_job.is_none())
    {
        return None;
    }
    // Same cancellation/kernel/catalog-pending checks as the existing SQL route;
    // do not hold a catalog guard across SQL or add a new authority/credential.
    let ready = (|| {
        if crate::cancellation::requested() {
            return Err(invalid("Shared SQL cancelled before execution"));
        }
        if let Some(guard) = guard {
            guard.check()?;
        }
        let pending = match catalog.try_read() {
            Ok(_r) => super::super::filesystem::pending(&session.context.root)?,
            Err(std::sync::TryLockError::WouldBlock) => false,
            Err(_) => true,
        };
        if pending {
            return Err(invalid("Shared SQL catalog pending; no recovery"));
        }
        Ok(())
    })();
    if let Err(e) = ready {
        return Some(Err(e));
    }
    let parsed = (|| {
        if name != "RUNSQL" {
            if !request.arguments.is_empty() {
                return Err(invalid("Commitment commands accept no parameters"));
            }
            let status = job.wire_sql(
                session,
                wire::Request {
                    version: wire::VERSION,
                    scope: 0,
                    operation: Op::Status,
                },
            )?;
            let control = match name.as_str() {
                "STRCMTCTL" => wire::Control::Begin,
                "COMMIT" => wire::Control::Commit,
                _ => wire::Control::Rollback,
            };
            let e = job.wire_sql(
                session,
                wire::Request {
                    version: wire::VERSION,
                    scope: status.scope,
                    operation: Op::Transaction(control),
                },
            )?;
            return Ok(match e.result {
                Ok(_) => super::super::Response::status(
                    "CPF0000",
                    match control {
                        wire::Control::Begin => "Commitment control started",
                        wire::Control::Commit => "Changes committed",
                        wire::Control::Rollback => "Changes rolled back",
                    },
                ),
                Err(f) => super::super::Response::status(
                    "CPF0001",
                    format!(
                        "SQLSTATE {}: {}",
                        f.state.as_deref().unwrap_or("unknown"),
                        f.message
                    ),
                ),
            });
        }
        let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
        if fields.len() != 1 {
            return Err(invalid("Shared RUNSQL requires one BIND or SQL parameter"));
        }
        if let Some(text) = fields.get("SQL") {
            let command = text
                .trim()
                .trim_end_matches(';')
                .trim()
                .to_ascii_uppercase();
            if !["BEGIN", "START TRANSACTION", "COMMIT", "ROLLBACK"].contains(&command.as_str()) {
                let raw = super::super::Request {
                    version: request.version,
                    command: "STRSQL".into(),
                    arguments: vec![text.clone()],
                    structured: false,
                };
                return super::data::route(job, session, &raw, catalog, guard)
                    .ok_or_else(|| invalid("Shared text adapter unavailable; no fallback"))?;
            }
        }
        let r = if let Some(bind) = fields.get("BIND").filter(|_| request.structured) {
            wire::decode(bind).map_err(|e| invalid(e.message))?
        } else if let Some(text) = fields.get("SQL") {
            let command = text
                .trim()
                .trim_end_matches(';')
                .trim()
                .to_ascii_uppercase();
            let control = match command.as_str() {
                "BEGIN" | "START TRANSACTION" => wire::Control::Begin,
                "COMMIT" => wire::Control::Commit,
                "ROLLBACK" => wire::Control::Rollback,
                _ => {
                    return if job.bound() {
                        Err(invalid(
                            "Shared SQL text needs explicit BIND result schema; no second SQL path",
                        ))
                    } else {
                        Err(invalid("UNSHARED_TEXT"))
                    };
                }
            };
            // STATUS only establishes this existing facade. No engine STATUS if
            // already active; then exactly the caller-requested transaction.
            let status = job.wire_sql(
                session,
                wire::Request {
                    version: wire::VERSION,
                    scope: 0,
                    operation: Op::Status,
                },
            )?;
            wire::Request {
                version: wire::VERSION,
                scope: status.scope,
                operation: Op::Transaction(control),
            }
        } else {
            return Err(invalid("Structured shared RUNSQL BIND required"));
        };
        let e = job.wire_sql(session, r)?;
        if fields.contains_key("SQL") {
            return Ok(match e.result {
                Ok(_) => super::super::Response::status(
                    "CPF0000",
                    "SQL control completed in caller scope",
                ),
                Err(f) => super::super::Response::status(
                    "CPF0001",
                    format!(
                        "SQLSTATE {} ({}): {}",
                        f.state.as_deref().unwrap_or("unknown"),
                        f.effect,
                        f.message
                    ),
                ),
            });
        }
        Ok(super::super::Response {
            session: Some(session.info()),
            ..super::super::Response::status(
                "CPF0000",
                wire::encode(&e).map_err(|e| invalid(e.message))?,
            )
        })
    })();
    if matches!(&parsed,Err(e) if e.to_string()=="UNSHARED_TEXT") {
        None
    } else {
        Some(parsed)
    }
}
