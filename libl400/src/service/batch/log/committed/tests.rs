//! Finite byte vectors only. No filesystem reader/writer, installed runtime,
//! orphan-page verification, crash/signals, recovery, dispatch or replay.
use super::*;
use serde_json::{Value, json};
fn session() -> crate::scheduler::SessionId {
    "0123456789abcdef0123456789abcdef"
        .to_string()
        .try_into()
        .unwrap()
}
fn event(sequence: u64) -> Value {
    let intent = sequence % 2 == 1;
    json!({"sequence":sequence,"request":if intent {sequence} else {sequence-1},
        "command":"CALL","depth":0,"code":if intent {None} else {Some("CPF0000")},
        "reference":if intent {None} else {Some(12)}})
}
fn legacy() -> Vec<u8> {
    serde_json::to_vec(&json!({"version":1,"number":3,"session":session(),
        "events":[event(1),event(2)]}))
    .unwrap()
}
fn paged() -> (Vec<u8>, Vec<u8>) {
    let page = serde_json::to_vec(&json!({"version":1,"job":3,"session":session(),
        "number":0,"events":(1..=MAX_EVENTS as u64).map(event).collect::<Vec<_>>()}))
    .unwrap();
    let header = serde_json::to_vec(&json!({"version":2,"number":3,"session":session(),
        "pages":[{"sha256":pages::digest(&page)}],"events":[event(1025),event(1026)]}))
    .unwrap();
    (header, page)
}
fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
#[test]
fn shared_committed_codec_validates_legacy_pages_and_pending_requests_without_effects() {
    let raw = legacy();
    let summary = inspect(3, &session(), &raw, &[]).unwrap();
    assert_eq!(
        (
            summary.events,
            summary.pending_requests,
            summary.archived_pages
        ),
        (2, 0, 0)
    );
    assert_eq!(summary.header_sha256, pages::digest(&raw));
    let (header, page) = paged();
    let summary = inspect(3, &session(), &header, &[&page]).unwrap();
    assert_eq!(
        (
            summary.events,
            summary.pending_requests,
            summary.archived_pages
        ),
        (1026, 0, 1)
    );
    assert_eq!(summary.page_sha256, [pages::digest(&page)]);
    let mut pending: Value = serde_json::from_slice(&header).unwrap();
    pending["events"].as_array_mut().unwrap().pop();
    let report = inspect(3, &session(), &bytes(&pending), &[&page]).unwrap();
    assert_eq!((report.events, report.pending_requests), (1025, 1));
    // The committed prefix is data. No pending request is completed/replayed.
    assert_eq!(inspect(3, &session(), &header, &[&page]).unwrap(), summary);
}
#[test]
fn exact_header_page_and_session_identities_and_referenced_set_fail_closed() {
    let (header, page) = paged();
    assert!(inspect(4, &session(), &header, &[&page]).is_err());
    let other = "f".repeat(32).try_into().unwrap();
    assert!(inspect(3, &other, &header, &[&page]).is_err());
    assert!(inspect(3, &session(), &header, &[]).is_err());
    assert!(inspect(3, &session(), &header, &[&page, &page]).is_err());
    assert!(inspect(3, &session(), &[], &[]).is_err()); // No implicit empty missing header.
    for field in ["version", "job", "session", "number", "events"] {
        let mut changed: Value = serde_json::from_slice(&page).unwrap();
        changed[field] = match field {
            "session" => "f".repeat(32).into(),
            "events" => json!([]),
            _ => 99.into(),
        };
        let changed = bytes(&changed);
        let mut h: Value = serde_json::from_slice(&header).unwrap();
        h["pages"][0]["sha256"] = pages::digest(&changed).into();
        assert!(
            inspect(3, &session(), &bytes(&h), &[&changed]).is_err(),
            "{field}"
        );
    }
    let mut changed = page.clone();
    changed.push(b' ');
    assert!(inspect(3, &session(), &header, &[&changed]).is_err());
}
#[test]
fn malformed_events_across_archive_boundary_are_rejected_without_adoption_or_truncation() {
    let (header, page) = paged();
    for field in [
        "sequence",
        "request",
        "command",
        "depth",
        "code",
        "reference",
    ] {
        let mut changed: Value = serde_json::from_slice(&header).unwrap();
        changed["events"][1][field] = match field {
            "command" => "DIFFERENT".into(),
            "code" => "invalid code".into(),
            "depth" => 33.into(),
            _ => 0.into(),
        };
        assert!(
            inspect(3, &session(), &bytes(&changed), &[&page]).is_err(),
            "{field}"
        );
    }
    let duplicate = String::from_utf8(header.clone())
        .unwrap()
        .replacen('{', "{\"number\":3,", 1);
    assert!(inspect(3, &session(), duplicate.as_bytes(), &[&page]).is_err());
    let mut active = serde_json::from_slice::<Value>(&header).unwrap();
    active["events"] = json!([]);
    assert!(inspect(3, &session(), &bytes(&active), &[&page]).is_err());
    active["version"] = 1.into();
    assert!(inspect(3, &session(), &bytes(&active), &[&page]).is_err());
    assert!(inspect(3, &session(), &vec![b' '; MAX_BYTES + 1], &[]).is_err());
    assert!(inspect(3, &session(), &header, &[&vec![b' '; MAX_BYTES + 1]]).is_err());
}
fn candidate() -> crate::scheduler::registry::cohort::Candidate {
    let input = serde_json::from_str(include_str!(
        "../../../../../tests/fixtures/job-registry-catalog-cohort.json"
    ))
    .unwrap();
    crate::scheduler::registry::cohort::Candidate::convert(input).unwrap()
}
#[test]
fn qualified_cohort_consumer_uses_exact_durable_job_session_and_revalidates_all_components() {
    let cohort = candidate();
    let (header, page) = paged();
    assert_eq!(
        cohort
            .validate_committed_batch_log(3, &header, &[&page])
            .unwrap(),
        inspect(3, &session(), &header, &[&page]).unwrap()
    );
    assert!(
        cohort
            .validate_committed_batch_log(1, &legacy(), &[])
            .is_err()
    ); // Unbound job.
    assert!(
        cohort
            .validate_committed_batch_log(999, &legacy(), &[])
            .is_err()
    );
    for field in ["session", "queue", "context", "directory", "catalog"] {
        let mut c = candidate();
        let mut s: Value = serde_json::from_str(&c.sessions).unwrap();
        match field {
            "session" => s["bindings"][0]["session"] = "f".repeat(32).into(),
            "queue" => s["bindings"][0]["queue"] = "QSYS/OTHER".into(),
            "context" => s["bindings"][0]["context"]["uid"] = 42.into(),
            "directory" => s["inode"] = 100.into(),
            _ => c.catalog = Some("[]".into()),
        }
        c.sessions = s.to_string();
        assert!(
            c.validate_committed_batch_log(3, &header, &[&page])
                .is_err(),
            "{field}"
        );
    }
    let checked = cohort
        .validate_committed_batch_log(3, &header, &[&page])
        .unwrap();
    assert_eq!(checked.session, session());
    assert!(cohort.catalog.is_some());
}
