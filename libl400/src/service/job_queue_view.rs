//! Typed queue configuration, without process observations or user/job contents.
//! A projection is not authorization: the service checks current rights/pins first.
use super::{PROTOCOL_VERSION, Response, ResultTable};
use crate::scheduler::Snapshot;
use std::io;

const COLUMNS: [&str; 8] = [
    "JOBQ",
    "OBJID",
    "SBS",
    "SBSID",
    "HELD",
    "MAXACT",
    "SBS_ACTIVE",
    "SBS_MAXACT",
];
fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}
fn identity(value: &str) -> io::Result<()> {
    if value.is_empty() || value.len() > 128 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid queue/subsystem identity"));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobQueueView {
    pub queue: String,
    pub object_id: String,
    pub subsystem: String,
    pub subsystem_id: String,
    pub held: bool,
    pub max_active: u32,
    pub subsystem_active: bool,
    pub subsystem_max_active: u32,
}
impl JobQueueView {
    fn validate(&self) -> io::Result<()> {
        crate::object::validate_object_name(&self.queue).map_err(invalid)?;
        crate::object::validate_object_name(&self.subsystem).map_err(invalid)?;
        identity(&self.object_id)?;
        identity(&self.subsystem_id)?;
        if self.object_id == self.subsystem_id
            || self.max_active == 0
            || self.subsystem_max_active == 0
        {
            return Err(invalid(
                "Invalid queue limits or duplicate catalog identity",
            ));
        }
        Ok(())
    }

    /// Trusted model projection only; no filesystem, NSS or authority lookup.
    pub fn from_snapshot(snapshot: &Snapshot, queue: &str) -> io::Result<Self> {
        let binding = snapshot
            .catalog_queues
            .get(queue)
            .ok_or_else(|| invalid("Queue is not pinned"))?;
        let settings = snapshot
            .queues
            .get(queue)
            .ok_or_else(|| invalid("Queue is not configured"))?;
        if binding.queue != queue
            || binding.subsystem != settings.subsystem
            || snapshot.catalog_subsystems.get(&binding.subsystem) != Some(&binding.subsystem_id)
        {
            return Err(invalid(
                "Queue/subsystem association differs from pinned identity",
            ));
        }
        let subsystem = snapshot
            .subsystems
            .get(&settings.subsystem)
            .ok_or_else(|| invalid("Subsystem is not configured"))?;
        let view = Self {
            queue: queue.into(),
            object_id: binding.queue_id.clone(),
            subsystem: binding.subsystem.clone(),
            subsystem_id: binding.subsystem_id.clone(),
            held: settings.held,
            max_active: settings.max_active,
            subsystem_active: subsystem.active,
            subsystem_max_active: subsystem.max_active,
        };
        view.validate()?;
        Ok(view)
    }

    pub fn table(&self) -> io::Result<ResultTable> {
        self.validate()?;
        Ok(ResultTable {
            columns: COLUMNS.map(String::from).into(),
            rows: vec![vec![
                Some(self.queue.clone()),
                Some(self.object_id.clone()),
                Some(self.subsystem.clone()),
                Some(self.subsystem_id.clone()),
                Some(if self.held { "YES" } else { "NO" }.into()),
                Some(self.max_active.to_string()),
                Some(if self.subsystem_active { "YES" } else { "NO" }.into()),
                Some(self.subsystem_max_active.to_string()),
            ]],
        })
    }

