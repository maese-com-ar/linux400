use super::*;
use calendar::{Admission, Cadence, CapturedZone, Fold, MissedPolicy};

fn reference(spec: &str, id: &str) -> Reference {
    Reference::new(spec, id).unwrap()
}
fn policy() -> ExecutionPolicy {
    let r = DefinitionRef {
        spec: "APP/DEF".into(),
        id: "def-id".into(),
        digest: "a".repeat(64),
    };
    ExecutionPolicy {
        jobd: r.clone(),
        class: r.clone(),
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 5,
        run_priority: Some(42),
        aging_step: Some(2),
        routing: Some(routing::RoutingAdmission {
            rule: r,
            data: "BATCH".into(),
            subsystem: "SBS".into(),
            subsystem_id: "sid".into(),
        }),
    }
}
pub(super) fn legacy() -> Snapshot {
    let mut s = Snapshot::default();
    insert_subsystem(&mut s, "SBS", "sid", 2).unwrap();
    let binding = QueueBinding {
        queue: "WORK".into(),
        queue_id: "qid".into(),
        subsystem: "SBS".into(),
        subsystem_id: "sid".into(),
    };
    insert_queue(&mut s, binding.clone(), 2).unwrap();
    let context = JobContext {
        uid: 7,
        gid: 8,
        supplementary_gids: vec![9],
        profile: "OWNER".into(),
        current_library: "APP".into(),
        library_list: vec!["APP".into(), "QGPL".into()],
    };
    let job = ScheduledJob {
        number: 1,
        name: "OLD".into(),
        queue: "WORK".into(),
        context: context.clone(),
        command: "CALL PGM(APP/OLD)".into(),
        priority: 50,
        dispatch_age: Some(11),
        policy: Some(policy()),
        host_execution_seconds: execution::DEFAULT_SECONDS,
        binding: Some(binding.clone()),
        occurrence: None,
        series: None,
        cursor: None,
        state: JobState::Cancelled,
        process: None,
        result: Some(JobResult::Cancelled),
    };
    s.jobs.insert(1, job.clone());
    let zone = CapturedZone::from_bytes(
        "Etc/UTC",
        include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
    )
    .unwrap();
    let first = "2030-01-01T00:00:00";
    let occurrence = zone
        .resolve(first, Fold::Reject, 10, MissedPolicy::RunOnce)
        .unwrap();
    let mut cursor_job = job.clone();
    cursor_job.number = 2;
    cursor_job.name = "CURSOR".into();
    cursor_job.state = JobState::Held;
    cursor_job.result = None;
    cursor_job.occurrence = Some(occurrence.clone());
    cursor_job.cursor = Some(cursors::Member {
        cursor: 2,
        ordinal: 1,
    });
    s.jobs.insert(2, cursor_job.clone());
    s.cursors.insert(
        2,
        cursors::Cursor {
            id: 2,
            template: cursors::Template {
                admission: Admission {
                    name: cursor_job.name,
                    queue: "WORK".into(),
                    command: job.command.clone(),
                    context,
                    priority: job.priority,
                    policy: job.policy.clone(),
                    host_execution_seconds: job.host_execution_seconds,
                },
                start_local: first.into(),
                zone: zone.clone(),
                cadence: Cadence::Daily,
                fold: Fold::Reject,
                grace: 10,
                missed: MissedPolicy::RunOnce,
                window: 1,
            },
            binding: Some(binding),
            next_ordinal: 2,
            next_local: Some("2030-01-02T00:00:00".into()),
            status: cursors::Status::Held,
            block: None,
        },
    );
    let mut done = job.clone();
    done.number = 3;
    done.state = JobState::Completed;
    done.process = Some(ProcessIdentity {
        pid: 424242,
        boot_id: "synthetic-fixture".into(),
        start_ticks: 55,
    });
    done.result = Some(JobResult::Exit(0));
    s.jobs.insert(3, done);
    let mut uncertain_ack = job.clone();
    uncertain_ack.number = 4;
    uncertain_ack.state = JobState::Interrupted;
    uncertain_ack.result = Some(JobResult::InterruptedAcknowledged);
    s.jobs.insert(4, uncertain_ack);
    for (number, local) in [(5, first), (6, "2030-01-02T00:00:00")] {
        let mut member = job.clone();
        member.number = number;
        member.series = Some(recurrence::SeriesBinding {
            first_number: 5,
            ordinal: (number - 4) as u16,
            count: 2,
            cadence: Some(Cadence::Daily),
        });
        member.occurrence = Some(
            zone.resolve(local, Fold::Reject, 10, MissedPolicy::RunOnce)
                .unwrap(),
        );
        s.jobs.insert(number, member);
    }
    s.next_number = 7;
    s.resources.queues.insert(
        "WORK".into(),
        resources::Budget {
            declared_as_mb: 256,
        },
    );
    s.resources.subsystems.insert(
        "SBS".into(),
        resources::Budget {
            declared_as_mb: 256,
        },
    );
    s.resources.profiles.insert(
        "OWNER".into(),
        resources::ProfileBudget {
            uid: 7,
            object_id: "profile-id".into(),
            limit: resources::Budget {
                declared_as_mb: 512,
            },
            max_active_jobs: Some(2),
        },
    );
    s.validate().unwrap();
    s
}
fn bytes(s: &Snapshot) -> Vec<u8> {
    serde_json::to_vec(s).unwrap()
}

