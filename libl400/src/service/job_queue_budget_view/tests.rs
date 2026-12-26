use super::*;
use crate::scheduler::QueueBinding;
fn view() -> JobQueueBudgetView {
    JobQueueBudgetView {
        queue: "QBATCH".into(),
        object_id: "queue-id".into(),
        declared_as_mb: Some(128),
        reserved_as_mb: 64,
        unclassified: 1,
    }
}
fn response(v: &JobQueueBudgetView) -> Response {
    Response {
        tables: vec![v.table().unwrap()],
        ..Response::status("CPF0000", "budget fixture")
    }
}
#[test]
fn existing_queue_wire_shape_and_null_limit_roundtrip_exactly() {
    let mut v = view();
    for limit in [Some(64), Some(1_048_576), None] {
        v.declared_as_mb = limit;
        let r = response(&v);
        assert_eq!(
            r.tables[0].columns,
            [
                "SCOPE",
                "OBJ",
                "OBJID",
                "ASMB",
                "RESERVED_ASMB",
                "UNCLASSIFIED",
                "KIND"
            ]
        );
        assert_eq!(
            r.tables[0].rows[0],
            vec![
                Some("*JOBQ".into()),
                Some("QSYS/QBATCH".into()),
                Some("queue-id".into()),
                limit.map(|n| n.to_string()),
                Some("64".into()),
                Some("1".into()),
                Some("DECLARED_CLASS_AS_ONLY".into())
            ]
        );
        assert_eq!(
            JobQueueBudgetView::decode(&r, "QBATCH", "queue-id").unwrap(),
            v
        );
    }
}
#[test]
fn limits_reject_noncanonical_out_of_range_and_overflow_without_coercion() {
    assert_eq!(JobQueueBudgetView::parse_limit("*NONE").unwrap(), None);
    for s in [
        "",
        "0",
        "63",
        "1048577",
        "064",
        "+64",
        "64.0",
        " 64",
        "*none",
        "18446744073709551616",
    ] {
        assert!(JobQueueBudgetView::parse_limit(s).is_err(), "{s}");
    }
}
#[test]
fn decoder_rejects_another_target_meaning_partial_rows_and_protocol() {
    let base = response(&view());
    for (column, value) in [
        (0, Some("*SBS")),
        (1, Some("QSYS/OTHER")),
        (2, Some("replacement")),
        (3, Some("*NONE")),
        (4, Some("01")),
        (5, None),
        (6, Some("RSS")),
    ] {
        let mut bad = response(&view());
        bad.tables[0].rows[0][column] = value.map(str::to_string);
        assert!(JobQueueBudgetView::decode(&bad, "QBATCH", "queue-id").is_err());
    }
    let mut bad = response(&view());
    bad.version += 1;
    assert!(JobQueueBudgetView::decode(&bad, "QBATCH", "queue-id").is_err());
    bad = response(&view());
    bad.tables.push(bad.tables[0].clone());
    assert!(JobQueueBudgetView::decode(&bad, "QBATCH", "queue-id").is_err());
    bad = base;
    bad.tables[0].rows[0].pop();
    assert!(JobQueueBudgetView::decode(&bad, "QBATCH", "queue-id").is_err());
}
#[test]
fn snapshot_projection_retains_pin_and_uses_logical_usage_only() {
    let mut s = Snapshot::default();
    s.catalog_queues.insert(
        "QBATCH".into(),
        QueueBinding {
            queue: "QBATCH".into(),
            queue_id: "queue-id".into(),
            subsystem: "QBATCH".into(),
            subsystem_id: "sbs-id".into(),
        },
    );
    s.resources.queues.insert(
        "QBATCH".into(),
        resources::Budget {
            declared_as_mb: 256,
        },
    );
    let v = JobQueueBudgetView::from_snapshot(&s, "QBATCH", "queue-id").unwrap();
    assert_eq!(
        (v.declared_as_mb, v.reserved_as_mb, v.unclassified),
        (Some(256), 0, 0)
    );
    assert!(JobQueueBudgetView::from_snapshot(&s, "QBATCH", "replaced").is_err());
    assert!(JobQueueBudgetView::from_snapshot(&s, "OTHER", "queue-id").is_err());
}
