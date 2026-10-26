//! Declared class-AS reservations only. No host memory metric or authorization.
use super::{PROTOCOL_VERSION, Response, ResultTable};
use crate::scheduler::{
    Snapshot,
    resources::{self, Scope},
};
use std::io;

const COLUMNS: [&str; 7] = [
    "SCOPE",
    "OBJ",
    "OBJID",
    "ASMB",
    "RESERVED_ASMB",
    "UNCLASSIFIED",
    "KIND",
];
const KIND: &str = "DECLARED_CLASS_AS_ONLY";
fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.to_string())
}
fn identity(id: &str) -> io::Result<()> {
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid queue budget identity"));
    }
    Ok(())
}
fn number(text: &str) -> io::Result<u64> {
    let n = text.parse::<u64>().map_err(invalid)?;
    if n.to_string() != text {
        return Err(invalid("Canonical unsigned budget number required"));
    }
    Ok(n)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobQueueBudgetView {
    pub queue: String,
    pub object_id: String,
    pub declared_as_mb: Option<u64>,
    pub reserved_as_mb: u64,
    pub unclassified: u64,
}
impl JobQueueBudgetView {
    /// Same existing logical limit; None removes the queue budget, not reservations.
    pub fn parse_limit(text: &str) -> io::Result<Option<u64>> {
        if text == "*NONE" {
            return Ok(None);
        }
        let n = number(text)?;
        if !(64..=1_048_576).contains(&n) {
            return Err(invalid("ASMB requires 64..1048576 MiB or *NONE"));
        }
        Ok(Some(n))
    }
    fn validate(&self) -> io::Result<()> {
        super::job_queue_view::qualified(&self.queue)?;
        identity(&self.object_id)?;
        if let Some(n) = self.declared_as_mb {
            Self::parse_limit(&n.to_string())?;
        }
        Ok(())
    }
    /// Declared logical reservations only, from validated offline state.
    pub fn from_registry(
        registry: &crate::scheduler::registry::Registry,
        queue: &crate::scheduler::registry::Reference,
    ) -> io::Result<Self> {
        registry.queue(queue)?;
        Self::from_snapshot(registry.snapshot(), queue.name.as_str(), &queue.object_id)
    }
    /// Projection after the service's existing authority, catalog and binding checks.
    pub fn from_snapshot(state: &Snapshot, queue: &str, object_id: &str) -> io::Result<Self> {
        let binding = state
            .catalog_queues
            .get(queue)
            .ok_or_else(|| invalid("Budget queue is not pinned"))?;
        if binding.queue != queue || binding.queue_id != object_id {
            return Err(invalid("Budget queue identity differs"));
        }
        let usage = resources::usage(state, Scope::Queue, queue)?;
        let view = Self {
            queue: queue.into(),
            object_id: object_id.into(),
            declared_as_mb: resources::budget(state, Scope::Queue, queue).map(|b| b.declared_as_mb),
            reserved_as_mb: usage.declared_as_mb,
            unclassified: usage.unclassified,
        };
        view.validate()?;
        Ok(view)
    }
    pub fn table(&self) -> io::Result<ResultTable> {
        self.validate()?;
        Ok(ResultTable {
            columns: COLUMNS.map(String::from).into(),
            rows: vec![vec![
                Some("*JOBQ".into()),
                Some(super::job_queue_view::spec(&self.queue)?),
                Some(self.object_id.clone()),
                self.declared_as_mb.map(|n| n.to_string()),
                Some(self.reserved_as_mb.to_string()),
                Some(self.unclassified.to_string()),
                Some(KIND.into()),
            ]],
        })
    }
    pub fn decode(response: &Response, queue: &str, object_id: &str) -> io::Result<Self> {
        if response.version != PROTOCOL_VERSION || !response.succeeded() {
            return Err(invalid(format!("{} {}", response.code, response.message)));
        }
        if response.tables.len() != 1
            || response.tables[0].columns != COLUMNS
            || response.tables[0].rows.len() != 1
        {
            return Err(invalid("One exact JOBQ budget table required"));
        }
        let row = &response.tables[0].rows[0];
        if row.len() != 7 || [0, 1, 2, 4, 5, 6].iter().any(|i| row[*i].is_none()) {
            return Err(invalid("Incomplete JOBQ budget row"));
        }
        let value = |n: usize| row[n].as_deref().unwrap();
        if value(0) != "*JOBQ"
            || value(1) != super::job_queue_view::spec(queue)?
            || value(2) != object_id
            || value(6) != KIND
        {
            return Err(invalid("JOBQ budget target or meaning differs"));
        }
        let limit = row[3]
            .as_deref()
            .map(|s| {
                Self::parse_limit(s)
                    .and_then(|n| n.ok_or_else(|| invalid("Absent limit must be NULL")))
            })
            .transpose()?;
        let view = Self {
            queue: queue.into(),
            object_id: object_id.into(),
            declared_as_mb: limit,
            reserved_as_mb: number(value(4))?,
            unclassified: number(value(5))?,
        };
        view.validate()?;
        Ok(view)
    }
}

#[cfg(test)]
mod tests;
