//! Parameterized native SQL on the existing restricted job connection, never connect().
use super::{Error, Job};
use crate::embedded_sql::{Backend, wire::*};
fn fault(error: Error, sent: bool) -> Fault {
    match error {
        Error::EmbeddedSql(fault) => fault,
        Error::Database(e) => {
            let state = e.as_db_error().map(|d| d.code().code().to_string());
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
                    .as_db_error()
                    .map(|d| d.message().to_string())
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
    fn transaction_state(&mut self) -> Result<Tx, Fault> {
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
        self.job.client.as_ref().is_some_and(|c| c.is_usable())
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
    pub(crate) fn embedded_exchange(&mut self, request: Request, library: &str) -> Envelope {
        let mut state = std::mem::take(&mut self.embedded);
        let reply = state.dispatch(&mut Existing { job: self, library }, request);
        self.embedded = state;
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
