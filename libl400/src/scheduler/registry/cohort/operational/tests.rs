//! Pure existing JSON documents and receipts only. No stores, backend open,
//! write callbacks, Session creation, process access, recovery or host effects.
use super::*;
use serde_json::Value;
fn input() -> Input {
    let raw: Input = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/job-registry-catalog-cohort.json"
    ))
    .unwrap();
    let out = Candidate::convert(raw).unwrap();
    let mut input = Input {
        directory: out.directory,
        scheduler: out.scheduler,
        sessions: out.sessions,
        pools: out.pools,
        catalog: out.catalog,
    };
    let mut s: Snapshot = serde_json::from_str(&input.scheduler).unwrap();
    s.queues.get_mut("QSYS/WORK").unwrap().held = false;
    s.subsystems.get_mut("QSYS/SBS").unwrap().active = true;
    input.scheduler = serde_json::to_string(&s).unwrap();
    validate(&input).unwrap();
    input
}
fn image(input: &Input) -> Vec<u8> {
    serde_json::to_vec(input).unwrap()
}
fn state(input: &Input) -> Snapshot {
    serde_json::from_str(&input.scheduler).unwrap()
}
fn id() -> SessionId {
    "a".repeat(32).try_into().unwrap()
}
fn process() -> ProcessIdentity {
    ProcessIdentity {
        pid: 424200,
        boot_id: "synthetic-cohort".into(),
        start_ticks: 42,
    }
}
fn claim_one(input: &Input) -> (Input, u64) {
    let s = state(input);
    let old = &s.jobs[&2];
    let admission = crate::scheduler::calendar::Admission {
        name: "OWN".into(),
        queue: old.queue.clone(),
        command: "OWN SYNTHETIC COMMAND".into(),
        context: old.context.clone(),
        priority: 1,
        policy: old.policy.clone(),
        host_execution_seconds: old.host_execution_seconds,
    };
    let change = decisions::submit(&s, admission, None).unwrap();
    let number = *change.result();
    let input = transition(input, &change).unwrap();
    let change = decisions::claim(&state(&input), 0).unwrap().unwrap();
    assert_eq!(change.result().number, number);
    (transition(&input, &change).unwrap(), number)
}
fn attached(input: &Input) -> (Input, u64) {
    let (input, n) = claim_one(input);
    let context = state(&input).jobs[&n].context.clone();
    let (input, member) = prepare_worker(&input, n, id(), &context, Some(true)).unwrap();
    assert_eq!(member.job_number, n);
    (input, n)
}
#[test]
fn coherent_claim_pool_session_start_finish_and_settlement_reuse_real_reducers() {
    let original = input();
    let bytes = image(&original);
    let (old_revision, old_members) = {
        let c = checked(&original).unwrap();
        (c.pools.revision(), c.pools.memberships().clone())
    };
    let (mut next, n) = attached(&original);
    assert_eq!(image(&original), bytes);
    assert_eq!(next.catalog, original.catalog);
    assert_eq!(checked(&next).unwrap().pools.revision(), old_revision + 1);
    let receipts = serde_json::from_str::<Value>(&next.sessions).unwrap();
    assert_eq!(receipts["bindings"].as_array().unwrap().len(), 2);
    assert_eq!(
        receipts["bindings"][0]["session"],
        "0123456789abcdef0123456789abcdef"
    );
    next = transition(
        &next,
        &decisions::started(&state(&next), n, process()).unwrap(),
    )
    .unwrap();
    next = transition(&next, &decisions::held(&state(&next), n, true).unwrap()).unwrap();
    next = transition(&next, &decisions::held(&state(&next), n, false).unwrap()).unwrap();
    next = transition(
        &next,
        &decisions::finished(&state(&next), n, JobResult::Exit(0)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        checked(&next).unwrap().pools.memberships().len(),
        old_members.len() + 1
    );
    let session_bytes = next.sessions.clone();
    next = settle(&next, n, Some(&process()), &JobResult::Exit(0)).unwrap();
    let checked = checked(&next).unwrap();
    assert_eq!(checked.pools.revision(), old_revision + 2);
    assert_eq!(checked.pools.memberships(), &old_members);
    assert_eq!(next.sessions, session_bytes);
    assert_eq!(next.catalog, original.catalog);
    assert!(Candidate::convert(next.clone()).is_ok()); // completed owned data, no opening/recovery
}
#[test]
fn logical_preimage_and_cross_store_references_reject_stale_or_orphan_proposals_atomically() {
    let input = input();
    let s = state(&input);
    let before = image(&input);
    let old = decisions::hold(&s, 2, false).unwrap();
    let changed = transition(&input, &decisions::hold(&s, 2, false).unwrap()).unwrap();
    let after = image(&changed);
    assert!(transition(&changed, &old).is_err());
    assert_eq!(image(&changed), after);
    assert_eq!(image(&input), before);
    let remove = decisions::prepare_change(&s, |s| {
        s.jobs.remove(&3);
        Ok(())
    })
    .unwrap();
    assert!(transition(&input, &remove).is_err());
    assert_eq!(image(&input), before);
    let bad_policy = decisions::prepare_change(&s, |s| {
        s.jobs
            .get_mut(&3)
            .unwrap()
            .policy
            .as_mut()
            .unwrap()
            .cpu_seconds += 1;
        Ok(())
    })
    .unwrap();
    assert!(transition(&input, &bad_policy).is_err());
    assert_eq!(image(&input), before);
}
#[test]
fn session_database_flag_is_immutable_and_legacy_unknown_remains_unknown() {
    let (mut input, n) = claim_one(&input());
    let mut v: Value = serde_json::from_str(&input.sessions).unwrap();
    v["version"] = 1.into();
    for b in v["bindings"].as_array_mut().unwrap() {
        b.as_object_mut().unwrap().remove("database_context");
    }
    input.sessions = v.to_string();
    validate(&input).unwrap();
    let ctx = state(&input).jobs[&n].context.clone();
    let bound = bind_session(&input, n, id(), &ctx, Some(false)).unwrap();
    let v: Value = serde_json::from_str(&bound.sessions).unwrap();
    assert_eq!(v["version"], 2);
    assert!(
        !v["bindings"][0]
            .as_object()
            .unwrap()
            .contains_key("database_context")
            || v["bindings"][0]["database_context"].is_null()
    );
    assert_eq!(v["bindings"][1]["database_context"], false);
    assert_eq!(
        image(&bind_session(&bound, n, id(), &ctx, Some(false)).unwrap()),
        image(&bound)
    );
    let before = image(&bound);
    assert!(bind_session(&bound, n, id(), &ctx, None).is_err());
    assert!(
        bind_session(
            &bound,
            n,
            "b".repeat(32).try_into().unwrap(),
            &ctx,
            Some(false)
        )
        .is_err()
    );
    assert_eq!(image(&bound), before);
}
#[test]
fn session_context_duplicate_id_and_directory_changes_never_rebind_or_get_repaired() {
    let (input, n) = claim_one(&input());
    let mut ctx = state(&input).jobs[&n].context.clone();
    let before = image(&input);
    assert!(
        bind_session(
            &input,
            n,
            "0123456789abcdef0123456789abcdef"
                .to_string()
                .try_into()
                .unwrap(),
            &ctx,
            Some(true)
        )
        .is_err()
    );
    ctx.uid += 1;
    assert!(bind_session(&input, n, id(), &ctx, Some(true)).is_err());
    assert_eq!(image(&input), before);
    for which in ["device", "domain", "route"] {
        let mut bad = input.clone();
        if which == "device" {
            bad.directory.device += 1;
        } else if which == "domain" {
            bad.directory.domain = "/other/synthetic/scheduler".into();
        } else {
            let mut p: Value = serde_json::from_str(&bad.pools).unwrap();
            p["routes"][0]["binding"]["queue_id"] = "stale-id".into();
            bad.pools = p.to_string();
        }
        let bytes = image(&bad);
        assert!(validate(&bad).is_err());
        assert_eq!(image(&bad), bytes);
    }
}
#[test]
fn uncertain_proposal_preserves_all_associations_and_cannot_reattach_settle_or_replay() {
    let (input, n) = attached(&input());
    let s = state(&input);
    let change = decisions::prepare_change(&s, |s| {
        let j = s.jobs.get_mut(&n).unwrap();
        j.state = crate::scheduler::JobState::Interrupted;
        j.result = Some(JobResult::Interrupted);
        Ok(())
    })
    .unwrap();
    let input = transition(&input, &change).unwrap();
    let before = image(&input);
    let ctx = state(&input).jobs[&n].context.clone();
    assert_eq!(
        decisions::claim(&state(&input), 0).err().unwrap().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(attach_claim(&input, n).is_err());
    assert!(
        settle(
            &input,
            n,
            None,
            &JobResult::LaunchError("not evidence".into())
        )
        .is_err()
    );
    assert!(decisions::finished(&state(&input), n, JobResult::Exit(0)).is_err());
    assert_eq!(
        image(&bind_session(&input, n, id(), &ctx, Some(true)).unwrap()),
        before
    );
    assert!(
        bind_session(
            &input,
            n,
            "c".repeat(32).try_into().unwrap(),
            &ctx,
            Some(true)
        )
        .is_err()
    );
    assert_eq!(image(&input), before);
}
#[test]
fn settlement_matches_exact_receipt_and_no_process_failure_is_not_a_retry() {
    let (mut input, n) = attached(&input());
    let result = JobResult::LaunchError("own finite fixture failure".into());
    input = transition(
        &input,
        &decisions::finished(&state(&input), n, result.clone()).unwrap(),
    )
    .unwrap();
    let before = image(&input);
    assert!(settle(&input, n, Some(&process()), &result).is_err());
    assert!(settle(&input, n, None, &JobResult::Exit(0)).is_err());
    assert_eq!(image(&input), before);
    let checked = checked(&input).unwrap();
    let (pool, ()) = pools::coordination::prepare_change(&checked.pools, |s| {
        pools::coordination::release_launch_failure(s, n, &checked.state.jobs[&n])
    })
    .unwrap();
    let out = settle(&input, n, None, &result).unwrap();
    assert_eq!(
        pools::persistent::encode(&pool).unwrap(),
        out.pools.as_bytes()
    );
    assert_eq!(out.sessions, input.sessions);
    let before = image(&out);
    assert!(settle(&out, n, None, &result).is_err());
    assert_eq!(image(&out), before);
    assert_eq!(state(&out).jobs[&n].result, Some(result));
}
#[test]
fn ambiguous_or_incomplete_documents_are_rejected_without_implicit_conversion_or_catalog_refresh() {
    let input = input();
    for part in ["catalog", "legacy", "duplicate", "pool-duplicate"] {
        let mut bad = input.clone();
        match part {
            "catalog" => bad.catalog = None,
            "legacy" => {
                bad.scheduler = serde_json::from_str::<Input>(include_str!(
                    "../../../../../tests/fixtures/job-registry-catalog-cohort.json"
                ))
                .unwrap()
                .scheduler;
            }
            "duplicate" => bad.sessions = bad.sessions.replacen("{", "{\"version\":2,", 1),
            _ => {
                let mut p: Value = serde_json::from_str(&bad.pools).unwrap();
                let value = p["members"][0].clone();
                p["members"].as_array_mut().unwrap().push(value);
                bad.pools = p.to_string();
            }
        }
        let before = image(&bad);
        assert!(validate(&bad).is_err());
        assert_eq!(image(&bad), before);
    }
}

#[test]
fn combined_preparation_has_no_partial_output_on_second_association_or_revision_failure() {
    let (input, n) = claim_one(&input());
    let ctx = state(&input).jobs[&n].context.clone();
    let before = image(&input);
    assert!(
        prepare_worker(
            &input,
            n,
            "0123456789abcdef0123456789abcdef"
                .to_string()
                .try_into()
                .unwrap(),
            &ctx,
            Some(true)
        )
        .is_err()
    );
    assert_eq!(image(&input), before);
    let mut wrong = ctx.clone();
    wrong.uid += 1;
    assert!(prepare_worker(&input, n, id(), &wrong, Some(true)).is_err());
    assert_eq!(image(&input), before);
    let (separate, member) = attach_claim(&input, n).unwrap();
    let separate = bind_session(&separate, n, id(), &ctx, Some(true)).unwrap();
    let (joint, combined) = prepare_worker(&input, n, id(), &ctx, Some(true)).unwrap();
    assert_eq!(member, combined);
    assert_eq!(image(&separate), image(&joint));
    let mut exhausted = input.clone();
    let mut pools: Value = serde_json::from_str(&exhausted.pools).unwrap();
    pools["revision"] = json_number_max();
    exhausted.pools = pools.to_string();
    validate(&exhausted).unwrap();
    let before = image(&exhausted);
    assert!(prepare_worker(&exhausted, n, id(), &ctx, Some(true)).is_err());
    assert_eq!(image(&exhausted), before);
}
fn json_number_max() -> Value {
    serde_json::to_value(u64::MAX).unwrap()
}
