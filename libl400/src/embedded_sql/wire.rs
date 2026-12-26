//! Bounded payload inside structured RUNSQL BIND(...), keeping runtime protocol1.
use l400_sql_session::{Effect, Failure, Origin, SqlState};
use serde::{Deserialize, Serialize};
pub const VERSION: u32 = 1;
pub const MAX_WIRE: usize = 256 * 1024;
pub const BACKEND: &str = "PostgreSQL/job";
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tx {
    Idle,
    Active,
    Failed,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    Begin,
    Commit,
    Rollback,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub columns: usize,
    pub cell_bytes: usize,
    pub result_bytes: usize,
}
impl Bounds {
    pub fn validate(&self) -> Result<(), Fault> {
        if !(1..=256).contains(&self.columns)
            || !(1..=65536).contains(&self.cell_bytes)
            || !(1..=131072).contains(&self.result_bytes)
        {
            return Err(Fault::local("22023", "Invalid SQL result bounds"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub sql: String,
    pub parameters: Vec<Option<String>>,
    pub rows: bool,
    pub columns: usize,
    pub bounds: Bounds,
}
impl Query {
    pub fn validate(&self) -> Result<(), Fault> {
        self.bounds.validate()?;
        if self.sql.is_empty()
            || self.sql.len() > 131072
            || self.sql.contains('\0')
            || self.parameters.len() > 256
            || self.columns > self.bounds.columns
            || (!self.rows && self.columns != 0)
        {
            return Err(Fault::local("22023", "Invalid parameterized SQL request"));
        }
        let mut size = self.sql.len();
        for p in self.parameters.iter().flatten() {
            if p.contains('\0') || p.len() > 65536 {
                return Err(Fault::local("22023", "Invalid SQL parameter text"));
            }
            size += p.len();
        }
        if size > 131072 {
            return Err(Fault::local("54000", "SQL request exceeds aggregate bound"));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Op {
    Status,
    /// Additive bounded record opcode; older decoders reject it before effects.
    Record {
        raw: String,
    },
    Execute(Query),
    Transaction(Control),
    Open {
        cursor: String,
        query: Query,
    },
    Fetch {
        cursor: String,
        columns: usize,
        bounds: Bounds,
    },
    Close {
        cursor: String,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub scope: u64,
    pub operation: Op,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Reply {
    Status,
    Record {
        message: String,
        tables: Vec<RecordTable>,
    },
    Command {
        affected_rows: u64,
    },
    Rows {
        columns: usize,
        rows: Vec<Vec<Option<String>>>,
    },
    Opened {
        columns: usize,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub version: u32,
    pub scope: u64,
    pub backend: String,
    pub transaction: Tx,
    pub usable: bool,
    pub result: Result<Reply, Fault>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fault {
    pub state: Option<String>,
    pub origin: String,
    pub effect: String,
    pub message: String,
}
fn bounded_message(mut text: String) -> String {
    if text.len() > 8192 {
        let mut n = 8192;
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        text.truncate(n);
    }
    text
}
impl Fault {
    pub fn local(state: &str, message: impl Into<String>) -> Self {
        Self {
            state: Some(state.into()),
            origin: "Session".into(),
            effect: "NotSent".into(),
            message: bounded_message(message.into()),
        }
    }
    pub fn unknown(message: impl Into<String>) -> Self {
        Self {
            state: None,
            origin: "Transport".into(),
            effect: "Unknown".into(),
            message: bounded_message(message.into()),
        }
    }
    pub fn failure(&self) -> Result<Failure, String> {
        let origin = match self.origin.as_str() {
            "HostBinding" => Origin::HostBinding,
            "Session" => Origin::Session,
            "Dialect" => Origin::Dialect,
            "Backend" => Origin::Backend,
            "Transport" => Origin::Transport,
            _ => return Err("Invalid SQL error origin".into()),
        };
        let effect = match self.effect.as_str() {
            "NotSent" => Effect::NotSent,
            "Completed" => Effect::Completed,
            "ServerReported" => Effect::ServerReported,
            "Unknown" => Effect::Unknown,
            _ => return Err("Invalid SQL error effect".into()),
        };
        if self.message.len() > 8192 {
            return Err("SQL error text exceeds bound".into());
        }
        let state = self
            .state
            .as_deref()
            .map(SqlState::parse)
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Failure::new(state, origin, effect, &self.message))
    }
}
pub fn cursor(value: &str) -> Result<(), Fault> {
    let n = value
        .strip_prefix("l400_sql_cursor_")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|n| *n > 0);
    if n.is_none_or(|n| value != format!("l400_sql_cursor_{n}")) {
        return Err(Fault::local("24000", "Invalid generated cursor name"));
    }
    Ok(())
}
pub fn encode<T: Serialize>(value: &T) -> Result<String, Fault> {
    let s = serde_json::to_string(value).map_err(|e| Fault::local("22023", e.to_string()))?;
    if s.len() > MAX_WIRE {
        return Err(Fault::local("54000", "SQL wire payload exceeds bound"));
    }
    Ok(s)
}
pub fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T, Fault> {
    if s.len() > MAX_WIRE {
        return Err(Fault::local("54000", "SQL wire payload exceeds bound"));
    }
    serde_json::from_str(s).map_err(|e| Fault::local("22023", e.to_string()))
}
pub fn validate_reply(reply: &Reply, bounds: &Bounds) -> Result<(), Fault> {
    if let Reply::Rows { columns, rows } = reply {
        let mut bytes = 0;
        if *columns > bounds.columns || rows.len() > 1000 {
            return Err(Fault::unknown("SQL result shape exceeds bound"));
        }
        for row in rows {
            if row.len() != *columns {
                return Err(Fault::unknown("SQL row width differs"));
            }
            for s in row.iter().flatten() {
                bytes += s.len();
                if s.len() > bounds.cell_bytes || bytes > bounds.result_bytes {
                    return Err(Fault::unknown("SQL result text exceeds bound"));
                }
            }
        }
    }
    Ok(())
}

/// One quoted keyword, never a shell command or SQL literal substitution.
pub fn arguments(request: &Request) -> Result<Vec<String>, Fault> {
    Ok(vec![format!(
        "BIND({})",
        crate::cl::quote_value(&encode(request)?)
    )])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
}
pub fn record_request(raw: &str) -> Result<(), Fault> {
    if raw.is_empty() || raw.len() > 131072 || raw.contains('\0') {
        return Err(Fault::local("22023", "Invalid bounded record request"));
    }
    Ok(())
}
pub(crate) fn record_reply(output: crate::service::CommandOutput) -> Result<Reply, Fault> {
    let reply = Reply::Record {
        message: output.message,
        tables: output
            .tables
            .into_iter()
            .map(|t| RecordTable {
                columns: t.columns,
                rows: t.rows,
            })
            .collect(),
    };
    validate_record(&reply)?;
    Ok(reply)
}
pub fn validate_record(reply: &Reply) -> Result<(), Fault> {
    let Reply::Record { message, tables } = reply else {
        return Err(Fault::unknown("Record reply required"));
    };
    if message.len() > 8192 || tables.is_empty() || tables.len() > 3 {
        return Err(Fault::unknown("Invalid record result envelope"));
    }
    let mut bytes = message.len();
    for t in tables {
        if t.columns.is_empty() || t.columns.len() > 256 || t.rows.len() > 256 {
            return Err(Fault::unknown("Record table bound"));
        }
        for c in &t.columns {
            if c.is_empty() || c.len() > 128 || c.contains('\0') {
                return Err(Fault::unknown("Record column bound"));
            }
            bytes += c.len();
        }
        for row in &t.rows {
            if row.len() != t.columns.len() {
                return Err(Fault::unknown("Record row width"));
            }
            for v in row.iter().flatten() {
                if v.len() > 65536 {
                    return Err(Fault::unknown("Record cell bound"));
                }
                bytes += v.len();
            }
        }
    }
    if bytes > 131072 {
        return Err(Fault::unknown("Record result byte bound"));
    }
    Ok(())
}
