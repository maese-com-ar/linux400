//! Explicit record-capable adapter over the same owned transport. No connection,
//! fallback, Session reconstruction or replay. SQL aliases stay client-owned.
use super::{
    Transport,
    commands::{CommandReply, CommandTransport},
    wire::*,
};
use std::collections::BTreeSet;
pub struct RecordChannel<T> {
    inner: T,
    cursors: BTreeSet<String>,
}
impl<T> RecordChannel<T> {
    pub fn new(inner: T) -> Self {
        Self {
            inner,
            cursors: BTreeSet::new(),
        }
    }
}
impl<T: Transport> Transport for RecordChannel<T> {
    fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
        let e = self.inner.exchange(r)?;
        if e.version == VERSION && e.backend == BACKEND && e.scope > 0 && e.result.is_ok() {
            if e.transaction == Tx::Idle || matches!(r.operation, Op::Transaction(_)) {
                self.cursors.clear();
            }
            match &r.operation {
                Op::Open { cursor, .. } => {
                    self.cursors.insert(cursor.clone());
                }
                Op::Close { cursor } => {
                    self.cursors.remove(cursor);
                }
                _ => (),
            }
        }
        Ok(e)
    }
}
impl<T: Transport> CommandTransport for RecordChannel<T> {
    fn command(&mut self, scope: u64, name: &str, raw: &str) -> Result<CommandReply, Fault> {
        if name != "L400RCD" {
            return Err(Fault::local(
                "0A000",
                "Record channel rejects unrelated command",
            ));
        }
        record_request(raw)?;
        let e = self
            .exchange(&Request {
                version: VERSION,
                scope,
                operation: Op::Record { raw: raw.into() },
            })
            .map_err(Fault::unknown)?;
        if e.version != VERSION || e.backend != BACKEND || e.scope != scope || scope == 0 {
            return Err(Fault::unknown(
                "Record scope/version/backend mismatch; no replay",
            ));
        }
        let result = e.result.and_then(|r| {
            validate_record(&r)?;
            let Reply::Record { message, tables } = r else {
                unreachable!()
            };
            Ok(crate::service::CommandOutput {
                message,
                tables: tables
                    .into_iter()
                    .map(|t| crate::service::ResultTable {
                        columns: t.columns,
                        rows: t.rows,
                    })
                    .collect(),
            })
        });
        Ok(CommandReply {
            scope: e.scope,
            transaction: e.transaction,
            usable: e.usable,
            cursors: self.cursors.iter().cloned().collect(),
            result,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Counter {
        calls: usize,
        bad_scope: bool,
    }
    impl Transport for Counter {
        fn exchange(&mut self, r: &Request) -> Result<Envelope, String> {
            self.calls += 1;
            Ok(Envelope {
                version: VERSION,
                scope: if self.bad_scope { r.scope + 1 } else { r.scope },
                backend: BACKEND.into(),
                transaction: Tx::Active,
                usable: true,
                result: Ok(Reply::Record {
                    message: "status".into(),
                    tables: vec![RecordTable {
                        columns: vec!["STATUS".into()],
                        rows: vec![vec![Some("00".into())]],
                    }],
                }),
            })
        }
    }
    #[test]
    fn unrelated_or_oversized_record_requests_never_reach_the_transport() {
        let mut c = RecordChannel::new(Counter {
            calls: 0,
            bad_scope: false,
        });
        assert!(c.command(1, "GRTOBJAUT", "X").is_err());
        assert!(c.command(1, "L400RCD", &"X".repeat(131073)).is_err());
        assert!(c.command(1, "L400RCD", "A\0B").is_err());
        assert_eq!(c.inner.calls, 0);
    }
    #[test]
    fn foreign_acknowledgement_is_unknown_and_never_replayed() {
        let mut c = RecordChannel::new(Counter {
            calls: 0,
            bad_scope: true,
        });
        let f = c.command(7, "L400RCD", "OP(CLOSE) ID(A)").err().unwrap();
        assert_eq!(f.effect, "Unknown");
        assert_eq!(c.inner.calls, 1);
    }
    #[test]
    fn record_result_shape_and_byte_bounds_are_checked_before_acceptance() {
        let mut r = Reply::Record {
            message: "x".into(),
            tables: vec![RecordTable {
                columns: vec!["A".into()],
                rows: vec![vec![Some("1".into())]],
            }],
        };
        assert!(validate_record(&r).is_ok());
        if let Reply::Record { tables, .. } = &mut r {
            tables[0].rows[0].push(None);
        }
        assert!(validate_record(&r).is_err());
        if let Reply::Record { tables, .. } = &mut r {
            tables[0].rows = vec![vec![Some("x".repeat(65537))]];
        }
        assert!(validate_record(&r).is_err());
    }
}
