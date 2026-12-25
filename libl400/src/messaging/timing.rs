//! Observed wall-clock ACK time; absent legacy provenance is never invented.
use super::*;

pub(super) fn unix_millis() -> io::Result<u64> {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(invalid)?;
    u64::try_from(elapsed.as_millis()).map_err(invalid)
}
pub(super) fn optional_millis<'de, D: serde::Deserializer<'de>>(
    decoder: D,
) -> Result<Option<u64>, D::Error> {
    // Absent is legacy unknown. Explicit null is not an integer timestamp.
    u64::deserialize(decoder).map(Some)
}
pub(super) fn validate_version(bytes: &[u8], version: u32) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Header {
        inquiries: Vec<TimeHeader>,
        #[serde(default)]
        retired: Vec<TimeHeader>,
        #[serde(default)]
        retention: Vec<DecisionHeader>,
    }
    #[derive(Deserialize)]
    struct TimeHeader {
        #[serde(default, deserialize_with = "present")]
        acknowledged_at_ms: bool,
    }
    #[derive(Deserialize)]
    struct DecisionHeader {
        #[serde(default, deserialize_with = "present")]
        before_ack_ms: bool,
    }
    fn present<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<bool, D::Error> {
        serde::de::IgnoredAny::deserialize(decoder).map(|_| true)
    }
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if version < 8
        && (header
            .inquiries
            .iter()
            .chain(&header.retired)
            .any(|m| m.acknowledged_at_ms)
            || header.retention.iter().any(|d| d.before_ack_ms))
    {
        return Err(invalid("ACK-time fields require message schema8"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn actor() -> Actor {
        Actor {
            uid: 1001,
            profile: "FIXTURE".into(),
            job: "original".into(),
        }
    }
    fn fixture() -> (tempfile::TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(&root.path().join("messages")).unwrap();
        (root, store)
    }
    fn send(store: &mut Store, key: &str, time: Option<u64>) -> u64 {
        let number = store
            .send_typed("queue", actor(), key, "private-body", Kind::Informational)
            .unwrap()
            .number;
        if let Some(time) = time {
            store
                .acknowledge_with_clock("queue", number, actor(), &format!("ack-{key}"), || {
                    Ok(time)
                })
                .unwrap();
        }
        number
    }
    fn policy(keep: u8, before: u64) -> RetentionPolicy {
        RetentionPolicy {
            keep,
            before_ack_ms: Some(before),
        }
    }
    fn bytes(root: &tempfile::TempDir) -> Vec<u8> {
        fs::read(root.path().join("messages/state.json")).unwrap()
    }
    #[test]
    fn ack_clock_failure_has_no_effect_and_retry_preserves_original_zero_time_after_restart() {
        let (root, mut store) = fixture();
        let number = send(&mut store, "one", None);
        let before = bytes(&root);
        assert!(
            store
                .acknowledge_with_clock("queue", number, actor(), "ack", || Err(io::Error::other(
                    "synthetic clock unavailable"
                )))
                .is_err()
        );
        assert_eq!(bytes(&root), before);
        assert!(
            store
                .get(number)
                .unwrap()
                .unwrap()
                .acknowledgement
                .is_none()
        );
        let original = store
            .acknowledge_with_clock("queue", number, actor(), "ack", || Ok(0))
            .unwrap();
        assert_eq!(original.acknowledged_at_ms, Some(0));
        let recorded = bytes(&root);
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            store
                .acknowledge_with_clock("queue", number, actor(), "ack", || panic!(
                    "retry queried clock"
                ))
                .unwrap(),
            original
        );
        assert_eq!(bytes(&root), recorded);
        let retired = store.retire("queue", number, actor(), "remove").unwrap();
        assert_eq!(retired.acknowledged_at_ms, Some(0));
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            store.retire("queue", number, actor(), "remove").unwrap(),
            retired
        );
    }
    #[test]
    fn legacy_migration_preserves_unknown_time_and_rejects_early_field_presence_and_bad_types() {
        let (root, mut store) = fixture();
        let number = send(&mut store, "one", Some(10));
        let mut legacy = serde_json::to_value(&store.state).unwrap();
        legacy["version"] = 7.into();
        legacy["inquiries"][0]
            .as_object_mut()
            .unwrap()
            .remove("acknowledged_at_ms");
        let expected = decode_snapshot(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        for version in [5, 6, 7] {
            let mut older = legacy.clone();
            older["version"] = version.into();
            assert!(decode_snapshot(&serde_json::to_vec(&older).unwrap()).is_ok());
            for value in [serde_json::Value::Null, serde_json::json!(10)] {
                older["inquiries"][0]["acknowledged_at_ms"] = value;
                assert!(decode_snapshot(&serde_json::to_vec(&older).unwrap()).is_err());
            }
        }
        drop(store);
        crate::persistence::atomic_write(
            &root.path().join("messages/state.json"),
            &serde_json::to_vec(&legacy).unwrap(),
            0o600,
        )
        .unwrap();
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(store.state.version, VERSION);
        assert_eq!(store.state.inquiries, expected.inquiries);
        assert_eq!(store.get(number).unwrap().unwrap().acknowledged_at_ms, None);
        let recorded = bytes(&root);
        assert_eq!(
            store
                .acknowledge_with_clock("queue", number, actor(), "ack-one", || panic!(
                    "legacy retry fabricated timestamp"
                ))
                .unwrap()
                .acknowledged_at_ms,
            None
        );
        assert_eq!(bytes(&root), recorded);
        for value in [
            serde_json::Value::Null,
            serde_json::json!(-1),
            serde_json::json!(1.5),
            serde_json::json!("10"),
            serde_json::json!(true),
        ] {
            let mut invalid = serde_json::to_value(&store.state).unwrap();
            invalid["inquiries"][0]["acknowledged_at_ms"] = value;
            assert!(decode_snapshot(&serde_json::to_vec(&invalid).unwrap()).is_err());
        }
        let mut orphan = store.state.clone();
        orphan.inquiries[0].acknowledgement = None;
        orphan.inquiries[0].acknowledged_at_ms = Some(10);
        assert!(orphan.validate().is_err());
    }
    #[test]
    fn cutoff_is_exclusive_keep_is_by_sequence_and_unknown_or_live_entries_are_protected() {
        let (_root, mut store) = fixture();
        let none = BTreeSet::new();
        let first = send(&mut store, "first", Some(10));
        let unknown = send(&mut store, "legacy", Some(1));
        let newest = send(&mut store, "newest", Some(0)); // Clock rollback, sequence still newest.
        let unread = send(&mut store, "unread", None);
        let mut candidate = store.state.clone();
        candidate.inquiries[1].acknowledged_at_ms = None;
        store.install(candidate).unwrap();
        let boundary = store
            .plan_retention_policy("queue", policy(1, 10), &actor(), &none)
            .unwrap();
        assert!(boundary.numbers.is_empty());
        assert_eq!(boundary.unknown_time, 1);
        let plan = store
            .plan_retention_policy("queue", policy(1, 11), &actor(), &none)
            .unwrap();
        assert_eq!(plan.numbers, [first]);
        assert_eq!((plan.attended, plan.unknown_time), (3, 1));
        let blocked = BTreeSet::from([first]);
        let held = store
            .plan_retention_policy("queue", policy(1, u64::MAX), &actor(), &blocked)
            .unwrap();
        assert!(held.numbers.is_empty());
        assert_eq!(held.protected, 1);
        assert!(
            store
                .plan_retention_policy("queue", policy(0, 0), &actor(), &none)
                .unwrap()
                .numbers
                .is_empty()
        );
        store
            .apply_retention_policy(
                "queue",
                policy(1, 11),
                actor(),
                "batch",
                &plan.digest,
                &none,
            )
            .unwrap();
        assert_eq!(
            store
                .queue("queue")
                .unwrap()
                .iter()
                .map(|m| m.number)
                .collect::<Vec<_>>(),
            [unknown, newest, unread]
        );
        assert_eq!(
            store.retired(first).unwrap().unwrap().acknowledged_at_ms,
            Some(10)
        );
        // Explicit cardinality-only mode retains its old treatment of unknown times.
        assert_eq!(
            store
                .plan_retention("queue", 1, &actor(), &none)
                .unwrap()
                .numbers,
            [unknown]
        );
    }
    #[test]
    fn cutoff_changes_stale_plans_and_exact_retry_retains_decision_and_time_without_replay() {
        let (root, mut store) = fixture();
        let none = BTreeSet::new();
        let first = send(&mut store, "one", Some(10));
        let plan = store
            .plan_retention_policy("queue", policy(0, 11), &actor(), &none)
            .unwrap();
        let before = bytes(&root);
        for changed in [
            policy(0, 12),
            RetentionPolicy {
                keep: 0,
                before_ack_ms: None,
            },
        ] {
            assert!(
                store
                    .apply_retention_policy("queue", changed, actor(), "batch", &plan.digest, &none)
                    .is_err()
            );
            assert_eq!(bytes(&root), before);
        }
        assert!(
            store
                .apply_retention_policy(
                    "queue",
                    policy(0, 11),
                    actor(),
                    "batch",
                    &plan.digest,
                    &BTreeSet::from([first])
                )
                .is_err()
        );
        let decision = store
            .apply_retention_policy(
                "queue",
                policy(0, 11),
                actor(),
                "batch",
                &plan.digest,
                &none,
            )
            .unwrap()
            .unwrap();
        let recorded = bytes(&root);
        assert_eq!(decision.before_ack_ms, Some(11));
        assert!(!String::from_utf8_lossy(&recorded).contains("private-body"));
        drop(store);
        let mut store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            store
                .apply_retention_policy(
                    "queue",
                    policy(0, 11),
                    actor(),
                    "batch",
                    &plan.digest,
                    &none
                )
                .unwrap(),
            Some(decision)
        );
        assert_eq!(bytes(&root), recorded);
        assert!(
            store
                .apply_retention_policy(
                    "queue",
                    policy(0, 12),
                    actor(),
                    "batch",
                    &plan.digest,
                    &none
                )
                .is_err()
        );
        assert!(
            store
                .send_typed("queue", actor(), "one", "private-body", Kind::Informational)
                .is_err()
        );
    }
    #[test]
    fn timed_ledger_requires_original_known_ack_below_cutoff_and_strict_versioned_integer_fields() {
        let (_root, mut store) = fixture();
        let none = BTreeSet::new();
        send(&mut store, "one", Some(10));
        let plan = store
            .plan_retention_policy("queue", policy(0, 11), &actor(), &none)
            .unwrap();
        store
            .apply_retention_policy(
                "queue",
                policy(0, 11),
                actor(),
                "batch",
                &plan.digest,
                &none,
            )
            .unwrap();
        let original = serde_json::to_value(&store.state).unwrap();
        for time in [
            serde_json::Value::Null,
            serde_json::json!(11),
            serde_json::json!(u64::MAX),
        ] {
            let mut bad = original.clone();
            bad["retired"][0]["acknowledged_at_ms"] = time;
            assert!(decode_snapshot(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        let mut unknown = original.clone();
        unknown["retired"][0]
            .as_object_mut()
            .unwrap()
            .remove("acknowledged_at_ms");
        assert!(decode_snapshot(&serde_json::to_vec(&unknown).unwrap()).is_err());
        for cutoff in [
            serde_json::Value::Null,
            serde_json::json!(-1),
            serde_json::json!(1.5),
            serde_json::json!("11"),
            serde_json::json!(10),
        ] {
            let mut bad = original.clone();
            bad["retention"][0]["before_ack_ms"] = cutoff;
            assert!(decode_snapshot(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
        let mut old = original.clone();
        old["version"] = 7.into();
        assert!(decode_snapshot(&serde_json::to_vec(&old).unwrap()).is_err());
        old["retired"][0]
            .as_object_mut()
            .unwrap()
            .remove("acknowledged_at_ms");
        old["retention"][0]
            .as_object_mut()
            .unwrap()
            .remove("before_ack_ms");
        assert!(decode_snapshot(&serde_json::to_vec(&old).unwrap()).is_ok());
        for (section, key) in [
            ("retired", "acknowledged_at_ms"),
            ("retention", "before_ack_ms"),
        ] {
            let mut bad = old.clone();
            bad[section][0][key] = serde_json::Value::Null;
            assert!(decode_snapshot(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
    }
    #[test]
    fn timed_atomic_windows_reopen_to_old_or_whole_and_never_replay_a_recorded_batch() {
        for after in [false, true] {
            let (root, mut store) = fixture();
            let none = BTreeSet::new();
            send(&mut store, "one", Some(10));
            send(&mut store, "two", Some(20));
            let before = store.state.clone();
            let plan = store
                .plan_retention_policy("queue", policy(0, 21), &actor(), &none)
                .unwrap();
            let decision = store
                .apply_retention_policy(
                    "queue",
                    policy(0, 21),
                    actor(),
                    "batch",
                    &plan.digest,
                    &none,
                )
                .unwrap()
                .unwrap();
            let candidate = store.state.clone();
            store.install(before).unwrap();
            assert!(
                store
                    .install_with(candidate, |path, bytes| {
                        if after {
                            crate::persistence::atomic_write(path, bytes, 0o600)?;
                        }
                        Err(io::Error::other("synthetic write acknowledgement window"))
                    })
                    .is_err()
            );
            assert!(
                store
                    .plan_retention_policy("queue", policy(0, 21), &actor(), &none)
                    .is_err()
            );
            drop(store);
            let mut store = Store::open(&root.path().join("messages")).unwrap();
            assert_eq!(
                store.queue("queue").unwrap().len(),
                if after { 0 } else { 2 }
            );
            assert_eq!(
                store
                    .apply_retention_policy(
                        "queue",
                        policy(0, 21),
                        actor(),
                        "batch",
                        &plan.digest,
                        &none
                    )
                    .unwrap(),
                Some(decision)
            );
            assert_eq!(store.state.retention.len(), 1);
            assert!(store.queue("queue").unwrap().is_empty());
        }
    }
}
