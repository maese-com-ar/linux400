//! D04A committed metadata only. No I/O, authentication, record images, writes,
//! history recovery, replay, installed inventory or commit-watermark capability.
use crate::service::{CommandOutput, Response, ResultTable};
use std::io;
pub const MAX_ENTRIES: usize = 128;
const COLUMNS: [&str; 10] = [
    "SEQUENCE",
    "OBJECT_ID",
    "CURRENT_LIBRARY",
    "CURRENT_FILE",
    "MEMBER",
    "RRN",
    "OPERATION",
    "SQL_ACTOR_ROLE",
    "TRANSACTION_ID",
    "RECORDED_UTC",
];
const PAGE_COLUMNS: [&str; 7] = [
    "FROMSEQ",
    "MAXENT",
    "COUNT",
    "HAS_MORE",
    "NEXT_FROMSEQ",
    "ORDER",
    "CONSISTENCY",
];
fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.to_string())
}
fn text(value: Option<String>, limit: usize) -> io::Result<String> {
    value
        .filter(|s| !s.is_empty() && s.len() <= limit && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid("Invalid journal metadata text"))
}
fn name(s: &str) -> io::Result<()> {
    if crate::data::name(s).map_err(invalid)? != s {
        return Err(invalid("Noncanonical journal name"));
    }
    Ok(())
}
fn integer(s: &str) -> io::Result<i64> {
    let n = s.parse::<i64>().map_err(invalid)?;
    if n < 1 || s != n.to_string() {
        return Err(invalid(
            "Journal integer must be canonical positive signed64",
        ));
    }
    Ok(n)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub object_id: i64,
    pub library: String,
    pub file: String,
}
impl Binding {
    fn validate(&self) -> io::Result<()> {
        name(&self.library)?;
        name(&self.file)?;
        if self.object_id <= 0 || self.library == "QTEMP" {
            return Err(invalid(
                "Journal requires a permanent positive object binding",
            ));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    from: i64,
    maximum: usize,
}
impl Bounds {
    pub fn new(from: i64, maximum: usize) -> io::Result<Self> {
        if from < 1 || !(1..=MAX_ENTRIES).contains(&maximum) {
            return Err(invalid(
                "Journal FROMSEQ positive signed64 and MAXENT1..128 required",
            ));
        }
        Ok(Self { from, maximum })
    }
    pub fn from_sequence(self) -> i64 {
        self.from
    }
    pub fn maximum(self) -> usize {
        self.maximum
    }
}
/// Bounded database observations, not an authenticated actor or object handle.
#[derive(Debug, Clone)]
pub struct ObservedEntry {
    pub sequence: i64,
    pub object_id: i64,
    pub rrn: i64,
    pub member: Option<String>,
    pub operation: Option<String>,
    pub actor: Option<String>,
    pub transaction: Option<String>,
    pub recorded_utc: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    sequence: i64,
    rrn: i64,
    member: String,
    operation: String,
    actor: String,
    transaction: String,
    recorded_utc: String,
}
impl ObservedEntry {
    fn validate(self, binding: &Binding, previous: i64) -> io::Result<Entry> {
        if self.sequence <= previous || self.object_id != binding.object_id || self.rrn <= 0 {
            return Err(invalid("Invalid journal sequence, object or RRN"));
        }
        let member = text(self.member, 63)?;
        name(&member)?;
        let operation = text(self.operation, 6)?;
        if !matches!(operation.as_str(), "INSERT" | "UPDATE" | "DELETE") {
            return Err(invalid("Unsupported journal operation"));
        }
        let transaction = text(self.transaction, 20)?;
        if !transaction.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("Invalid journal transaction observation"));
        }
        Ok(Entry {
            sequence: self.sequence,
            rrn: self.rrn,
            member,
            operation,
            actor: text(self.actor, 63)?,
            transaction,
            recorded_utc: text(self.recorded_utc, 40)?,
        })
    }
}
/// A validated display page. Does not authenticate a response, resolve a Unix
/// identity or prove completeness between independent committed snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    binding: Option<Binding>,
    bounds: Bounds,
    entries: Vec<Entry>,
    more: bool,
}
impl Page {
    pub fn from_observed(
        binding: Binding,
        bounds: Bounds,
        rows: Vec<ObservedEntry>,
    ) -> io::Result<Self> {
        binding.validate()?;
        if rows.len() > bounds.maximum + 1 {
            return Err(invalid("Journal query exceeds bounded lookahead"));
        }
        let more = rows.len() > bounds.maximum;
        let mut last = bounds.from - 1;
        let mut entries = vec![];
        // Validate the lookahead too. No valid prefix may escape a bad page.
        for row in rows {
            let entry = row.validate(&binding, last)?;
            last = entry.sequence;
            entries.push(entry);
        }
        entries.truncate(bounds.maximum);
        if more {
            entries
                .last()
                .expect("full more page")
                .sequence
                .checked_add(1)
                .ok_or_else(|| invalid("Journal sequence overflow"))?;
        }
        Ok(Self {
            binding: Some(binding),
            bounds,
            entries,
            more,
        })
    }
    pub fn next_from_sequence(&self) -> Option<i64> {
        self.more
            .then(|| self.entries.last().expect("nonempty more page").sequence + 1)
    }
    pub fn tables(&self) -> Vec<ResultTable> {
        let rows = self
            .entries
            .iter()
            .map(|e| {
                let b = self.binding.as_ref().expect("entries have binding");
                [
                    e.sequence.to_string(),
                    b.object_id.to_string(),
                    b.library.clone(),
                    b.file.clone(),
                    e.member.clone(),
                    e.rrn.to_string(),
                    e.operation.clone(),
                    e.actor.clone(),
                    e.transaction.clone(),
                    e.recorded_utc.clone(),
                ]
                .into_iter()
                .map(Some)
                .collect()
            })
            .collect();
        vec![
            ResultTable {
                columns: COLUMNS.map(String::from).into(),
                rows,
            },
            ResultTable {
                columns: PAGE_COLUMNS.map(String::from).into(),
                rows: vec![vec![
                    Some(self.bounds.from.to_string()),
                    Some(self.bounds.maximum.to_string()),
                    Some(self.entries.len().to_string()),
                    Some(if self.more { "YES" } else { "NO" }.into()),
                    self.next_from_sequence().map(|n| n.to_string()),
                    Some("ALLOCATION_SEQUENCE".into()),
                    Some("COMMITTED_SNAPSHOT_NOT_WATERMARK".into()),
                ]],
            },
        ]
    }
    pub fn output(&self) -> io::Result<CommandOutput> {
        let tables = self.tables();
        if serde_json::to_vec(&tables)?.len() > 512 * 1024 {
            return Err(invalid("Journal metadata exceeds result limit"));
        }
        Ok(CommandOutput {
            message: tables
                .iter()
                .map(ResultTable::display)
                .collect::<Vec<_>>()
                .join("\n"),
            tables,
        })
    }
    pub fn from_tables(tables: &[ResultTable]) -> io::Result<Self> {
        if tables.len() != 2
            || tables[0].columns != COLUMNS
            || tables[1].columns != PAGE_COLUMNS
            || tables[1].rows.len() != 1
            || tables[1].rows[0].len() != 7
        {
            return Err(invalid("Journal tables do not match D04A schema"));
        }
        let p = &tables[1].rows[0];
        let value = |i: usize| {
            p[i].as_deref()
                .ok_or_else(|| invalid("Incomplete journal page"))
        };
        let from = integer(value(0)?)?;
        let maximum = integer(value(1)?)?;
        let bounds = Bounds::new(from, usize::try_from(maximum).map_err(invalid)?)?;
        let count = value(2)?.parse::<usize>().map_err(invalid)?;
        if value(2)? != count.to_string() || count != tables[0].rows.len() || count > bounds.maximum
        {
            return Err(invalid("Invalid journal page count"));
        }
        let more = match value(3)? {
            "YES" => true,
            "NO" => false,
            _ => return Err(invalid("Invalid journal more flag")),
        };
        if value(5)? != "ALLOCATION_SEQUENCE" || value(6)? != "COMMITTED_SNAPSHOT_NOT_WATERMARK" {
            return Err(invalid("Unsupported journal consistency claim"));
        }
        let mut binding = None;
        let mut entries = vec![];
        let mut previous = from - 1;
        for row in &tables[0].rows {
            if row.len() != 10 {
                return Err(invalid("Journal row width differs"));
            }
            let cell = |i: usize| {
                row[i]
                    .as_deref()
                    .ok_or_else(|| invalid("Incomplete journal entry"))
            };
            let b = Binding {
                object_id: integer(cell(1)?)?,
                library: cell(2)?.into(),
                file: cell(3)?.into(),
            };
            b.validate()?;
            if binding.as_ref().is_some_and(|old| old != &b) {
                return Err(invalid("Journal entries mix object bindings"));
            }
            let entry = ObservedEntry {
                sequence: integer(cell(0)?)?,
                object_id: b.object_id,
                rrn: integer(cell(5)?)?,
                member: row[4].clone(),
                operation: row[6].clone(),
                actor: row[7].clone(),
                transaction: row[8].clone(),
                recorded_utc: row[9].clone(),
            }
            .validate(&b, previous)?;
            previous = entry.sequence;
            entries.push(entry);
            binding = Some(b);
        }
        let next = p[4].as_deref().map(integer).transpose()?;
        let expected = if more {
            if count != bounds.maximum || count == 0 {
                return Err(invalid("Journal more page must be full"));
            }
            Some(
                previous
                    .checked_add(1)
                    .ok_or_else(|| invalid("Journal sequence overflow"))?,
            )
        } else {
            None
        };
        if next != expected {
            return Err(invalid(
                "Journal continuation does not follow last displayed allocation",
            ));
        }
        Ok(Self {
            binding,
            bounds,
            entries,
            more,
        })
    }
    pub fn display_lines(&self) -> Vec<String> {
        let mut lines = vec![
            "Committed snapshot; allocation order only.".into(),
            "NOT a commit watermark or recovery checkpoint.".into(),
            "SQL_ACTOR_ROLE is a stored SQL role, not Unix identity.".into(),
            "Names are current bindings, not historical names.".into(),
            "Reinspect older ranges for commits allocated earlier.".into(),
            format!(
                "FROMSEQ {} MAXENT {} COUNT {}",
                self.bounds.from,
                self.bounds.maximum,
                self.entries.len()
            ),
        ];
        for row in self.tables()[0].rows.iter() {
            lines.push(String::new());
            for (k, v) in COLUMNS.iter().zip(row) {
                let v = v.as_deref().expect("validated entry");
                if k.len() + 2 + v.len() > 72 {
                    lines.push(format!("{k}:"));
                    lines.push(format!("  {v}"));
                } else {
                    lines.push(format!("{k}: {v}"));
                }
            }
        }
        lines.push(String::new());
        lines.push(match self.next_from_sequence() {
            Some(n) => format!("HAS_MORE YES; NEXT_FROMSEQ {n} (inspection aid only)"),
            None => "HAS_MORE NO in this snapshot; completeness not proved.".into(),
        });
        lines
    }
}
pub fn project_response(response: &Response) -> io::Result<Vec<String>> {
    if response.version != crate::service::PROTOCOL_VERSION || !response.succeeded() {
        return Err(invalid(format!("Journal unavailable: {}", response.code)));
    }
    Page::from_tables(&response.tables).map(|page| page.display_lines())
}
#[cfg(test)]
mod tests;