    pub fn decode(response: &Response, expected_queue: &str) -> io::Result<Self> {
        if response.version != PROTOCOL_VERSION || !response.succeeded() {
            return Err(io::Error::other(format!(
                "{} {}",
                response.code, response.message
            )));
        }
        if response.tables.len() != 1
            || response.tables[0].columns != COLUMNS
            || response.tables[0].rows.len() != 1
        {
            return Err(invalid("One exact queue configuration table required"));
        }
        let row = &response.tables[0].rows[0];
        if row.len() != COLUMNS.len() || row.iter().any(Option::is_none) {
            return Err(invalid("Incomplete queue configuration"));
        }
        let value = |index: usize| row[index].as_deref().unwrap();
        let boolean = |index| match value(index) {
            "YES" => Ok(true),
            "NO" => Ok(false),
            _ => Err(invalid("Invalid queue configuration flag")),
        };
        let limit = |index| {
            let text = value(index);
            let number = text
                .parse::<u32>()
                .map_err(|_| invalid("Invalid dispatch limit"))?;
            if number == 0 || number.to_string() != text {
                return Err(invalid("Invalid dispatch limit"));
            }
            Ok(number)
        };
        let view = Self {
            queue: value(0).into(),
            object_id: value(1).into(),
            subsystem: value(2).into(),
            subsystem_id: value(3).into(),
            held: boolean(4)?,
            max_active: limit(5)?,
            subsystem_active: boolean(6)?,
            subsystem_max_active: limit(7)?,
        };
        view.validate()?;
        if view.queue != expected_queue {
            return Err(invalid("Runtime returned another queue"));
        }
        Ok(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{JobQueue, QueueBinding, Subsystem};

    fn snapshot() -> Snapshot {
        let mut snapshot = Snapshot::default();
        snapshot.subsystems.insert(
            "QBATCH".into(),
            Subsystem {
                active: true,
                max_active: 2,
            },
        );
        snapshot.queues.insert(
            "QBATCH".into(),
            JobQueue {
                subsystem: "QBATCH".into(),
                held: false,
                max_active: 2,
            },
        );
        snapshot
            .catalog_subsystems
            .insert("QBATCH".into(), "s-id".into());
        snapshot.catalog_queues.insert(
            "QBATCH".into(),
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "q-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "s-id".into(),
            },
        );
        snapshot
    }
    fn projected() -> JobQueueView {
        JobQueueView::from_snapshot(&snapshot(), "QBATCH").unwrap()
    }
    fn response(view: &JobQueueView) -> Response {
        Response {
            version: PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "queue".into(),
            session: None,
            tables: vec![view.table().unwrap()],
        }
    }

    #[test]
    fn actual_scheduler_projection_roundtrips_without_host_metrics() {
        let view = projected();
        assert_eq!(
            JobQueueView::decode(&response(&view), "QBATCH").unwrap(),
            view
        );
        assert_eq!(view.max_active, 2);
        assert!(view.subsystem_active);
        assert_eq!(response(&view).tables[0].columns, COLUMNS);
    }

    #[test]
    fn malformed_failure_or_wrong_queue_never_yields_a_partial_view() {
        let view = projected();
        let mut cases = Vec::new();
        let mut r = response(&view);
        r.version += 1;
        cases.push(r);
        let mut r = response(&view);
        r.code = "CPF9802".into();
        cases.push(r);
        let mut r = response(&view);
        r.tables.clear();
        cases.push(r);
        let mut r = response(&view);
        r.tables.push(r.tables[0].clone());
        cases.push(r);
        let mut r = response(&view);
        r.tables[0].columns[0] = "OTHER".into();
        cases.push(r);
        let mut r = response(&view);
        let duplicate = r.tables[0].rows[0].clone();
        r.tables[0].rows.push(duplicate);
        cases.push(r);
        let mut r = response(&view);
        r.tables[0].rows[0].pop();
        cases.push(r);
        for (index, value) in [
            (0, "OTHER"),
            (0, "BAD/NAME"),
            (1, ""),
            (1, "two ids"),
            (3, "q-id"),
            (4, "true"),
            (5, "0"),
            (5, "4294967296"),
            (5, "+1"),
            (5, "01"),
            (6, "MAYBE"),
            (7, "0"),
        ] {
            let mut r = response(&view);
            r.tables[0].rows[0][index] = Some(value.into());
            cases.push(r);
        }
        for index in 0..COLUMNS.len() {
            let mut r = response(&view);
            r.tables[0].rows[0][index] = None;
            cases.push(r);
        }
        for r in cases {
            assert!(JobQueueView::decode(&r, "QBATCH").is_err());
        }
    }

    #[test]
    fn missing_or_divergent_pins_are_not_inferred_from_names() {
        assert!(JobQueueView::from_snapshot(&Snapshot::default(), "QBATCH").is_err());
        let mut snapshot = snapshot();
        snapshot
            .catalog_subsystems
            .insert("QBATCH".into(), "new-id".into());
        assert!(JobQueueView::from_snapshot(&snapshot, "QBATCH").is_err());
    }
}
