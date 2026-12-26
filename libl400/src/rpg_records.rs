//! RPG typed record port over the caller's SAME retained SQL Session. No engine
//! selection, connection, retry, automatic COMMIT/CLOSE or cleanup from Drop.
#![allow(dead_code)] // Internal host API; installed dispatch is not activated.
use crate::{
    cl,
    embedded_sql::commands::Command,
    service::{CommandOutput, ResultTable},
};
use l400_rpg_frontend::{
    Diagnostic,
    io::{
        FileStatus, Operation,
        port::{File, NullableKeyRequest, NullableReply, NullableRequest, Port, Reply, Request},
    },
};
use l400_sql_session::{CommandDriver, Session, TransactionState};
use std::collections::{BTreeMap, BTreeSet};
fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line: 1,
        column: 1,
        message: message.into(),
    }
}
fn name(value: &str) -> Result<(), Diagnostic> {
    if crate::data::name(value).map_err(|e| invalid(e.to_string()))? != value {
        return Err(invalid("Canonical record component required"));
    }
    Ok(())
}
/// Trusted caller's request, not object authority. Existing backend authorizes
/// and resolves member/overrides; IDs are never adopted from a client receipt.
pub(crate) struct Target<'a> {
    pub cursor: &'a str,
    pub library: &'a str,
    pub file: &'a str,
    pub member: &'a str,
}
struct Opened {
    file: File,
    cursor: String,
    status: FileStatus,
    validated: bool,
    reposition: bool,
}
/// Same caller capability, implemented by a retained Session or the checked
/// service Context. Neither implementation creates a Session or reconnects.
pub(crate) trait Commands {
    fn state(&mut self) -> Result<TransactionState, Diagnostic>;
    fn record(&mut self, raw: &str) -> Result<CommandOutput, Diagnostic>;
    fn sql(
        &mut self,
        instruction: &l400_rpg_frontend::sql::SqlInstruction,
        frame: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<Option<l400_sql_session::SqlState>, Diagnostic>;
    fn open_sql(
        &mut self,
        plan: &l400_rpg_frontend::sql::SqlPlan,
        frame: &l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Cursor, Diagnostic>;
    fn fetch_sql(
        &mut self,
        cursor: &l400_sql_session::Cursor,
        output: &l400_rpg_frontend::sql::RowBinding,
        frame: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Completion, Diagnostic>;
    fn close_sql(&mut self, cursor: &l400_sql_session::Cursor) -> Result<(), Diagnostic>;
    fn owns_sql(&mut self, cursor: &l400_sql_session::Cursor) -> Result<bool, Diagnostic>;
    fn reject(&mut self);
}
impl<D> Commands for Session<D>
where
    D: for<'c> CommandDriver<Command<'c>, Output = CommandOutput>,
{
    fn state(&mut self) -> Result<TransactionState, Diagnostic> {
        if !self.is_usable() {
            return Err(invalid("Caller SQL scope unusable; no request"));
        }
        Ok(self.transaction_state())
    }
    fn record(&mut self, raw: &str) -> Result<CommandOutput, Diagnostic> {
        self.execute_command(Command {
            name: "L400RCD",
            raw,
        })
        .map_err(|e| invalid(e.to_string()))
    }
    fn sql(
        &mut self,
        i: &l400_rpg_frontend::sql::SqlInstruction,
        f: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<Option<l400_sql_session::SqlState>, Diagnostic> {
        use l400_rpg_frontend::sql::{InstructionKind as I, TransactionControl as T};
        match i.kind() {
            I::Statement(p) => self.run(p, f).map(|c| Some(c.state)),
            I::Transaction(t) => self
                .transaction(match t {
                    T::Begin => l400_sql_session::Transaction::Begin,
                    T::Commit => l400_sql_session::Transaction::Commit,
                    T::Rollback => l400_sql_session::Transaction::Rollback,
                })
                .map(|c| Some(c.state)),
            _ => {
                return Err(invalid(
                    "Shared cursor SQL is not supported by this profile",
                ));
            }
        }
        .map_err(|e| invalid(e.to_string()))
    }
    fn open_sql(
        &mut self,
        p: &l400_rpg_frontend::sql::SqlPlan,
        f: &l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Cursor, Diagnostic> {
        self.open_cursor(p, f).map_err(|e| invalid(e.to_string()))
    }
    fn fetch_sql(
        &mut self,
        c: &l400_sql_session::Cursor,
        o: &l400_rpg_frontend::sql::RowBinding,
        f: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<l400_sql_session::Completion, Diagnostic> {
        self.fetch_next_into(c, o, f)
            .map_err(|e| invalid(e.to_string()))
    }
    fn close_sql(&mut self, c: &l400_sql_session::Cursor) -> Result<(), Diagnostic> {
        self.close_cursor(c)
            .map(|_| ())
            .map_err(|e| invalid(e.to_string()))
    }
    fn owns_sql(&mut self, c: &l400_sql_session::Cursor) -> Result<bool, Diagnostic> {
        Ok(self.owns_cursor(c))
    }
    fn reject(&mut self) {
        self.reject_uncertain();
    }
}
pub(crate) struct CallerRecords<'a, C: Commands + ?Sized> {
    session: &'a mut C,
    files: BTreeMap<String, Opened>,
    handles: BTreeSet<String>,
    sql_program: Option<sql::Program>,
}
impl<'a, C: Commands + ?Sized> CallerRecords<'a, C> {
    pub fn new(session: &'a mut C) -> Self {
        Self {
            session,
            files: BTreeMap::new(),
            handles: BTreeSet::new(),
            sql_program: None,
        }
    }
    pub fn session(&mut self) -> &mut C {
        self.session
    }
    pub fn retained_handles(&self) -> impl Iterator<Item = &str> {
        self.handles.iter().map(String::as_str)
    }
    fn ready(&mut self) -> Result<(), Diagnostic> {
        if !matches!(
            self.session.state()?,
            TransactionState::Idle | TransactionState::Active
        ) {
            return Err(invalid(
                "Caller SQL scope uncertain/unavailable; no I/O sent",
            ));
        }
        Ok(())
    }
    fn command(&mut self, raw: &str) -> Result<CommandOutput, Diagnostic> {
        self.ready()?;
        self.session.record(raw)
    }
    fn protocol<T>(&mut self, error: impl Into<String>) -> Result<T, Diagnostic> {
        self.session.reject();
        Err(invalid(error))
    }
    /// Explicit single-handle OPEN. A later failure preserves its acknowledged
    /// handle for caller inspection; never silently closes prior files or data.
    pub fn open(&mut self, file: &File, target: Target<'_>) -> Result<(), Diagnostic> {
        self.ready()?;
        for n in [target.cursor, target.library, target.file] {
            name(n)?;
        }
        if target.member != "*FIRST" {
            name(target.member)?;
        }
        let alias = file.binding().file();
        if self.files.len() >= l400_rpg_frontend::io::MAX_FILES
            || self.files.contains_key(alias)
            || self.handles.contains(target.cursor)
        {
            return Err(invalid("Duplicate/excess caller record binding"));
        }
        let raw = format!(
            "OP(OPEN) ID({}) FILE({}/{}) MBR({}) MODE({}) DETAIL(*YES)",
            target.cursor,
            target.library,
            target.file,
            target.member,
            if file.update() { "*UPDATE" } else { "*INPUT" }
        );
        let output = self.command(&raw)?;
        // Successful acknowledgement can already own a cursor even if its
        // description is malformed. Keep the name and poison, never replay OPEN.
        self.handles.insert(target.cursor.into());
        if !open_envelope(&output) {
            return self.protocol(
                "Malformed detailed OPEN acknowledgement; retained handle requires inspection",
            );
        }
        self.files.insert(
            alias.into(),
            Opened {
                file: file.clone(),
                cursor: target.cursor.into(),
                status: FileStatus::default(),
                validated: false,
                reposition: false,
            },
        );
        check_open(&output, file)?;
        self.files
            .get_mut(alias)
            .expect("retained handle")
            .validated = true;
        Ok(())
    }
    /// CLOSE is explicit and does not release caller transaction locks. No Drop.
    pub fn close(&mut self, file: &str) -> Result<(), Diagnostic> {
        let f = self
            .files
            .get(file)
            .ok_or_else(|| invalid("Caller record file not open"))?;
        let cursor = f.cursor.clone();
        let raw = format!("OP(CLOSE) ID({cursor})");
        let out = self.command(&raw)?;
        if !matches!(status(&out), Ok("00")) || out.tables.len() != 1 {
            return self.protocol("Invalid record CLOSE acknowledgement");
        }
        self.files.remove(file);
        self.handles.remove(&cursor);
        Ok(())
    }
}
pub(crate) fn status(out: &CommandOutput) -> Result<&str, Diagnostic> {
    let t = out
        .tables
        .first()
        .ok_or_else(|| invalid("Record STATUS table missing"))?;
    if t.columns != ["STATUS"] || t.rows.len() != 1 || t.rows[0].len() != 1 {
        return Err(invalid("Malformed record STATUS table"));
    }
    t.rows[0][0]
        .as_deref()
        .ok_or_else(|| invalid("Record STATUS cannot be NULL"))
}
pub(crate) fn open_envelope(out: &CommandOutput) -> bool {
    matches!(status(out), Ok("00"))
        && out.tables.len() == 3
        && out.tables[1].columns == ["OBJECT_ID", "LIBRARY", "FILE", "MEMBER", "MODE"]
        && out.tables[1].rows.len() == 1
        && out.tables[1].rows[0].len() == 5
        && out.tables[1].rows[0].iter().all(Option::is_some)
        && out.tables[2].columns
            == [
                "FORMAT", "ORDINAL", "FIELD", "TYPE", "LENGTH", "DECIMALS", "NULL", "KEY", "TEXT",
                "ORDER",
            ]
        && out.tables[2]
            .rows
            .iter()
            .all(|r| r.len() == 10 && r.iter().all(Option::is_some))
}
fn check_open(out: &CommandOutput, file: &File) -> Result<(), Diagnostic> {
    check_record_layout(
        out,
        file.binding().record().binding(),
        &file.binding().keys(),
        &file
            .binding()
            .record()
            .null_indicators()
            .keys()
            .map(String::as_str)
            .collect(),
        file.update(),
    )
}
/// Shared detailed L400RCD schema validation, independent of source language.
pub(crate) fn check_record_layout(
    out: &CommandOutput,
    binding: &l400_format_bindings::RecordBinding,
    expected_keys: &[&str],
    nulls: &BTreeSet<&str>,
    update: bool,
) -> Result<(), Diagnostic> {
    if status(out)? != "00" || out.tables.len() != 3 {
        return Err(invalid("Detailed record OPEN acknowledgement required"));
    }
    let b = &out.tables[1];
    if b.columns != ["OBJECT_ID", "LIBRARY", "FILE", "MEMBER", "MODE"]
        || b.rows.len() != 1
        || b.rows[0].len() != 5
    {
        return Err(invalid("Malformed bound cursor identity"));
    }
    let r = &b.rows[0];
    if r.iter().any(Option::is_none)
        || r[0]
            .as_deref()
            .and_then(|v| v.parse::<i64>().ok())
            .is_none_or(|v| v <= 0)
        || r[4].as_deref() != Some(if update { "*UPDATE" } else { "*INPUT" })
    {
        return Err(invalid("Bound cursor identity/mode differs"));
    }
    for i in [1, 2, 3] {
        name(r[i].as_deref().expect("non NULL"))?;
    }
    // Backend applies explicit job overrides. Capture its actual resolved member
    // in the acknowledgement; do not invent another lookup or silently use FIRST.
    let t = &out.tables[2];
    if t.columns
        != [
            "FORMAT", "ORDINAL", "FIELD", "TYPE", "LENGTH", "DECIMALS", "NULL", "KEY", "TEXT",
            "ORDER",
        ]
    {
        return Err(invalid("Record field metadata columns differ"));
    }
    if t.rows.len() != binding.fields().len() {
        return Err(invalid("Record field count differs from RPG DS"));
    }
    let mut keys = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for row in &t.rows {
        if row.len() != 10 || row.iter().any(Option::is_none) {
            return Err(invalid("Malformed record field metadata"));
        }
        let get = |n: usize| row[n].as_deref().expect("non NULL");
        let f = binding
            .fields()
            .iter()
            .find(|f| f.name() == get(2))
            .ok_or_else(|| invalid("Record field absent from RPG binding"))?;
        let nullable = nulls.contains(get(2));
        if !seen.insert(get(2)) || get(6) != if nullable { "*YES" } else { "*NO" } {
            return Err(invalid(
                "Duplicate field or nullable metadata differs from the explicit RPG binding",
            ));
        }
        let (kind, length, scale) = match f.kind() {
            l400_prtf::DataType::Character { length } => ("CHAR", *length, 0),
            l400_prtf::DataType::Decimal { precision, scale } => {
                ("DEC", *precision as usize, *scale as usize)
            }
            _ => return Err(invalid("Unsupported record field type")),
        };
        if get(3) != kind
            || get(4).parse::<usize>().ok() != Some(length)
            || get(5).parse::<usize>().ok() != Some(scale)
        {
            return Err(invalid("Persistent field type differs from RPG binding"));
        }
        if !get(7).is_empty() {
            let k = get(7)
                .parse::<usize>()
                .map_err(|_| invalid("Invalid key ordinal"))?;
            if k == 0 || keys.insert(k, get(2)).is_some() || !matches!(get(9), "ASC" | "DESC") {
                return Err(invalid("Invalid record access-path metadata"));
            }
        }
    }
    if keys.keys().copied().ne(1..=keys.len())
        || keys.values().copied().collect::<Vec<_>>() != expected_keys
    {
        return Err(invalid("Persistent key differs from RPG binding"));
    }
    Ok(())
}
impl<C: Commands + ?Sized> Port for CallerRecords<'_, C> {
    fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic> {
        self.ready()?;
        let mut statuses = BTreeMap::new();
        for file in files {
            let alias = file.binding().file();
            let f = self.files.get(alias).ok_or_else(|| {
                invalid("Every RPG file requires an explicitly opened caller handle")
            })?;
            if !f.validated
                || f.file.binding().record().binding().signature()
                    != file.binding().record().binding().signature()
                || f.file.binding().keys() != file.binding().keys()
                || f.file.binding().record().null_indicators()
                    != file.binding().record().null_indicators()
                || f.file.update() != file.update()
            {
                return Err(invalid("RPG file differs from caller binding"));
            }
            if file.update() && self.session.state()? != TransactionState::Active {
                return Err(invalid(
                    "Update records require caller commitment control; no BEGIN inferred",
                ));
            }
            statuses.insert(alias.into(), f.status);
        }
        Ok(statuses)
    }
    fn execute(&mut self, q: Request<'_>) -> Result<Reply, Diagnostic> {
        self.transfer(q, None, None).map(|r| r.reply)
    }
    fn execute_nullable(&mut self, q: NullableRequest<'_>) -> Result<NullableReply, Diagnostic> {
        self.transfer(q.request, Some(q.nulls), None)
    }
    fn execute_nullable_keys(
        &mut self,
        q: NullableKeyRequest<'_>,
    ) -> Result<NullableReply, Diagnostic> {
        self.transfer(q.request, Some(q.nulls), Some(q.key_nulls))
    }
    fn reject_uncertain(&mut self) {
        self.session.reject();
    }
}
#[cfg(test)]
pub(crate) mod tests;

impl<C: Commands + ?Sized> l400_rpg_frontend::io::port::combined::SqlPort for CallerRecords<'_, C> {
    fn bind_sql(
        &mut self,
        p: &l400_rpg_frontend::sql::SqlProgram,
        status: Option<&str>,
    ) -> Result<(), Diagnostic> {
        self.ready()?;
        if self.sql_program.is_some() {
            return Err(invalid(
                "SQL body already bound; no replacement or cursor adoption",
            ));
        }
        self.sql_program = Some(sql::Program::new(p, status)?);
        Ok(())
    }
    fn sql(
        &mut self,
        i: &l400_rpg_frontend::sql::SqlInstruction,
        f: &mut l400_rpg_frontend::sql::HostFrame,
    ) -> Result<(), Diagnostic> {
        self.ready()?;
        self.sql_program
            .as_mut()
            .ok_or_else(|| invalid("SQL body metadata not bound"))?
            .execute(self.session, i, f)
    }
}

mod sql;

impl<C: Commands + ?Sized> CallerRecords<'_, C> {
    fn transfer(
        &mut self,
        q: Request<'_>,
        supplied: Option<&BTreeSet<String>>,
        supplied_keys: Option<&BTreeSet<usize>>,
    ) -> Result<NullableReply, Diagnostic> {
        self.ready()?;
        let f = self
            .files
            .get(q.file)
            .ok_or_else(|| invalid("Caller record handle not open"))?;
        let nullable = f.file.binding().record().null_indicators().clone();
        if supplied.is_some() != !nullable.is_empty() {
            return Err(invalid(
                "Nullable buffers require the explicit matching mask port",
            ));
        }
        let empty = BTreeSet::new();
        let nulls = supplied.unwrap_or(&empty);
        let empty_keys = BTreeSet::new();
        let key_nulls = supplied_keys.unwrap_or(&empty_keys);
        let fields = f.file.binding().keys();
        if q.operation.uses_key()
            && fields
                .iter()
                .take(q.keys.len())
                .any(|name| nullable.contains_key(*name))
            && supplied_keys.is_none()
        {
            return Err(invalid(
                "Nullable search keys require explicit mask capability; no I/O sent",
            ));
        }
        if (!q.operation.uses_key() && !key_nulls.is_empty())
            || key_nulls.iter().any(|&n| {
                n >= q.keys.len()
                    || fields
                        .get(n)
                        .is_none_or(|name| !nullable.contains_key(*name))
            })
        {
            return Err(invalid("Invalid NULL key mask; no I/O sent"));
        }
        if nulls.iter().any(|n| !nullable.contains_key(n))
            || (!q.operation.writes_record() && !nulls.is_empty())
        {
            return Err(invalid("Unexpected NULL mask; no I/O sent"));
        }
        if !f.validated {
            return Err(invalid("Record schema has not been accepted"));
        }
        if f.reposition && matches!(q.operation, Operation::Read | Operation::Reade) {
            return Err(invalid(
                "Reposition with successful CHAIN/SETLL after EOF/not-found; no I/O sent",
            ));
        }
        if matches!(
            q.operation,
            Operation::Chain | Operation::Reade | Operation::Setll
        ) && (q.keys.is_empty() || q.keys.len() > f.file.binding().keys().len())
        {
            return Err(invalid(
                "Nonempty leading record key prefix required; no I/O sent",
            ));
        }
        if matches!(
            q.operation,
            Operation::Write | Operation::Update | Operation::Delete
        ) && (!f.file.update() || self.session.state()? != TransactionState::Active)
        {
            return Err(invalid(
                "Record mutation requires caller update/transaction scope",
            ));
        }
        let mut state = f.status;
        let binding = f.file.binding().record().binding().clone();
        let cursor = f.cursor.clone();
        let op = match q.operation {
            Operation::Chain => "CHAIN",
            Operation::Read => "READ",
            Operation::Reade => "READE",
            Operation::Write => "WRITE",
            Operation::Update => "UPDATE",
            Operation::Delete => "DELETE",
            Operation::Setll => "SETLL",
        };
        let mut raw = format!("OP({op}) ID({cursor})");
        if q.operation == Operation::Setll {
            raw.push_str(" DETAIL(*YES)");
        }
        if matches!(
            q.operation,
            Operation::Chain | Operation::Reade | Operation::Setll
        ) {
            let keys = q
                .keys
                .iter()
                .enumerate()
                .map(|(n, v)| {
                    if key_nulls.contains(&n) {
                        None
                    } else {
                        Some(v.as_str())
                    }
                })
                .collect::<Vec<_>>();
            raw.push_str(&format!(
                " KEYS({})",
                cl::quote_value(&serde_json::to_string(&keys).map_err(|e| invalid(e.to_string()))?)
            ));
        } else if !q.keys.is_empty() {
            return Err(invalid("Unexpected record search key"));
        }
        if matches!(q.operation, Operation::Write | Operation::Update) {
            let bytes = q
                .record
                .ok_or_else(|| invalid("Complete record required"))?;
            let values = binding
                .decode(bytes)
                .map_err(|e| invalid(e.to_string()))?
                .into_iter()
                .map(|(n, v)| {
                    let value = if nulls.contains(&n) { None } else { Some(v) };
                    (n, value)
                })
                .collect::<crate::data::Values>();
            raw.push_str(&format!(
                " VALUES({})",
                cl::quote_value(
                    &serde_json::to_string(&values).map_err(|e| invalid(e.to_string()))?
                )
            ));
        } else if q.record.is_some() {
            return Err(invalid("Unexpected record payload"));
        }
        let out = self.command(&raw)?;
        let reply = (|| {
            let code = status(&out)?;
            let data = match q.operation {
                Operation::Setll => {
                    if code != "00"
                        || out.tables.len() != 2
                        || out.tables[1].columns != ["FOUND", "EQUAL"]
                        || out.tables[1].rows.len() != 1
                        || out.tables[1].rows[0].len() != 2
                    {
                        return Err(invalid("Malformed SETLL position acknowledgement"));
                    }
                    let flags = &out.tables[1].rows[0];
                    let parse = |v: &Option<String>| match v.as_deref() {
                        Some("1") => Ok(true),
                        Some("0") => Ok(false),
                        _ => Err(invalid("SETLL indicator must be0/1")),
                    };
                    state.found = parse(&flags[0])?;
                    state.equal = parse(&flags[1])?;
                    if state.equal && !state.found {
                        return Err(invalid("Inconsistent SETLL indicators"));
                    }
                    if state.found {
                        state.eof = false;
                    }
                    false
                }
                Operation::Chain => {
                    if !matches!(code, "00" | "23") {
                        return Err(invalid("Invalid CHAIN status"));
                    }
                    state.found = code == "00";
                    if state.found {
                        state.eof = false;
                    }
                    code == "00"
                }
                Operation::Read | Operation::Reade => {
                    if !matches!(code, "00" | "10") {
                        return Err(invalid("Invalid sequential record status"));
                    }
                    state.eof = code == "10";
                    code == "00"
                }
                Operation::Delete => {
                    if !matches!(code, "00" | "23") {
                        return Err(invalid("Invalid DELETE status"));
                    }
                    state.found = code == "00";
                    false
                }
                _ => {
                    if code != "00" {
                        return Err(invalid("Invalid record mutation status"));
                    }
                    false
                }
            };
            let mut returned_nulls = BTreeSet::new();
            let record = if data {
                if out.tables.len() != 2 {
                    return Err(invalid("Expected one record table"));
                }
                let t: &ResultTable = &out.tables[1];
                if t.rows.len() != 1
                    || t.columns.len() != binding.fields().len() + 1
                    || t.rows[0].len() != t.columns.len()
                    || t.columns[0] != "RRN"
                {
                    return Err(invalid("Malformed record row"));
                }
                if t.rows[0][0]
                    .as_deref()
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_none_or(|v| v <= 0)
                {
                    return Err(invalid("Invalid returned record identity"));
                }
                let mut values = BTreeMap::new();
                for (name, value) in t.columns.iter().zip(&t.rows[0]).skip(1) {
                    let value = if let Some(v) = value {
                        v.clone()
                    } else {
                        if !nullable.contains_key(name) {
                            return Err(invalid("NULL field lacks its declared indicator"));
                        }
                        returned_nulls.insert(name.clone());
                        match binding
                            .fields()
                            .iter()
                            .find(|f| f.name() == name)
                            .ok_or_else(|| invalid("Unknown NULL field"))?
                            .kind()
                        {
                            l400_prtf::DataType::Character { length } => " ".repeat(*length),
                            l400_prtf::DataType::Decimal { scale, .. } => {
                                if *scale == 0 {
                                    "0".into()
                                } else {
                                    format!("0.{}", "0".repeat(*scale as usize))
                                }
                            }
                            _ => return Err(invalid("Unsupported nullable field type")),
                        }
                    };
                    if values.insert(name.clone(), value).is_some() {
                        return Err(invalid("Duplicate record output field"));
                    }
                }
                Some(
                    binding
                        .encode(&values)
                        .map_err(|e| invalid(e.to_string()))?,
                )
            } else {
                if out.tables.len()
                    != if q.operation == Operation::Setll {
                        2
                    } else {
                        1
                    }
                {
                    return Err(invalid("Unexpected record data"));
                }
                None
            };
            Ok(NullableReply {
                reply: Reply {
                    status: state,
                    record,
                },
                nulls: returned_nulls,
            })
        })();
        match reply {
            Ok(r) => {
                let f = self.files.get_mut(q.file).expect("bound file");
                f.status = state;
                match q.operation {
                    Operation::Chain => f.reposition = !state.found,
                    Operation::Setll if state.found => f.reposition = false,
                    Operation::Read | Operation::Reade => f.reposition = state.eof,
                    _ => {}
                }
                Ok(r)
            }
            Err(e) => self.protocol(e.message),
        }
    }
}
