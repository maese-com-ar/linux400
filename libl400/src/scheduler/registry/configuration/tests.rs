//! Shared writer primitives and real table consumers. Data-only, no open/store,
//! session preparation, dispatch, recovery, process observation or host controls.
use super::*;
use crate::scheduler::queue_control::QueueChange;
fn source() -> cohort::Input {
    serde_json::from_str(include_str!(
        "../../../../tests/fixtures/job-registry-cohort.json"
    ))
    .unwrap()
}
fn fixture() -> (cohort::Candidate, Registry) {
    let candidate = cohort::Candidate::convert(source()).unwrap();
    let registry = Registry::read(candidate.scheduler.as_bytes()).unwrap();
    (candidate, registry)
}
fn reference(name: &str, id: &str) -> Reference {
    Reference::new(name, id).unwrap()
}
#[test]
fn complete_cohort_configuration_uses_shared_writers_and_typed_consumers_without_losing_sidecars() {
    let (before, mut r) = fixture();
    let q = reference("QSYS/WORK", "qid");
    let s = reference("QSYS/SBS", "sid");
    let jobs = serde_json::to_vec(&r.snapshot().jobs).unwrap();
    let cursors = serde_json::to_vec(&r.snapshot().cursors).unwrap();
    r.configure_subsystem(
        &s,
        Subsystem {
            active: true,
            max_active: 3,
        },
    )
    .unwrap();
    r.configure_queue(
        &q,
        JobQueue {
            subsystem: s.name.as_str().into(),
            held: false,
            max_active: 2,
        },
    )
    .unwrap();
    assert!(
        r.change_reviewed_queue(&q, QueueChange::Hold(true))
            .unwrap()
            .held
    );
    r.change_reviewed_queue(&q, QueueChange::MaxActive(3))
        .unwrap();
    r.set_resource_budget(
        resources::Scope::Queue,
        &q,
        Some(resources::Budget {
            declared_as_mb: 128,
        }),
    )
    .unwrap();
    r.set_resource_budget(
        resources::Scope::Subsystem,
        &s,
        Some(resources::Budget {
            declared_as_mb: 256,
        }),
    )
    .unwrap();
    let view = crate::service::JobQueueView::from_registry(&r, &q).unwrap();
    assert!(view.held && view.subsystem_active);
    assert_eq!(view.max_active, 3);
    assert_eq!(view.subsystem_max_active, 3);
    assert_eq!(
        view.table().unwrap().rows[0][0].as_deref(),
        Some("QSYS/WORK")
    );
    let budget = crate::service::JobQueueBudgetView::from_registry(&r, &q).unwrap();
    assert_eq!(budget.declared_as_mb, Some(128));
    assert_eq!(budget.reserved_as_mb, 0);
    assert_eq!(budget.table().unwrap().rows[0][3].as_deref(), Some("128"));
    let input = source();
    let after = cohort::Candidate::convert(cohort::Input {
        catalog: None,
        directory: input.directory,
        scheduler: String::from_utf8(r.encode_cold().unwrap()).unwrap(),
        sessions: before.sessions.clone(),
        pools: before.pools.clone(),
    })
    .unwrap();
    assert_eq!(after.sessions, before.sessions);
    assert_eq!(after.pools, before.pools);
    assert_eq!(serde_json::to_vec(&r.snapshot().jobs).unwrap(), jobs);
    assert_eq!(serde_json::to_vec(&r.snapshot().cursors).unwrap(), cursors);
    r.set_resource_budget(resources::Scope::Queue, &q, None)
        .unwrap();
    assert_eq!(
        crate::service::JobQueueBudgetView::from_registry(&r, &q)
            .unwrap()
            .declared_as_mb,
        None
    );
    assert_eq!(serde_json::to_vec(&r.snapshot().jobs).unwrap(), jobs);
}
#[test]
fn failed_review_limits_or_association_leave_the_whole_candidate_unchanged() {
    let (_, mut r) = fixture();
    let q = reference("QSYS/WORK", "qid");
    let s = reference("QSYS/SBS", "sid");
    let before = r.encode_cold().unwrap();
    assert!(
        r.configure_queue(
            &q,
            JobQueue {
                subsystem: "APPA/SBS".into(),
                held: false,
                max_active: 2
            }
        )
        .is_err()
    );
    assert!(
        r.configure_queue(
            &q,
            JobQueue {
                subsystem: "QSYS/SBS".into(),
                held: false,
                max_active: 0
            }
        )
        .is_err()
    );
    assert!(
        r.configure_subsystem(
            &s,
            Subsystem {
                active: true,
                max_active: 0
            }
        )
        .is_err()
    );
    assert!(
        r.change_reviewed_queue(&reference("QSYS/WORK", "stale"), QueueChange::Hold(false))
            .is_err()
    );
    assert!(
        r.change_reviewed_queue(&q, QueueChange::MaxActive(0))
            .is_err()
    );
    assert!(
        r.configure_subsystem(
            &reference("QSYS/SBS", "stale"),
            Subsystem {
                active: true,
                max_active: 1
            }
        )
        .is_err()
    );
    assert!(
        r.set_resource_budget(
            resources::Scope::Queue,
            &q,
            Some(resources::Budget { declared_as_mb: 1 })
        )
        .is_err()
    );
    assert!(
        r.set_resource_budget(resources::Scope::Profile, &q, None)
            .is_err()
    );
    assert_eq!(r.encode_cold().unwrap(), before);
}
#[test]
fn homonymous_configuration_and_budgets_do_not_cross_libraries_or_object_ids() {
    let mut r = Registry::default();
    for lib in ["APPA", "APPB"] {
        let s = reference(&format!("{lib}/SBS"), &format!("s-{lib}"));
        let q = reference(&format!("{lib}/WORK"), &format!("q-{lib}"));
        r.register_subsystem(&s, 2).unwrap();
        r.register_queue(&q, &s, 2).unwrap();
    }
    let a = reference("APPA/WORK", "q-APPA");
    let b = reference("APPB/WORK", "q-APPB");
    let old = crate::service::JobQueueView::from_registry(&r, &b).unwrap();
    r.change_reviewed_queue(&a, QueueChange::Hold(false))
        .unwrap();
    r.set_resource_budget(
        resources::Scope::Queue,
        &a,
        Some(resources::Budget { declared_as_mb: 64 }),
    )
    .unwrap();
    assert_eq!(
        crate::service::JobQueueView::from_registry(&r, &b).unwrap(),
        old
    );
    assert_eq!(
        crate::service::JobQueueBudgetView::from_registry(&r, &b)
            .unwrap()
            .declared_as_mb,
        None
    );
    let before = r.encode_cold().unwrap();
    assert!(
        r.set_resource_budget(
            resources::Scope::Queue,
            &reference("APPB/WORK", "q-APPA"),
            None
        )
        .is_err()
    );
    assert_eq!(r.encode_cold().unwrap(), before);
}
#[test]
fn uncertain_attempt_is_data_only_and_prevents_every_offline_configuration_write() {
    let (_, mut r) = fixture();
    let j = r.state.jobs.get_mut(&1).unwrap();
    j.state = JobState::Interrupted;
    j.result = Some(JobResult::Interrupted);
    j.process = None;
    r.state.validate().unwrap();
    let before = serde_json::to_vec(r.snapshot()).unwrap();
    let q = reference("QSYS/WORK", "qid");
    let s = reference("QSYS/SBS", "sid");
    assert!(
        r.change_reviewed_queue(&q, QueueChange::Hold(false))
            .is_err()
    );
    assert!(
        r.configure_queue(
            &q,
            JobQueue {
                subsystem: "QSYS/SBS".into(),
                held: false,
                max_active: 1
            }
        )
        .is_err()
    );
    assert!(
        r.configure_subsystem(
            &s,
            Subsystem {
                active: true,
                max_active: 1
            }
        )
        .is_err()
    );
    assert!(
        r.set_resource_budget(resources::Scope::Queue, &q, None)
            .is_err()
    );
    assert_eq!(serde_json::to_vec(r.snapshot()).unwrap(), before);
}
#[test]
fn original_schema16_uses_the_same_writer_functions_and_still_rejects_qualified_keys() {
    let mut state = Snapshot::default();
    subsystem(
        &mut state,
        "SBS",
        Subsystem {
            active: false,
            max_active: 2,
        },
    )
    .unwrap();
    queue(
        &mut state,
        "WORK",
        JobQueue {
            subsystem: "SBS".into(),
            held: true,
            max_active: 2,
        },
    )
    .unwrap();
    state.catalog_subsystems.insert("SBS".into(), "sid".into());
    state.catalog_queues.insert(
        "WORK".into(),
        QueueBinding {
            queue: "WORK".into(),
            queue_id: "qid".into(),
            subsystem: "SBS".into(),
            subsystem_id: "sid".into(),
        },
    );
    state.validate().unwrap();
    let b = resources::Budget { declared_as_mb: 64 };
    resources::set(&mut state, resources::Scope::Queue, "WORK", Some(b)).unwrap();
    queue_control::change(&mut state, "WORK", "qid", QueueChange::Hold(false)).unwrap();
    state.validate().unwrap();
    let before = serde_json::to_vec(&state).unwrap();
    assert!(
        subsystem(
            &mut state,
            "APPA/SBS",
            Subsystem {
                active: true,
                max_active: 1
            }
        )
        .is_err()
    );
    assert!(
        queue(
            &mut state,
            "QSYS/WORK",
            JobQueue {
                subsystem: "SBS".into(),
                held: false,
                max_active: 1
            }
        )
        .is_err()
    );
    assert!(resources::set(&mut state, resources::Scope::Queue, "QSYS/WORK", None).is_err());
    assert_eq!(serde_json::to_vec(&state).unwrap(), before);
}