#[test]
fn legacy_read_and_explicit_cold_conversion_preserve_history_and_every_reference_family() {
    let old = legacy();
    let input = bytes(&old);
    let r = Registry::read(&input).unwrap();
    let s = r.snapshot();
    assert_eq!(s.version, 17);
    assert_eq!(s.next_number, 7);
    assert_eq!(s.jobs.len(), 6);
    assert_eq!(s.catalog_subsystems["QSYS/SBS"], "sid");
    assert_eq!(s.queues["QSYS/WORK"].subsystem, "QSYS/SBS");
    assert_eq!(
        r.queue(&reference("QSYS/WORK", "qid"))
            .unwrap()
            .subsystem_id,
        "sid"
    );
    assert_eq!(
        s.resources.queues["QSYS/WORK"],
        old.resources.queues["WORK"]
    );
    assert_eq!(
        s.resources.subsystems["QSYS/SBS"],
        old.resources.subsystems["SBS"]
    );
    assert_eq!(s.resources.profiles, old.resources.profiles);
    for (number, j) in &s.jobs {
        let before = &old.jobs[number];
        assert_eq!(j.queue, "QSYS/WORK");
        assert_eq!(j.binding.as_ref().unwrap().queue, "QSYS/WORK");
        assert_eq!(j.binding.as_ref().unwrap().subsystem, "QSYS/SBS");
        assert_eq!(
            j.policy
                .as_ref()
                .unwrap()
                .routing
                .as_ref()
                .unwrap()
                .subsystem,
            "QSYS/SBS"
        );
        // All non-namespace job history is exact, including captured commands,
        // process receipts, results, temporal membership and definition refs.
        let mut normalized = j.clone();
        normalized.queue = before.queue.clone();
        normalized.binding = before.binding.clone();
        normalized.policy = before.policy.clone();
        assert_eq!(&normalized, before);
        let p = j.policy.as_ref().unwrap();
        let b = before.policy.as_ref().unwrap();
        assert_eq!(p.jobd, b.jobd);
        assert_eq!(p.class, b.class);
        let mut routing = p.routing.clone().unwrap();
        routing.subsystem = "SBS".into();
        assert_eq!(Some(routing), b.routing);
        let mut normalized_policy = p.clone();
        normalized_policy.routing = b.routing.clone();
        assert_eq!(&normalized_policy, b);
    }
    let c = &s.cursors[&2];
    assert_eq!(c.template.admission.queue, "QSYS/WORK");
    assert_eq!(
        c.binding.as_ref().unwrap(),
        s.jobs[&2].binding.as_ref().unwrap()
    );
    assert_eq!(c.template.admission.policy, s.jobs[&2].policy);
    assert_eq!(c.next_local, old.cursors[&2].next_local);
    assert_eq!(c.template.zone, old.cursors[&2].template.zone);
    let converted = r.encode_cold().unwrap();
    assert_eq!(
        Registry::read(&converted).unwrap().encode_cold().unwrap(),
        converted
    );
    assert_eq!(bytes(&old), input); // no mutation, transition or live recovery
}

#[test]
fn qualified_register_query_roundtrip_keeps_same_names_in_distinct_libraries_and_pins() {
    let mut r = Registry::read(&bytes(&legacy())).unwrap();
    for (lib, max) in [("APPA", 2), ("APPB", 3)] {
        let s = reference(&format!("{lib}/SBS"), &format!("{lib}-sid"));
        let q = reference(&format!("{lib}/WORK"), &format!("{lib}-qid"));
        r.register_subsystem(&s, max).unwrap();
        r.register_queue(&q, &s, max).unwrap();
        assert_eq!(r.queue(&q).unwrap().subsystem, s.name.as_str());
        assert!(!r.snapshot().subsystems[s.name.as_str()].active);
        assert!(r.snapshot().queues[q.name.as_str()].held);
    }
    let before = r.encode_cold().unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("candidate.json");
    fs::write(&path, &before).unwrap();
    let reopened = Registry::read(&fs::read(path).unwrap()).unwrap();
    assert_eq!(reopened.snapshot().queues["APPA/WORK"].max_active, 2);
    assert_eq!(reopened.snapshot().queues["APPB/WORK"].max_active, 3);
    assert_eq!(reopened.snapshot().jobs, r.snapshot().jobs);
    for (queue, subsystem, max) in [
        (
            reference("APPB/WORK", "replacement"),
            reference("APPB/SBS", "APPB-sid"),
            2,
        ),
        (
            reference("APPC/WORK", "APPA-qid"),
            reference("APPA/SBS", "APPA-sid"),
            2,
        ),
        (
            reference("APPC/WORK", "new-id"),
            reference("APPA/SBS", "stale"),
            2,
        ),
        (
            reference("APPC/WORK", "new-id"),
            reference("APPA/SBS", "APPA-sid"),
            0,
        ),
    ] {
        assert!(r.register_queue(&queue, &subsystem, max).is_err());
        assert_eq!(r.encode_cold().unwrap(), before);
    }
    assert!(r.queue(&reference("APPA/WORK", "APPB-qid")).is_err());
    assert!(
        r.register_subsystem(&reference("APPC/SBS", "qid"), 2)
            .is_err()
    );
    assert_eq!(r.encode_cold().unwrap(), before);
}

