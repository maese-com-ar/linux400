//! Explicit local severity0..99. Zero keeps historical receipts byte-for-byte.
use super::invalid;
use serde::Deserialize;
use std::io;
pub(super) fn is_zero(value: &u8) -> bool {
    *value == 0
}
pub(super) fn validate(value: u8) -> io::Result<()> {
    if value > 99 {
        Err(invalid("SEV requires an integer0..99"))
    } else {
        Ok(())
    }
}
pub(super) fn validate_version(bytes: &[u8], version: u32) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Header {
        inquiries: Vec<Level>,
        #[serde(default)]
        retired: Vec<Level>,
    }
    #[derive(Deserialize)]
    struct Level {
        #[serde(default, deserialize_with = "present")]
        severity: bool,
    }
    fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        serde::de::IgnoredAny::deserialize(d).map(|_| true)
    }
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if version < 9
        && header
            .inquiries
            .iter()
            .chain(&header.retired)
            .any(|r| r.severity)
    {
        return Err(invalid("Explicit severity requires message schema9"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::os::unix::fs::PermissionsExt;
    fn actor(uid: u32) -> Actor {
        Actor {
            uid,
            profile: format!("USER{uid}"),
            job: format!("JOB{uid}"),
        }
    }
    fn fixture() -> (tempfile::TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(&root.path().join("messages")).unwrap();
        (root, store)
    }
    fn data(severity: u8) -> MessageData {
        MessageData {
            kind: Kind::Informational,
            source: Source::Inline,
            severity,
        }
    }
    const LEGACY: &[u8] = include_bytes!("../../tests/fixtures/message-severity-legacy8.json");
    #[test]
    fn actual_native_schema8_migrates_to9_with_identical_zero_receipt_and_identity() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("messages");
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let path = directory.join("state.json");
        fs::write(&path, LEGACY).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let previous = decode_snapshot(LEGACY).unwrap();
        assert_eq!(previous.version, 8);
        let store = Store::open(&directory).unwrap();
        assert_eq!(store.state.version, 9);
        assert_eq!(store.state.inquiries, previous.inquiries);
        assert_eq!(store.state.retired, previous.retired);
        assert_eq!(store.state.next_number, previous.next_number);
        let retired = &store.state.retired[0];
        assert_eq!(retired.severity, 0);
        assert_eq!(
            retired.submission_digest,
            "77cd8d9929cd916729dcda0b522c2afe1734436d6eec696a895eda5ca427e1a0"
        );
        assert_eq!(
            store
                .retired_submission(
                    &retired.queue_id,
                    &retired.sender,
                    &retired.key,
                    "legacy-retired-body",
                    Kind::Informational,
                    &Source::Inline
                )
                .unwrap()
                .unwrap(),
            retired
        );
    }
    #[test]
    fn zero_digest_preserves_historical_domain_and_nonzero_is_separate() {
        assert_eq!(
            retired::classified_digest(
                "legacy-retired-body",
                Kind::Informational,
                &Source::Inline,
                0
            )
            .unwrap(),
            "77cd8d9929cd916729dcda0b522c2afe1734436d6eec696a895eda5ca427e1a0"
        );
        assert_eq!(
            retired::classified_digest(
                "legacy-retired-body",
                Kind::Informational,
                &Source::Inline,
                99
            )
            .unwrap(),
            "276458f79f6f3f672e6344725fafa2a45e599d306dd3df78f5cef6f599f2bd92"
        );
        assert_ne!(
            retired::classified_digest(
                "legacy-retired-body",
                Kind::Informational,
                &Source::Inline,
                99
            )
            .unwrap(),
            retired::submission_digest("legacy-retired-body", Kind::Informational, &Source::Inline)
                .unwrap()
        );
    }
    #[test]
    fn severity_binds_live_ack_retired_retry_and_restart_without_replay() {
        let (root, mut store) = fixture();
        let message = store
            .send_classified("queue", actor(1001), "key", "body", data(99))
            .unwrap();
        assert_eq!(message.severity, 99);
        assert_eq!(
            store
                .send_classified("queue", actor(1001), "key", "body", data(99))
                .unwrap(),
            message
        );
        let path = root.path().join("messages/state.json");
        let before = fs::read(&path).unwrap();
        assert!(
            store
                .send_classified("queue", actor(1001), "key", "body", data(98))
                .is_err()
        );
        assert!(
            store
                .send_typed("queue", actor(1001), "key", "body", Kind::Informational)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        store
            .acknowledge("queue", message.number, actor(1002), "ack")
            .unwrap();
        let retired = store
            .retire("queue", message.number, actor(1003), "remove")
            .unwrap();
        assert_eq!(retired.severity, 99);
        drop(store);
        let store = Store::open(&root.path().join("messages")).unwrap();
        assert_eq!(
            store
                .retired_classified_submission("queue", &actor(1001), "key", "body", &data(99))
                .unwrap()
                .unwrap()
                .number,
            message.number
        );
        assert!(
            store
                .retired_classified_submission("queue", &actor(1001), "key", "body", &data(98))
                .is_err()
        );
        assert!(
            store
                .retired_submission(
                    "queue",
                    &actor(1001),
                    "key",
                    "body",
                    Kind::Informational,
                    &Source::Inline
                )
                .is_err()
        );
        assert!(store.queue("queue").unwrap().is_empty());
    }
    #[test]
    fn invalid_range_never_advances_numbers_or_changes_persisted_queue() {
        let (root, mut store) = fixture();
        let path = root.path().join("messages/state.json");
        let before = fs::read(&path).unwrap();
        for severity in [100, 255] {
            assert!(
                store
                    .send_classified("queue", actor(1001), "key", "body", data(severity))
                    .is_err()
            );
            assert_eq!(fs::read(&path).unwrap(), before);
        }
        assert_eq!(
            store
                .send_classified("queue", actor(1001), "key", "body", data(0))
                .unwrap()
                .number,
            1
        );
    }
    #[test]
    fn old_field_presence_and_invalid_current_values_never_repair_or_rewrite() {
        let original: serde_json::Value = serde_json::from_slice(LEGACY).unwrap();
        for retired in [false, true] {
            let key = if retired { "retired" } else { "inquiries" };
            for value in [
                serde_json::json!(0),
                serde_json::json!(99),
                serde_json::json!(100),
                serde_json::json!(-1),
                serde_json::json!(1.5),
                serde_json::json!("1"),
                serde_json::Value::Null,
            ] {
                let mut old = original.clone();
                old[key][0]["severity"] = value.clone();
                assert!(decode_snapshot(&serde_json::to_vec(&old).unwrap()).is_err());
                old["version"] = serde_json::json!(9);
                let bytes = serde_json::to_vec(&old).unwrap();
                if value == serde_json::json!(0) || value == serde_json::json!(99) {
                    assert!(decode_snapshot(&bytes).is_ok());
                } else {
                    assert!(decode_snapshot(&bytes).is_err());
                }
            }
        }
        let mut malformed = original;
        malformed["inquiries"][0]["severity"] = serde_json::json!(0);
        let (root, store) = fixture();
        drop(store);
        let path = root.path().join("messages/state.json");
        let bytes = serde_json::to_vec(&malformed).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(Store::open(&root.path().join("messages")).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let duplicated = String::from_utf8(LEGACY.to_vec())
            .unwrap()
            .replacen("\"version\":8", "\"version\":9", 1)
            .replacen(
                "\"kind\":\"Informational\"",
                "\"kind\":\"Informational\",\"severity\":1,\"severity\":2",
                1,
            );
        assert!(decode_snapshot(duplicated.as_bytes()).is_err());
    }
    #[test]
    fn reviewed_retention_binds_nonzero_severity_and_zero_serialization_stays_legacy() {
        let (_root, mut store) = fixture();
        let message = store
            .send_classified("queue", actor(1001), "key", "body", data(99))
            .unwrap();
        store
            .acknowledge("queue", message.number, actor(1002), "ack")
            .unwrap();
        let blocked = BTreeSet::new();
        let plan = store
            .plan_retention("queue", 0, &actor(1003), &blocked)
            .unwrap();
        store.state.inquiries[0].severity = 98;
        assert!(
            store
                .apply_retention("queue", 0, actor(1003), "review", &plan.digest, &blocked)
                .is_err()
        );
        assert_eq!(store.queue("queue").unwrap().len(), 1);
        let legacy = decode_snapshot(LEGACY).unwrap();
        let encoded = serde_json::to_value(&legacy.inquiries).unwrap();
        assert!(encoded[0].get("severity").is_none());
    }
}
