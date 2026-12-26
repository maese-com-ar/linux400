use super::*;
use serde_json::{Value, json};
fn input() -> Input {
    let state = super::super::tests::legacy();
    let job = &state.jobs[&3];
    let policy =
        crate::cgroup::pools::PoolPolicy::try_from(&crate::cgroup::CgroupParams::default())
            .unwrap();
    Input {
        catalog: None,
        directory: Directory { domain: "/synthetic/scheduler".into(), device: 17, inode: 29 },
        scheduler: serde_json::to_string(&state).unwrap(),
        sessions: json!({"version":2,"device":17,"inode":29,"bindings":[{
            "number":3,"session":"0123456789abcdef0123456789abcdef", "queue":"WORK",
            "context":job.context,"database_context":true,
        }]}).to_string(),
        pools: json!({"version":1,"revision":3,"domain":"/synthetic/scheduler", "pools":[
            {"identity":{"name":"SYSTEM","generation":1},"parent":null,"policy":policy},
            {"identity":{"name":"BATCH","generation":2},"parent":{"name":"SYSTEM","generation":1},"policy":policy},
        ],"routes":[{"binding":job.binding,"pool":{"name":"BATCH","generation":2}}],
        "members":[{"job_number":3,"context":job.context,"binding":job.binding,"pool":{"name":"BATCH","generation":2}}]}).to_string(),
    }
}
fn changed(mut source: Input, document: &str, change: impl FnOnce(&mut Value)) -> Input {
    let text = match document {
        "sessions" => &mut source.sessions,
        "pools" => &mut source.pools,
        _ => &mut source.scheduler,
    };
    let mut value: Value = serde_json::from_str(text).unwrap();
    change(&mut value);
    *text = value.to_string();
    source
}
#[test]
fn all_three_real_codecs_convert_a_complete_cohort_without_losing_bindings() {
    let before = input();
    let bytes = serde_json::to_vec(&before).unwrap();
    let out = Candidate::convert(before.clone()).unwrap();
    let registry = Registry::read(out.scheduler.as_bytes()).unwrap();
    assert_eq!(registry.snapshot().jobs.len(), 6);
    let queue = Reference::new("QSYS/WORK", "qid").unwrap();
    let view = crate::service::JobQueueView::from_registry(&registry, &queue).unwrap();
    let table = view.table().unwrap();
    let response = crate::service::Response {
        tables: vec![table],
        version: crate::service::PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: "cold candidate".into(),
        session: None,
    };
    assert_eq!(
        crate::service::JobQueueView::decode(&response, "QSYS/WORK").unwrap(),
        view
    );
    let budget = crate::service::JobQueueBudgetView::from_registry(&registry, &queue).unwrap();
    assert_eq!(budget.declared_as_mb, Some(256));

    assert_eq!(
        registry.snapshot().jobs[&3].process.as_ref().unwrap().pid,
        424242
    );
    assert_eq!(registry.snapshot().jobs[&3].command, "CALL PGM(APP/OLD)");
    let sessions: sessions::Record = serde_json::from_str(&out.sessions).unwrap();
    sessions.validate(registry.snapshot()).unwrap();
    assert_eq!(sessions.bindings[0].queue, "QSYS/WORK");
    assert_eq!(sessions.bindings[0].database_context, Some(true));
    assert_eq!(
        sessions.bindings[0].session.as_str(),
        "0123456789abcdef0123456789abcdef"
    );
    let pools = pools::persistent::decode(out.pools.as_bytes()).unwrap();
    assert_eq!(pools.memberships()[&3].binding.queue, "QSYS/WORK");
    assert_eq!(pools.memberships()[&3].binding.queue_id, "qid");
    assert_eq!(pools.routes()["QSYS/WORK"].pool.generation, 2);
    assert_eq!(pools.revision(), 3);
    let old: Value = serde_json::from_str(&before.pools).unwrap();
    let new: Value = serde_json::from_str(&out.pools).unwrap();
    let by_name = |v: &Value| {
        v["pools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["identity"]["name"].as_str().unwrap().to_string(),
                    p.clone(),
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    assert_eq!(by_name(&old), by_name(&new));
    assert_eq!(
        out.input_sha256.scheduler,
        crate::spool::digest(before.scheduler.as_bytes())
    );
    assert_eq!(
        out.output_sha256.sessions,
        crate::spool::digest(out.sessions.as_bytes())
    );
    assert_eq!(serde_json::to_vec(&before).unwrap(), bytes);
    if let Some(path) = std::env::var_os("L400_REGISTRY_EVIDENCE_DIR") {
        // Own synthetic fixture only. No scheduler or catalog is opened.
        std::fs::write(
            std::path::Path::new(&path).join("cohort-input.json"),
            &bytes,
        )
        .unwrap();
    }
}
#[test]
fn qualified_cohort_is_idempotent_and_homonyms_keep_exact_ids() {
    let first = Candidate::convert(input()).unwrap();
    let mut registry = Registry::read(first.scheduler.as_bytes()).unwrap();
    for lib in ["APPA", "APPB"] {
        registry
            .register_subsystem(
                &Reference::new(&format!("{lib}/SBS"), &format!("s-{lib}")).unwrap(),
                2,
            )
            .unwrap();
        registry
            .register_queue(
                &Reference::new(&format!("{lib}/WORK"), &format!("q-{lib}")).unwrap(),
                &Reference::new(&format!("{lib}/SBS"), &format!("s-{lib}")).unwrap(),
                2,
            )
            .unwrap();
    }
    let mut state: Value = serde_json::from_slice(&registry.encode_cold().unwrap()).unwrap();
    let mut sessions: Value = serde_json::from_str(&first.sessions).unwrap();
    let mut pools: Value = serde_json::from_str(&first.pools).unwrap();
    for (number, lib, session) in [
        (7, "APPA", "11111111111111111111111111111111"),
        (8, "APPB", "22222222222222222222222222222222"),
    ] {
        let mut job = state["jobs"]["3"].clone();
        job["number"] = number.into();
        job["queue"] = format!("{lib}/WORK").into();
        job["binding"] = state["catalog_queues"][format!("{lib}/WORK")].clone();
        job["policy"]["routing"]["subsystem"] = format!("{lib}/SBS").into();
        job["policy"]["routing"]["subsystem_id"] = format!("s-{lib}").into();
        let mut sb = sessions["bindings"][0].clone();
        sb["number"] = number.into();
        sb["queue"] = job["queue"].clone();
        sb["session"] = session.into();
        sessions["bindings"].as_array_mut().unwrap().push(sb);
        let mut route = pools["routes"][0].clone();
        route["binding"] = job["binding"].clone();
        pools["routes"].as_array_mut().unwrap().push(route);
        state["jobs"][number.to_string()] = job;
    }
    state["next_number"] = 9.into();
    let input = Input {
        catalog: None,
        directory: first.directory,
        scheduler: state.to_string(),
        sessions: sessions.to_string(),
        pools: pools.to_string(),
    };
    let out = Candidate::convert(input).unwrap();
    let again = Candidate::convert(Input {
        catalog: None,
        directory: out.directory.clone(),
        scheduler: out.scheduler.clone(),
        sessions: out.sessions.clone(),
        pools: out.pools.clone(),
    })
    .unwrap();
    assert_eq!(again.scheduler, out.scheduler);
    assert_eq!(again.sessions, out.sessions);
    assert_eq!(again.pools, out.pools);
    let r = Registry::read(out.scheduler.as_bytes()).unwrap();
    assert_eq!(
        r.snapshot().jobs[&7].binding.as_ref().unwrap().queue_id,
        "q-APPA"
    );
    assert_eq!(
        r.snapshot().jobs[&8].binding.as_ref().unwrap().queue_id,
        "q-APPB"
    );
}
#[test]
fn mismatch_in_any_sidecar_rejects_the_entire_candidate() {
    for (document, field) in [
        ("sessions", 0),
        ("sessions", 1),
        ("sessions", 2),
        ("sessions", 3),
        ("pools", 0),
        ("pools", 1),
        ("pools", 2),
        ("pools", 3),
        ("pools", 4),
    ] {
        let bad = changed(input(), document, |v| match (document, field) {
            ("sessions", 0) => v["bindings"][0]["queue"] = "QSYS/WORK".into(),
            ("sessions", 1) => v["bindings"][0]["context"]["uid"] = 99.into(),
            ("sessions", 2) => v["device"] = 99.into(),
            ("sessions", 3) => {
                let b = v["bindings"][0].clone();
                v["bindings"].as_array_mut().unwrap().push(b);
            }
            ("pools", 0) => v["domain"] = "/different/scheduler".into(),
            ("pools", 1) => v["routes"][0]["binding"]["queue_id"] = "replacement".into(),
            ("pools", 2) => v["members"][0]["context"]["uid"] = 99.into(),
            ("pools", 3) => v["members"][0]["job_number"] = 999.into(),
            _ => v["pools"][1]["identity"]["generation"] = 99.into(),
        });
        assert!(Candidate::convert(bad).is_err(), "{document}:{field}");
    }
}
#[test]
fn duplicate_unknown_oversize_and_missing_documents_never_produce_outputs() {
    for field in ["sessions", "pools"] {
        let mut bad = input();
        let text = if field == "sessions" {
            &mut bad.sessions
        } else {
            &mut bad.pools
        };
        *text = text.replacen("{", "{\"version\":1,", 1);
        assert!(Candidate::convert(bad).is_err());
        assert!(
            Candidate::convert(changed(input(), field, |v| v["unknown"] = true.into())).is_err()
        );
    }
    let mut bad = input();
    bad.sessions = " ".repeat(MAX_STATE_BYTES as usize + 1);
    assert!(Candidate::convert(bad).is_err());
    let mut bad = input();
    bad.pools.clear();
    assert!(Candidate::convert(bad).is_err());
    let mut bad = input();
    bad.scheduler = bad.scheduler.replace("\"3\":", "\"03\":");
    assert!(Candidate::convert(bad).is_err());
}
#[test]
fn active_and_unacknowledged_attempts_stay_blocked_without_state_changes() {
    for mode in ["Starting", "Interrupted"] {
        let bad = changed(input(), "scheduler", |v| {
            v["jobs"]["4"]["state"] = mode.into();
            v["jobs"]["4"]["result"] = Value::Null;
        });
        assert!(Candidate::convert(bad).is_err());
    }
    let old = input();
    let legacy = changed(old, "sessions", |v| {
        v["version"] = 1.into();
        v["bindings"][0]
            .as_object_mut()
            .unwrap()
            .remove("database_context");
    });
    let out = Candidate::convert(legacy).unwrap();
    let v: Value = serde_json::from_str(&out.sessions).unwrap();
    assert_eq!(v["version"], 1);
    assert!(v["bindings"][0].get("database_context").is_none());
}