#[test]
fn live_or_uncertain_snapshot_is_readable_but_never_converted_or_changed() {
    for state in [
        JobState::Starting,
        JobState::Running,
        JobState::RunningHeld,
        JobState::Ending,
        JobState::Interrupted,
    ] {
        let mut s = legacy();
        let job = s.jobs.get_mut(&1).unwrap();
        job.state = state;
        job.result = (state == JobState::Interrupted).then_some(JobResult::Interrupted);
        job.process = (state != JobState::Starting).then_some(ProcessIdentity {
            pid: 424243,
            boot_id: "fixture-only".into(),
            start_ticks: 56,
        });
        s.validate().unwrap();
        let input = bytes(&s);
        let mut r = Registry::read(&input).unwrap();
        let before = r.snapshot().clone();
        assert!(r.encode_cold().is_err());
        assert!(
            r.register_subsystem(&reference("APP/NEW", "new-id"), 1)
                .is_err()
        );
        assert_eq!(r.snapshot(), &before);
        assert_eq!(bytes(&s), input);
    }
}

#[test]
fn duplicates_unknown_fields_versions_invalid_names_and_mixed_namespaces_are_rejected() {
    let input = String::from_utf8(bytes(&legacy())).unwrap();
    for bad in [
        input.replacen("\"version\":16", "\"version\":16,\"version\":16", 1),
        input.replacen("\"SBS\":{", "\"SBS\":{},\"S\\u0042S\":{", 1),
    ] {
        assert!(
            Registry::read(bad.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("Duplicate")
        );
    }
    let bad = input.replacen("\"next_number\":7", "\"next_number\":7,\"unknown\":0", 1);
    assert!(Registry::read(bad.as_bytes()).is_err());
    for (old, new) in [
        ("\"jobs\":{\"1\":", "\"jobs\":{\"01\":"),
        ("\"cursors\":{\"2\":", "\"cursors\":{\"02\":"),
    ] {
        let bad = input.replacen(old, new, 1);
        assert_ne!(bad, input);
        assert!(
            Registry::read(bad.as_bytes())
                .unwrap_err()
                .to_string()
                .contains("numeric registry key")
        );
    }
    for version in [0, 1, 15, 18, u32::MAX] {
        let mut s = legacy();
        s.version = version;
        assert!(Registry::read(&bytes(&s)).is_err());
    }
    for spec in [
        "WORK",
        "*LIBL/WORK",
        "QTEMP/WORK",
        "APP/../WORK",
        "APP/",
        "/WORK",
        "APP/WORK/OTHER",
    ] {
        assert!(Reference::new(spec, "qid").is_err());
    }
    for id in ["", "bad id", "bad\n"] {
        assert!(Reference::new("APP/WORK", id).is_err());
    }
    let converted = Registry::read(&bytes(&legacy()))
        .unwrap()
        .encode_cold()
        .unwrap();
    for (old, new) in [("QSYS/WORK", "WORK"), ("QSYS/SBS", "SBS")] {
        let bad = String::from_utf8(converted.clone())
            .unwrap()
            .replace(old, new);
        assert!(Registry::read(bad.as_bytes()).is_err());
    }
    assert!(Registry::read(&vec![b' '; MAX_STATE_BYTES as usize + 1]).is_err());
    let mut trailing = converted;
    trailing.extend_from_slice(b" {}");
    assert!(Registry::read(&trailing).is_err());
}

#[test]
fn installed_scheduler_rejects_qualified_document_before_recovery_or_sidecar_creation() {
    use std::os::unix::fs::DirBuilderExt;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("fixture-store");
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let data = Registry::read(&bytes(&legacy()))
        .unwrap()
        .encode_cold()
        .unwrap();
    let path = dir.join("state.json");
    use std::io::Write;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap()
        .write_all(&data)
        .unwrap();
    let e = Scheduler::open(&dir).err().unwrap();
    assert!(e.to_string().contains("offline component"), "{e}");
    assert_eq!(fs::read(path).unwrap(), data);
    assert!(!dir.join("sessions.json").exists());
}
