//! COBREC1 -> existing authenticated L400RCD on the SAME caller Session. No
//! connection, context recreation, implicit transaction or Drop cleanup.
#![allow(dead_code)] // Native module embedding; installed entry is not activated.
use crate::{
    cl,
    embedded_sql::commands::Command,
    rpg_records::{check_record_layout, open_envelope, status},
    service::CommandOutput,
};
use l400_rpg_frontend::cobol_records::{Fault, Io, Outcome, Program};
use l400_sql_session::{CommandDriver, Effect, Failure, Session, TransactionState};
use std::collections::BTreeMap;
/// Restricted reborrow of the existing caller; never exposes/replaces its driver.
pub(crate) trait RecordSession {
    fn transaction_state(&self) -> TransactionState;
    fn is_usable(&self) -> bool;
    fn record_command(&mut self, raw: &str) -> Result<CommandOutput, Failure>;
    fn reject_uncertain(&mut self);
    fn sql(&mut self, _index: usize, _bytes: &mut [u8]) -> Result<(u32, bool), Fault> {
        Err(Fault {
            status: *b"30",
            fatal: true,
            message: "No combined SQL binding".into(),
        })
    }
}
impl<D> RecordSession for Session<D>
where
    D: for<'c> CommandDriver<Command<'c>, Output = CommandOutput>,
{
    fn transaction_state(&self) -> TransactionState {
        self.transaction_state()
    }
    fn is_usable(&self) -> bool {
        self.is_usable()
    }
    fn record_command(&mut self, raw: &str) -> Result<CommandOutput, Failure> {
        self.execute_command(Command {
            name: "L400RCD",
            raw,
        })
    }
    fn reject_uncertain(&mut self) {
        self.reject_uncertain();
    }
}
impl<D> RecordSession for l400_sql_session::cobol::Binding<'_, D>
where
    D: for<'c> CommandDriver<Command<'c>, Output = CommandOutput>,
{
    fn transaction_state(&self) -> TransactionState {
        self.transaction_state()
    }
    fn is_usable(&self) -> bool {
        self.is_usable()
    }
    fn record_command(&mut self, raw: &str) -> Result<CommandOutput, Failure> {
        self.execute_command(Command {
            name: "L400RCD",
            raw,
        })
    }
    fn reject_uncertain(&mut self) {
        self.reject_uncertain();
    }
    fn sql(&mut self, index: usize, bytes: &mut [u8]) -> Result<(u32, bool), Fault> {
        let before = self.steps().len();
        let code = self.step(index, bytes);
        let result = self.steps().get(before);
        let transaction = result.is_some_and(|s| {
            matches!(
                s.result,
                Ok(l400_sql_session::StepCompletion::Transaction(_))
            )
        });
        let failure = result.and_then(|s| s.result.as_ref().err());
        if code > 1
            || !self.is_usable()
            || !matches!(
                self.transaction_state(),
                TransactionState::Idle | TransactionState::Active
            )
            || failure.is_some_and(|e| {
                e.effect == Effect::Unknown || e.state.is_some_and(|s| s.as_str() == "57014")
            })
        {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: failure
                    .map(ToString::to_string)
                    .or_else(|| self.local_errors().last().cloned())
                    .unwrap_or_else(|| "Shared SQL binding unavailable; no replay".into()),
            });
        }
        Ok((code, transaction))
    }
}
pub(crate) struct Caller<'a, C: RecordSession + ?Sized> {
    program: &'a Program,
    session: &'a mut C,
    opened: bool,
    validated: bool,
    update: bool,
    current: bool,
    current_key: Option<String>,
    ended: bool,
}
impl<'a, C: RecordSession + ?Sized> Caller<'a, C> {
    pub fn new(program: &'a Program, session: &'a mut C) -> Self {
        Self {
            program,
            session,
            opened: false,
            validated: false,
            update: false,
            current: false,
            current_key: None,
            ended: false,
        }
    }
    pub fn retained_handle(&self) -> Option<&str> {
        self.opened.then(|| self.program.config().cursor.as_str())
    }
    fn fault(error: Failure) -> Fault {
        let code = match error.state.as_ref().map(|s| s.as_str()) {
            Some("23505") => *b"22",
            Some("42704") => *b"35",
            Some("42501") => *b"37",
            Some("24000") => *b"43",
            Some(s) if s.starts_with("22") => *b"44",
            _ => *b"30",
        };
        // Cancellation/unknown/failed scope terminates this invocation, never retries.
        let fatal = error.effect == Effect::Unknown || code == *b"30";
        Fault {
            status: code,
            fatal,
            message: error.to_string(),
        }
    }
    fn request(&mut self, raw: &str) -> Result<CommandOutput, Fault> {
        if !self.session.is_usable()
            || !matches!(
                self.session.transaction_state(),
                TransactionState::Idle | TransactionState::Active
            )
        {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: "Caller transaction unavailable/uncertain; no request".into(),
            });
        }
        self.session.record_command(raw).map_err(|e| {
            let mut fault = Self::fault(e);
            fault.fatal |= !self.session.is_usable()
                || !matches!(
                    self.session.transaction_state(),
                    TransactionState::Idle | TransactionState::Active
                );
            fault
        })
    }
    fn invalid<T>(&mut self, message: impl Into<String>) -> Result<T, Fault> {
        self.session.reject_uncertain();
        Err(Fault {
            status: *b"39",
            fatal: true,
            message: message.into(),
        })
    }
}
impl<C: RecordSession + ?Sized> Io for Caller<'_, C> {
    fn command(
        &mut self,
        op: u32,
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<Outcome, Fault> {
        let c = self.program.config().clone();
        let cursor = c.cursor.clone();
        if matches!(op, 1 | 2) {
            if self.opened {
                return Err(Fault::local(*b"41", "File already open"));
            }
            if op == 2 && self.session.transaction_state() != TransactionState::Active {
                return Err(Fault::local(
                    *b"49",
                    "OPEN I-O requires caller's explicit active transaction",
                ));
            }
            let raw = format!(
                "OP(OPEN) ID({cursor}) FILE({}) MBR({}) MODE({}) DETAIL(*YES)",
                c.target,
                c.member,
                if op == 2 { "*UPDATE" } else { "*INPUT" }
            );
            let out = self.request(&raw)?;
            self.opened = true;
            self.update = op == 2;
            self.ended = false;
            self.current = false;
            self.current_key = None;
            if !open_envelope(&out) {
                return self.invalid("Malformed OPEN; acknowledged handle retained, no replay");
            }
            if let Err(e) = check_record_layout(
                &out,
                self.program.binding(),
                &[&c.key],
                &c.nulls.keys().map(String::as_str).collect(),
                self.update,
            ) {
                return self.invalid(e.to_string());
            }
            self.validated = true;
            return Ok(Outcome {
                status: *b"00",
                record: None,
            });
        }
        if !self.opened {
            return Err(Fault::local(*b"42", "File is not open"));
        }
        if !self.validated {
            return Err(Fault {
                status: *b"39",
                fatal: true,
                message: "File layout not validated".into(),
            });
        }
        if op == 4 && self.ended {
            return Err(Fault::local(
                *b"46",
                "READ after EOF/not-found requires explicit reposition or reopen",
            ));
        }
        if matches!(op, 6 | 7)
            && (!self.update || self.session.transaction_state() != TransactionState::Active)
        {
            return Err(Fault::local(
                if self.update { *b"49" } else { *b"48" },
                "Mutation requires I-O and the caller active transaction",
            ));
        }
        if op == 7 && !self.current {
            return Err(Fault::local(
                *b"43",
                "REWRITE requires a preceding successful read",
            ));
        }
        if op == 7 && values.get(&c.key).and_then(Option::as_ref) != self.current_key.as_ref() {
            self.current = false;
            self.current_key = None;
            return Err(Fault::local(
                *b"21",
                "REWRITE cannot change the record key; no I/O sent",
            ));
        }
        let mut raw = format!(
            "OP({}) ID({cursor})",
            match op {
                3 => "CLOSE",
                4 => "READ",
                5 => "CHAIN",
                6 => "WRITE",
                7 => "UPDATE",
                _ => return Err(Fault::local(*b"30", "Invalid file operation")),
            }
        );
        if op == 5 {
            let key = values
                .get(&c.key)
                .and_then(Option::as_deref)
                .ok_or_else(|| Fault::local(*b"44", "Non-NULL complete record key required"))?;
            raw.push_str(&format!(
                " KEYS({})",
                cl::quote_value(&serde_json::to_string(&[key]).expect("key JSON"))
            ));
        }
        if matches!(op, 6 | 7) {
            if values.len() != self.program.binding().fields().len()
                || self.program.binding().fields().iter().any(|f| {
                    values
                        .get(f.name())
                        .is_none_or(|v| v.is_none() && !c.nulls.contains_key(f.name()))
                })
            {
                return Err(Fault::local(
                    *b"44",
                    "Complete typed FD with explicit NULL mask required",
                ));
            }
            raw.push_str(&format!(
                " VALUES({})",
                cl::quote_value(&serde_json::to_string(values).expect("record JSON"))
            ));
        }
        let out = self.request(&raw).inspect_err(|_| {
            self.current = false;
            self.current_key = None;
        })?;
        let code = match status(&out) {
            Ok(s) => s.to_string(),
            Err(e) => return self.invalid(e.to_string()),
        };
        if !match op {
            4 => matches!(code.as_str(), "00" | "10"),
            5 => matches!(code.as_str(), "00" | "23"),
            _ => code == "00",
        } {
            return self.invalid("Unexpected file status acknowledgement");
        }
        if matches!(op, 4 | 5) {
            self.current = false;
            self.current_key = None;
            self.ended = code != "00";
        }
        let record = if matches!(op, 4 | 5) && code == "00" {
            if out.tables.len() != 2 {
                return self.invalid("Read must return exactly one record table");
            }
            let t = &out.tables[1];
            let names = self
                .program
                .binding()
                .fields()
                .iter()
                .map(|f| f.name())
                .collect::<Vec<_>>();
            if t.columns
                .iter()
                .map(String::as_str)
                .ne(std::iter::once("RRN").chain(names.iter().copied()))
                || t.rows.len() != 1
                || t.rows[0].len() != names.len() + 1
                || t.rows[0][0]
                    .as_deref()
                    .and_then(|s| s.parse::<u64>().ok())
                    .is_none_or(|n| n == 0)
            {
                return self.invalid("Malformed record row identity/columns");
            }
            self.current = true;
            self.current_key = t.rows[0][1 + names
                .iter()
                .position(|n| *n == c.key)
                .expect("validated key")]
            .clone();
            Some(
                names
                    .into_iter()
                    .zip(t.rows[0].iter().skip(1).cloned())
                    .map(|(n, v)| (n.to_string(), v))
                    .collect(),
            )
        } else {
            if out.tables.len() != 1 {
                return self.invalid("Unexpected record payload");
            }
            None
        };
        if op == 3 {
            self.opened = false;
            self.validated = false;
            self.current = false;
        }
        if matches!(op, 6 | 7) {
            self.current = false;
            self.current_key = None;
        }
        let mut bytes = [0; 2];
        bytes.copy_from_slice(code.as_bytes());
        Ok(Outcome {
            status: bytes,
            record,
        })
    }
    fn reject_uncertain(&mut self) {
        self.session.reject_uncertain();
    }
    fn sql(&mut self, index: usize, bytes: &mut [u8]) -> Result<u32, Fault> {
        let (code, transaction) = self.session.sql(index, bytes)?;
        if transaction {
            self.current = false;
            self.current_key = None;
        }
        Ok(code)
    }
}
#[cfg(test)]
pub(crate) mod tests;

/// Isolated native composition; not installed program dispatch.
pub(crate) struct CombinedReport<T> {
    pub native: l400_rpg_frontend::cobol_records::Report<T>,
    pub sql: l400_sql_session::cobol::Report<()>,
    pub retained_record: Option<String>,
}
pub(crate) fn with_combined<D, T>(
    program: &Program,
    session: &mut Session<D>,
    call: impl FnOnce(&mut l400_rpg_frontend::cobol_records::Context2) -> T,
) -> Result<CombinedReport<T>, l400_rpg_frontend::Diagnostic>
where
    D: for<'c> CommandDriver<Command<'c>, Output = CommandOutput>,
{
    let sql = program.sql().ok_or_else(|| l400_rpg_frontend::Diagnostic {
        line: 1,
        column: 1,
        message: "Combined program required before borrowing caller".into(),
    })?;
    let mut binding = l400_sql_session::cobol::Binding::new(sql, session);
    let mut records = Caller::new(program, &mut binding);
    let native = l400_rpg_frontend::cobol_records::with_io_sql(program, &mut records, call)?;
    let retained_record = records.retained_handle().map(str::to_string);
    Ok(CombinedReport {
        native,
        sql: binding.into_report(()),
        retained_record,
    })
}
