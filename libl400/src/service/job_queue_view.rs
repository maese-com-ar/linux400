//! Typed queue configuration, without process observations or user/job contents.
//! A projection is not authorization: the service checks current rights/pins first.
use super::{PROTOCOL_VERSION, Response, ResultTable};
use crate::scheduler::Snapshot;
use crate::scheduler::registry::{QualifiedName, Reference, Registry};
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
/// Preserve bare legacy tables; qualified reads require explicit permanent names.
pub(super) fn qualified(value: &str) -> io::Result<bool> {
    if value.contains('/') {
        QualifiedName::parse(value)?;
        Ok(true)
    } else {
        crate::object::validate_object_name(value).map_err(invalid)?;
        Ok(false)
    }
}
pub(super) fn spec(value: &str) -> io::Result<String> {
    Ok(if qualified(value)? {
        value.into()
    } else {
        format!("QSYS/{value}")
    })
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
        if qualified(&self.queue)? != qualified(&self.subsystem)? {
            return Err(invalid("Mixed legacy/qualified queue and subsystem"));
        }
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

    /// Read-only projection from an already validated offline registry. Exact ID
    /// matching is consistency, never caller authority or installed activation.
    pub fn from_registry(registry: &Registry, queue: &Reference) -> io::Result<Self> {
        registry.queue(queue)?;
        Self::from_snapshot(registry.snapshot(), queue.name.as_str())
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

    fn registry() -> Registry {
        let mut r = Registry::default();
        for (lib, n) in [("APPA", 1), ("APPB", 3)] {
            let s = Reference::new(&format!("{lib}/SBS"), &format!("{lib}-sbs")).unwrap();
            let q = Reference::new(&format!("{lib}/WORK"), &format!("{lib}-queue")).unwrap();
            r.register_subsystem(&s, n).unwrap();
            r.register_queue(&q, &s, n).unwrap();
        }
        let mut data: serde_json::Value =
            serde_json::from_slice(&r.encode_cold().unwrap()).unwrap();
        data["resources"]["queues"] = serde_json::json!({"APPA/WORK":{"declared_as_mb":128},"APPB/WORK":{"declared_as_mb":512}});
        Registry::read(&serde_json::to_vec(&data).unwrap()).unwrap()
    }
    #[test]
    fn qualified_registry_names_ids_subsystems_and_budgets_roundtrip_without_activation() {
        use crate::service::JobQueueBudgetView;
        let r = registry();
        let before = r.encode_cold().unwrap();
        for (lib, n, cap) in [("APPA", 1, 128), ("APPB", 3, 512)] {
            let q = Reference::new(&format!("{lib}/WORK"), &format!("{lib}-queue")).unwrap();
            let v = JobQueueView::from_registry(&r, &q).unwrap();
            assert_eq!(v.queue, q.name.as_str());
            assert_eq!(v.subsystem, format!("{lib}/SBS"));
            assert_eq!(v.max_active, n);
            assert_eq!(
                JobQueueView::decode(&response(&v), q.name.as_str()).unwrap(),
                v
            );
            let b = JobQueueBudgetView::from_registry(&r, &q).unwrap();
            let out = Response {
                tables: vec![b.table().unwrap()],
                ..Response::status("CPF0000", "offline projection")
            };
            assert_eq!(out.tables[0].rows[0][1].as_deref(), Some(q.name.as_str()));
            assert_eq!(
                JobQueueBudgetView::decode(&out, q.name.as_str(), &q.object_id).unwrap(),
                b
            );
            assert_eq!(
                (b.declared_as_mb, b.reserved_as_mb, b.unclassified),
                (Some(cap), 0, 0)
            );
        }
        assert_eq!(
            r.encode_cold().unwrap(),
            before,
            "read-only projection must not activate/write/convert state"
        );
    }
    #[test]
    fn qualified_read_rejects_replacement_other_library_and_mixed_or_temporary_names() {
        use crate::service::JobQueueBudgetView;
        let r = registry();
        for (name, id) in [("APPA/WORK", "APPB-queue"), ("MISSING/WORK", "APPA-queue")] {
            let q = Reference::new(name, id).unwrap();
            assert!(JobQueueView::from_registry(&r, &q).is_err());
            assert!(JobQueueBudgetView::from_registry(&r, &q).is_err());
        }
        let q = Reference::new("APPA/WORK", "APPA-queue").unwrap();
        let mut v = JobQueueView::from_registry(&r, &q).unwrap();
        assert!(JobQueueView::decode(&response(&v), "APPB/WORK").is_err());
        assert!(JobQueueView::decode(&response(&v), "WORK").is_err());
        let b = JobQueueBudgetView::from_registry(&r, &q).unwrap();
        let out = Response {
            tables: vec![b.table().unwrap()],
            ..Response::status("CPF0000", "projection")
        };
        assert!(JobQueueBudgetView::decode(&out, "APPB/WORK", "APPB-queue").is_err());
        for name in ["SBS", "QTEMP/SBS", "*LIBL/SBS", "APPA/SBS/EXTRA"] {
            v.subsystem = name.into();
            assert!(v.table().is_err(), "{name}");
        }
    }
    #[test]
    fn legacy_codec_projection_is_qualified_but_existing_live_wire_stays_bare() {
        let legacy = snapshot();
        let bytes = serde_json::to_vec(&legacy).unwrap();
        let r = Registry::read(&bytes).unwrap();
        let q = Reference::new("QSYS/QBATCH", "q-id").unwrap();
        let v = JobQueueView::from_registry(&r, &q).unwrap();
        assert_eq!(v.queue, "QSYS/QBATCH");
        assert_eq!(v.subsystem, "QSYS/QBATCH");
        assert_eq!(
            projected().table().unwrap().rows[0][0].as_deref(),
            Some("QBATCH")
        );
        assert_eq!(serde_json::to_vec(&legacy).unwrap(), bytes);
    }
}
