//! Own data-only fixtures; no catalog publication, runtime, history or recovery.
use super::*;
use serde_json::{Value, json};
pub(crate) fn input() -> Input {
    serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/job-registry-catalog-cohort.json"
    ))
    .unwrap()
}
fn definitions(i: &Input) -> Vec<Definition> {
    serde_json::from_str(i.catalog.as_deref().unwrap()).unwrap()
}
fn set(i: &mut Input, d: &[Definition]) {
    i.catalog = Some(serde_json::to_string(d).unwrap());
}
// JOBD/rule refs occur in snapshot policies only in this fixture. Update those
// pins for negative semantic tests, rather than merely causing a hash failure.
fn edit(i: &mut Input, kind: Kind, transform: impl FnOnce(&mut Value)) {
    let mut d = definitions(i);
    let item = d.iter_mut().find(|d| d.kind == kind).unwrap();
    let old = item.reference.digest.clone();
    let mut payload: Value = serde_json::from_str(&item.payload).unwrap();
    transform(&mut payload);
    item.payload = payload.to_string();
    item.reference.digest = crate::spool::digest(item.payload.as_bytes());
    i.scheduler = i.scheduler.replace(&old, &item.reference.digest);
    set(i, &d);
}
#[test]
fn exact_payloads_and_pins_survive_canonical_cohort_and_feed_actual_registry_view() {
    let source = input();
    let before = definitions(&source);
    let out = Candidate::convert(source.clone()).unwrap();
    assert_eq!(out.candidate_version, 2);
    assert_eq!(
        out.input_sha256.catalog,
        source
            .catalog
            .as_deref()
            .map(|s| crate::spool::digest(s.as_bytes()))
    );
    let after: Vec<Definition> = serde_json::from_str(out.catalog.as_deref().unwrap()).unwrap();
    for d in before {
        assert!(after.contains(&d));
    }
    assert!(
        after
            .windows(2)
            .all(|pair| pair[0].reference.spec < pair[1].reference.spec)
    );
    let state = Registry::read(out.scheduler.as_bytes()).unwrap();
    let q = Reference::new("QSYS/WORK", "qid").unwrap();
    assert_eq!(
        crate::service::JobQueueView::from_registry(&state, &q)
            .unwrap()
            .max_active,
        2
    );
    assert_eq!(
        state.snapshot().jobs[&3]
            .policy
            .as_ref()
            .unwrap()
            .class
            .spec,
        "APP/RTGCLS"
    );
    let again = Candidate::convert(Input {
        directory: out.directory,
        scheduler: out.scheduler.clone(),
        sessions: out.sessions,
        pools: out.pools,
        catalog: out.catalog.clone(),
    })
    .unwrap();
    assert_eq!(again.catalog, out.catalog);
    assert_eq!(again.scheduler, out.scheduler);
}
#[test]
fn missing_replaced_ambiguous_and_wrongly_typed_definitions_are_rejected() {
    for kind in [
        "missing",
        "pin",
        "duplicate",
        "id-alias",
        "type",
        "digest",
        "payload-duplicate",
        "oversize",
        "ancestor",
    ] {
        let mut i = input();
        let mut d = definitions(&i);
        match kind {
            "missing" => {
                d.remove(0);
            }
            "pin" => {
                d[0].reference.id = "replacement-id".into();
            }
            "duplicate" => {
                d.push(d[0].clone());
            }
            "id-alias" => {
                d[2].reference.id = d[3].reference.id.clone();
            }
            "type" => {
                d[0].kind = Kind::Class;
            }
            "digest" => {
                d[0].payload.push(' ');
            }
            "payload-duplicate" => {
                d[0].payload = d[0].payload.replacen('{', "{\"version\":4,", 1);
                let old = d[0].reference.digest.clone();
                d[0].reference.digest = crate::spool::digest(d[0].payload.as_bytes());
                i.scheduler = i.scheduler.replace(&old, &d[0].reference.digest);
            }
            "oversize" => {
                d[0].payload = " ".repeat(32769);
                d[0].reference.digest = crate::spool::digest(d[0].payload.as_bytes());
            }
            _ => {
                let payload =
                    json!({"version":2,"cpu_seconds":1,"memory_mb":64,"elapsed_seconds":1,
                    "previous":{"spec":"APP/ABSENT","id":"absent","digest":"a".repeat(64)}})
                    .to_string();
                d.push(Definition {
                    kind: Kind::Class,
                    reference: crate::scheduler::DefinitionRef {
                        spec: "APP/CHILD".into(),
                        id: "child".into(),
                        digest: crate::spool::digest(payload.as_bytes()),
                    },
                    payload,
                });
            }
        }
        set(&mut i, &d);
        assert!(Candidate::convert(i).is_err(), "{kind}");
    }
}
#[test]
fn a_base_class_policy_and_an_admitted_queue_override_keep_the_original_jobd_default() {
    let mut i = input();
    let d = definitions(&i);
    let class = d.iter().find(|d| d.reference.spec == "APP/BOUND").unwrap();
    let mut state: Value = serde_json::from_str(&i.scheduler).unwrap();
    state["queues"]["OVERRIDE"] = state["queues"]["WORK"].clone();
    let mut binding = state["catalog_queues"]["WORK"].clone();
    binding["queue"] = "OVERRIDE".into();
    binding["queue_id"] = "override-id".into();
    state["catalog_queues"]["OVERRIDE"] = binding.clone();
    let job = &mut state["jobs"]["1"];
    job["queue"] = "OVERRIDE".into();
    job["binding"] = binding;
    let policy = &mut job["policy"];
    policy.as_object_mut().unwrap().remove("routing");
    policy["class"] = serde_json::to_value(&class.reference).unwrap();
    policy["memory_mb"] = 64.into();
    i.scheduler = state.to_string();
    let out = Candidate::convert(i).unwrap();
    let registry = Registry::read(out.scheduler.as_bytes()).unwrap();
    assert_eq!(registry.snapshot().jobs[&1].queue, "QSYS/OVERRIDE");
    assert!(
        registry.snapshot().jobs[&1]
            .policy
            .as_ref()
            .unwrap()
            .routing
            .is_none()
    );
    assert_eq!(
        definitions(&Input {
            directory: out.directory,
            scheduler: out.scheduler,
            sessions: out.sessions,
            pools: out.pools,
            catalog: out.catalog
        })
        .iter()
        .find(|d| d.kind == Kind::Jobd)
        .unwrap()
        .payload,
        d.iter().find(|d| d.kind == Kind::Jobd).unwrap().payload
    );
}
#[test]
fn decoded_definition_semantics_and_every_job_and_cursor_are_checked_without_new_selection() {
    let mut cases = vec![];
    for field in ["queue_id", "queue", "aging_step"] {
        let mut i = input();
        edit(&mut i, Kind::Jobd, |v| {
            v[field] = match field {
                "queue_id" => "other-queue-id".into(),
                "queue" => "MISSING".into(),
                _ => 3.into(),
            }
        });
        cases.push(i);
    }
    for field in ["subsystem_id", "comparison", "limits"] {
        let mut i = input();
        edit(&mut i, Kind::Routing, |v| match field {
            "subsystem_id" => v[field] = "replacement-sbs".into(),
            "comparison" => v[field] = "DIFFERENT".into(),
            _ => v["limits"]["memory_mb"] = 256.into(),
        });
        cases.push(i);
    }
    for cursor in [false, true] {
        let mut i = input();
        let mut state: Value = serde_json::from_str(&i.scheduler).unwrap();
        let policy = if cursor {
            &mut state["cursors"]["2"]["template"]["admission"]["policy"]
        } else {
            &mut state["jobs"]["3"]["policy"]
        };
        policy["memory_mb"] = 256.into();
        i.scheduler = state.to_string();
        cases.push(i);
    }
    for (n, i) in cases.into_iter().enumerate() {
        assert!(Candidate::convert(i).is_err(), "semantic case {n}");
    }
}
#[test]
fn qualified_homonyms_and_exact_revision_ancestors_are_retained_without_rewriting_payloads() {
    let mut i = input();
    let mut d = definitions(&i);
    let mut ancestor = d.iter().find(|d| d.kind == Kind::Class).unwrap().clone();
    ancestor.reference.spec = "APPB/BOUND".into();
    ancestor.reference.id = "old-class".into();
    let mut payload: Value = serde_json::from_str(&ancestor.payload).unwrap();
    payload["previous"] = serde_json::to_value(&ancestor.reference).unwrap();
    let bytes = payload.to_string();
    let child = Definition {
        kind: Kind::Class,
        reference: crate::scheduler::DefinitionRef {
            spec: "APP/CHILD".into(),
            id: "child-class".into(),
            digest: crate::spool::digest(bytes.as_bytes()),
        },
        payload: bytes,
    };
    d.extend([ancestor.clone(), child.clone()]);
    set(&mut i, &d);
    let out = Candidate::convert(i).unwrap();
    let result: Vec<Definition> = serde_json::from_str(out.catalog.as_deref().unwrap()).unwrap();
    assert!(result.contains(&ancestor) && result.contains(&child));
}
#[test]
fn original_three_document_scope_stays_distinct_from_explicit_empty_catalog() {
    let mut i = input();
    i.catalog = None;
    let old = Candidate::convert(i.clone()).unwrap();
    assert_eq!(old.candidate_version, 1);
    assert!(old.catalog.is_none());
    let encoded = serde_json::to_value(&old).unwrap();
    assert!(encoded.get("catalog").is_none());
    assert!(encoded["input_sha256"].get("catalog").is_none());
    assert!(encoded["output_sha256"].get("catalog").is_none());
    i.catalog = Some("[]".into());
    assert!(Candidate::convert(i).is_err()); // Captured policies require definitions.
    // Empty closure itself is valid for a snapshot with no captured policies.
    assert_eq!(
        canonical("[]", Registry::default().snapshot()).unwrap(),
        "[]"
    );
}
