//! Parameterized native SQL on the existing restricted job connection, never connect().
use super::{Error, Job};
use crate::embedded_sql::{Backend, wire::*};
fn fault(error: Error, sent: bool) -> Fault {
    match error {
        Error::EmbeddedSql(fault) => fault,
        Error::Database(e) => {
            let state = e.diagnostic().map(|d| d.sqlstate.clone());
            let reported = state.is_some();
            Fault {
                state,
                origin: if reported { "Backend" } else { "Transport" }.into(),
                effect: if reported {
                    "ServerReported"
                } else if sent {
                    "Unknown"
                } else {
                    "NotSent"
                }
                .into(),
                message: e
                    .diagnostic()
                    .map(|d| d.message.clone())
                    .unwrap_or_else(|| e.to_string())
                    .chars()
                    .take(2048)
                    .collect(),
            }
        }
        e => {
            if sent {
                Fault::unknown(e.to_string())
            } else {
                Fault::local("22023", e.to_string())
            }
        }
    }
}
struct Existing<'a> {
    job: &'a mut Job,
    library: &'a str,
}
impl Existing<'_> {
    fn schema(&mut self) -> Result<(), Fault> {
        if self.transaction_state()? != Tx::Failed {
            let schema = self
                .job
                .sql_schema(self.library)
                .map_err(|e| fault(e, false))?;
            self.job
                .client()
                .query_one(
                    "SELECT set_config('search_path',$1,false)",
                    &[&format!("{},pg_catalog", super::identifier(&schema))],
                )
                .map_err(|e| fault(e, false))?;
        }
        Ok(())
    }
}
impl Backend for Existing<'_> {
    fn record(&mut self, raw: &str) -> Result<Reply, Fault> {
        record_request(raw)?;
        let out = super::records::execute(self.job, raw).map_err(|e| fault(e, true))?;
        record_reply(out)
    }
    fn transaction_state(&mut self) -> Result<Tx, Fault> {
        if !self.job.resource_health.usable() {
            return Err(Fault::local(
                "08003",
                "Job resource context ended; no request sent",
            ));
        }
        self.job
            .transaction_state()
            .map(|s| match s {
                None => Tx::Idle,
                Some(s) if s.contains("aborted") => Tx::Failed,
                Some(_) => Tx::Active,
            })
            .map_err(|e| fault(e, false))
    }
    fn usable(&self) -> bool {
        self.job.resource_health.usable() && self.job.client.as_ref().is_some_and(|c| c.is_usable())
    }
    fn execute(&mut self, q: &Query) -> Result<Reply, Fault> {
        self.schema()?;
        self.job
            .client()
            .embedded_execute(q)
            .map_err(|e| fault(e, true))
    }
    fn transaction(&mut self, c: Control) -> Result<(), Fault> {
        match c {
            Control::Begin => self.job.begin(),
            Control::Commit => self.job.commit(),
            Control::Rollback => self.job.rollback(),
        }
        .map_err(|e| fault(e, true))
    }
    fn open(&mut self, name: &str, q: &Query) -> Result<usize, Fault> {
        self.schema()?;
        self.job
            .client()
            .embedded_open(name, q)
            .map_err(|e| fault(e, true))
    }
    fn fetch(&mut self, name: &str, columns: usize, b: &Bounds) -> Result<Reply, Fault> {
        self.job
            .client()
            .embedded_fetch(name, columns, b)
            .map_err(|e| fault(e, true))
    }
    fn close(&mut self, name: &str) -> Result<(), Fault> {
        self.job
            .client()
            .batch_execute(&format!("CLOSE \"{name}\""))
            .map_err(|e| fault(e, true))
    }
}
impl Job {
    pub(crate) fn shared_data_command(
        &mut self,
        scope: u64,
        command: &str,
        raw: &str,
        library: &str,
    ) -> Result<crate::embedded_sql::commands::CommandReply, Fault> {
        self.embedded.check_scope(scope)?;
        if !crate::embedded_sql::commands::handles(command) {
            return Err(Fault::local("0A000", "Not a shared data command; not sent"));
        }
        if !self.resource_health.usable() || !self.client.as_ref().is_some_and(|c| c.is_usable()) {
            return Err(Fault::local("08003", "Shared data job ended; not sent"));
        }
        // No new connection/session/status scope, parser or authority bypass.
        // Existing PF/LF/record/override grammar executes on this exact Job.
        let result =
            super::commands::execute(self, command, raw, library).map_err(|e| fault(e, true));
        let state = Existing { job: self, library }.transaction_state();
        let (transaction, cursors) = match state {
            Ok(state)
                if state != Tx::Unknown && self.client.as_ref().is_some_and(|c| c.is_usable()) =>
            {
                let live = if state == Tx::Active {
                    // Observe portals after explicit SQL (including transaction
                    // cycles/savepoint rollback); do not infer from SQL text.
                    Some(
                        self.client()
                            .query("SELECT name FROM pg_catalog.pg_cursors", &[])
                            .map_err(|_| {
                                self.resource_health.poison();
                                Fault::unknown(
                                    "Shared command portal observation unavailable; no replay",
                                )
                            })?
                            .into_iter()
                            .map(|r| r.get::<_, String>(0))
                            .collect(),
                    )
                } else {
                    None
                };
                (
                    state,
                    self.embedded.observe_command(scope, state, live.as_ref())?,
                )
            }
            _ => {
                self.resource_health.poison();
                // Preserve only a static local cause. A terminal result bound
                // or timeout still cannot attest the SQL effects or outcome.
                if let Some(reason) = self.client.as_ref().and_then(|c| c.failure_reason()) {
                    return Err(Fault::unknown(format!(
                        "{reason}. Shared command metadata unavailable. Inspect effects before retrying. No replay."
                    )));
                }
                return Err(Fault::unknown(
                    "Shared command metadata unavailable; inspect effects; no retry",
                ));
            }
        };
        let usable = !matches!(&result, Err(f) if f.effect == "Unknown");
        if !usable {
            self.resource_health.poison();
        }
        Ok(crate::embedded_sql::commands::CommandReply {
            scope,
            transaction,
            usable,
            cursors,
            result,
        })
    }
    pub(crate) fn embedded_exchange(&mut self, request: Request, library: &str) -> Envelope {
        let record = matches!(request.operation, Op::Record { .. });
        let mut state = std::mem::take(&mut self.embedded);
        let reply = state.dispatch(&mut Existing { job: self, library }, request);
        self.embedded = state;
        if record && !reply.usable {
            self.resource_health.poison();
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_typed_preflight_denial_has_local_authority_diagnostics() {
        let denied = fault(super::super::authority::denied(), true);
        assert_eq!(denied.state.as_deref(), Some("42501"));
        assert_eq!(denied.origin, "Session");
        assert_eq!(denied.effect, "NotSent");
        assert!(denied.failure().is_ok());

        // Identical text cannot certify that the operation was not sent.
        let uncertain = fault(Error::Invalid(denied.message), true);
        assert_eq!(uncertain.state, None);
        assert_eq!(uncertain.effect, "Unknown");
    }

    #[test]
    fn neutral_diagnostic_preserves_server_state_and_unknown_transport_effect() {
        let reported = fault(
            Error::Database(crate::data::BackendFailure::new(
                "synthetic-contract-only",
                std::io::Error::other("native cause"),
                Some(crate::data::ServerDiagnostic {
                    sqlstate: "23505".into(),
                    message: "unique violation".into(),
                }),
            )),
            true,
        );
        assert_eq!(reported.state.as_deref(), Some("23505"));
        assert_eq!(reported.origin, "Backend");
        assert_eq!(reported.effect, "ServerReported");
        assert_eq!(reported.message, "unique violation");
        for sent in [true, false] {
            // Actual driver parse error, without opening a connection.
            let native = "port=bad".parse::<::postgres::Config>().unwrap_err();
            let error = fault(Error::from(native), sent);
            assert!(error.state.is_none());
            assert_eq!(error.origin, "Transport");
            assert_eq!(error.effect, if sent { "Unknown" } else { "NotSent" });
        }
    }
    #[test]
    fn known_preflight_failure_is_not_reported_as_an_uncertain_dispatched_statement() {
        let e = fault(
            Error::EmbeddedSql(Fault::local("07002", "output width mismatch; not executed")),
            true,
        );
        assert_eq!(e.state.as_deref(), Some("07002"));
        assert_eq!(e.effect, "NotSent");
        let unknown = fault(
            Error::Invalid("unacknowledged dispatched operation".into()),
            true,
        );
        assert_eq!(unknown.state, None);
        assert_eq!(unknown.effect, "Unknown");
    }
}
