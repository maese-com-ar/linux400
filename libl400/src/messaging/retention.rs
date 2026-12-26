//! Explicit reviewed retention; no timer or dedup-key expiration.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub keep: u8,
    pub before_ack_ms: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetentionDecision {
    pub queue_id: String,
    pub actor: Actor,
    pub key: String,
    pub plan: String,
    pub keep: u8,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "super::timing::optional_millis"
    )]
    pub before_ack_ms: Option<u64>,
    pub numbers: Vec<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionPlan {
    pub queue_id: String,
    pub keep: u8,
    pub before_ack_ms: Option<u64>,
    pub unknown_time: usize,
    pub digest: String,
    pub numbers: Vec<u64>,
    pub protected: usize,
    pub attended: usize,
    pub retired_available: usize,
}

pub(super) fn validate(state: &Snapshot) -> io::Result<()> {
    if state.retention.len() > MAX_RETIRED || (state.version < 7 && !state.retention.is_empty()) {
        return Err(invalid("Invalid retention ledger version or capacity"));
    }
    let retired = state
        .retired
        .iter()
        .map(|m| (m.number, m))
        .collect::<BTreeMap<_, _>>();
    let mut keys = BTreeSet::new();
    let mut members = BTreeSet::new();
    for batch in &state.retention {
        token(&batch.queue_id)?;
        batch.actor.validate()?;
        token(&batch.key)?;
        if batch.keep > 64
            || (state.version < 8 && batch.before_ack_ms.is_some())
            || !retired::valid_digest(&batch.plan)
            || batch.numbers.is_empty()
            || batch.numbers.len() > QUEUE_CAPACITY
            || !keys.insert((&batch.queue_id, batch.actor.uid, &batch.key))
            || !batch.numbers.windows(2).all(|v| v[0] < v[1])
        {
            return Err(invalid("Invalid retention ledger decision"));
        }
        for number in &batch.numbers {
            let m = retired
                .get(number)
                .ok_or_else(|| invalid("Retention decision lacks tombstone"))?;
            if !members.insert(*number)
                || m.queue_id != batch.queue_id
                || m.removal.actor != batch.actor
                || m.removal.key != batch.key
                || batch
                    .before_ack_ms
                    .is_some_and(|cutoff| m.acknowledged_at_ms.is_none_or(|time| time >= cutoff))
            {
                return Err(invalid("Retention decision/tombstone mismatch"));
            }
        }
    }
    Ok(())
}
impl Store {
    /// Trusted core: caller supplies authenticated actor, queue identity and live
    /// deliveries while holding its admission lock. No payload appears in the plan.
    pub fn plan_retention(
        &self,
        queue_id: &str,
        keep: u8,
        actor: &Actor,
        blocked: &BTreeSet<u64>,
    ) -> io::Result<RetentionPlan> {
        self.plan_retention_policy(
            queue_id,
            RetentionPolicy {
                keep,
                before_ack_ms: None,
            },
            actor,
            blocked,
        )
    }
    pub fn plan_retention_policy(
        &self,
        queue_id: &str,
        policy: RetentionPolicy,
        actor: &Actor,
        blocked: &BTreeSet<u64>,
    ) -> io::Result<RetentionPlan> {
        self.ready()?;
        token(queue_id)?;
        actor.validate()?;
        let keep = policy.keep;
        if usize::from(keep) > QUEUE_CAPACITY {
            return Err(invalid("KEEP requires0..64 attended messages"));
        }
        let queue = self.queue(queue_id)?;
        let attended = queue
            .iter()
            .filter(|m| m.acknowledgement.is_some())
            .collect::<Vec<_>>();
        let surplus = attended.len().saturating_sub(usize::from(keep));
        let numbers = attended
            .iter()
            .take(surplus)
            .filter(|m| !blocked.contains(&m.number))
            .filter(|m| {
                policy
                    .before_ack_ms
                    .is_none_or(|cutoff| m.acknowledged_at_ms.is_some_and(|time| time < cutoff))
            })
            .map(|m| m.number)
            .collect::<Vec<_>>();
        let protected = attended
            .iter()
            .take(surplus)
            .filter(|m| blocked.contains(&m.number))
            .count();
        let live = queue
            .iter()
            .filter(|m| blocked.contains(&m.number))
            .map(|m| m.number)
            .collect::<Vec<_>>();
        let available = MAX_RETIRED - self.state.retired.len();
        let legacy_input = (
            queue_id,
            keep,
            (actor.uid, &actor.profile),
            &queue,
            live,
            available,
        );
        let digest = match policy.before_ack_ms {
            None => retired::digest(&legacy_input)?,
            Some(cutoff) => retired::digest(&("ack-before-v1", cutoff, &legacy_input))?,
        };
        Ok(RetentionPlan {
            queue_id: queue_id.into(),
            keep,
            before_ack_ms: policy.before_ack_ms,
            unknown_time: attended
                .iter()
                .take(surplus)
                .filter(|m| m.acknowledged_at_ms.is_none())
                .count(),
            digest,
            numbers,
            protected,
            attended: attended.len(),
            retired_available: available,
        })
    }
    pub fn apply_retention(
        &mut self,
        queue_id: &str,
        keep: u8,
        actor: Actor,
        key: &str,
        expected: &str,
        blocked: &BTreeSet<u64>,
    ) -> io::Result<Option<RetentionDecision>> {
        self.apply_retention_policy(
            queue_id,
            RetentionPolicy {
                keep,
                before_ack_ms: None,
            },
            actor,
            key,
            expected,
            blocked,
        )
    }
    pub fn apply_retention_policy(
        &mut self,
        queue_id: &str,
        policy: RetentionPolicy,
        actor: Actor,
        key: &str,
        expected: &str,
        blocked: &BTreeSet<u64>,
    ) -> io::Result<Option<RetentionDecision>> {
        self.ready()?;
        token(queue_id)?;
        actor.validate()?;
        token(key)?;
        let keep = policy.keep;
        if !retired::valid_digest(expected) || usize::from(keep) > QUEUE_CAPACITY {
            return Err(invalid("Invalid retention plan or KEEP"));
        }
        if let Some(batch) = self
            .state
            .retention
            .iter()
            .find(|b| b.queue_id == queue_id && b.actor.uid == actor.uid && b.key == key)
        {
            if batch.actor.profile != actor.profile
                || batch.plan != expected
                || batch.keep != keep
                || batch.before_ack_ms != policy.before_ack_ms
            {
                return Err(invalid("Retention idempotency conflict"));
            }
            return Ok(Some(batch.clone()));
        }
        let plan = self.plan_retention_policy(queue_id, policy, &actor, blocked)?;
        if plan.digest != expected {
            return Err(invalid("Retention plan changed; review a new plan"));
        }
        if plan.numbers.is_empty() {
            return Ok(None);
        }
        if plan.numbers.len() > plan.retired_available || self.state.retention.len() >= MAX_RETIRED
        {
            return Err(invalid(
                "Retention tombstone/ledger capacity reached; no messages removed",
            ));
        }
        let decision = RetentionDecision {
            queue_id: queue_id.into(),
            actor,
            key: key.into(),
            plan: expected.into(),
            keep,
            before_ack_ms: policy.before_ack_ms,
            numbers: plan.numbers,
        };
        let mut candidate = self.state.clone();
        for number in &decision.numbers {
            let message = candidate
                .inquiries
                .iter()
                .find(|m| m.number == *number)
                .expect("reviewed retention member");
            candidate
                .retired
                .push(Retired::from_message(message, decision.actor.clone(), key)?);
        }
        candidate
            .inquiries
            .retain(|m| !decision.numbers.contains(&m.number));
        candidate.retired.sort_by_key(|m| m.number);
        candidate.retention.push(decision.clone());
        self.install(candidate)?;
        Ok(Some(decision))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn actor(uid: u32, job: &str) -> Actor {
        Actor {
            uid,
            profile: format!("USER{uid}"),
            job: job.into(),
        }
    }
    fn fixture() -> (tempfile::TempDir, Store) {
        let r = tempfile::tempdir().unwrap();
        let s = Store::open(&r.path().join("messages")).unwrap();
        (r, s)
    }
    fn send(s: &mut Store, key: &str, kind: Kind, ack: bool) -> u64 {
        let m = s
            .send_typed(
                "queue",
                actor(1001, "sender"),
                key,
                &format!("private-{key}"),
                kind,
            )
            .unwrap();
        if ack {
            s.acknowledge("queue", m.number, actor(1002, "ack"), &format!("ack-{key}"))
                .unwrap();
        }
        m.number
    }
    #[test]
    fn keep_is_cardinality_not_age_and_wait_protection_does_not_delete_kept_messages() {
        let (_r, mut s) = fixture();
        let admin = actor(1003, "review");
        let first = send(&mut s, "one", Kind::Informational, true);
        let pending = send(&mut s, "pending", Kind::Inquiry, false);
        let second = send(&mut s, "two", Kind::Diagnostic, true);
        let unread = send(&mut s, "unread", Kind::Informational, false);
        let newest = send(&mut s, "new", Kind::Informational, true);
        let blocked = BTreeSet::from([first]);
        let plan = s.plan_retention("queue", 1, &admin, &blocked).unwrap();
        assert_eq!(plan.numbers, [second]);
        assert_eq!((plan.attended, plan.protected), (3, 1));
        let decision = s
            .apply_retention("queue", 1, admin, "batch", &plan.digest, &blocked)
            .unwrap()
            .unwrap();
        assert_eq!(decision.numbers, [second]);
        assert_eq!(
            s.queue("queue")
                .unwrap()
                .iter()
                .map(|m| m.number)
                .collect::<Vec<_>>(),
            [first, pending, unread, newest]
        );
        assert!(
            s.retired_submission(
                "queue",
                &actor(1001, "restart"),
                "two",
                "private-two",
                Kind::Diagnostic,
                &Source::Inline
            )
            .unwrap()
            .is_some()
        );
        let all = s
            .plan_retention("queue", 0, &actor(1003, "review"), &BTreeSet::new())
            .unwrap();
        assert_eq!(all.numbers, [first, newest]);
        assert!(
            s.plan_retention("queue", 65, &actor(1003, "review"), &BTreeSet::new())
                .is_err()
        );
        assert!(
            s.plan_retention("queue", 64, &actor(1003, "review"), &BTreeSet::new())
                .unwrap()
                .numbers
                .is_empty()
        );
    }
    #[test]
    fn changed_queue_identity_actor_content_reply_ack_and_delivery_require_new_review() {
        let (_r, mut s) = fixture();
        let admin = actor(1003, "review");
        let none = BTreeSet::new();
        let first = send(&mut s, "one", Kind::Informational, true);
        let old = s.plan_retention("queue", 0, &admin, &none).unwrap();
        assert_ne!(
            old.digest,
            s.plan_retention("queue", 1, &admin, &none).unwrap().digest
        );
        assert_ne!(
            old.digest,
            s.plan_retention("other", 0, &admin, &none).unwrap().digest
        );
        assert_ne!(
            old.digest,
            s.plan_retention("queue", 0, &actor(1004, "review"), &none)
                .unwrap()
                .digest
        );
        assert!(
            s.apply_retention(
                "queue",
                0,
                admin.clone(),
                "batch",
                &old.digest,
                &BTreeSet::from([first])
            )
            .is_err()
        );
        let pending = send(&mut s, "pending", Kind::Inquiry, false);
        let before = s.state.clone();
        assert!(
            s.apply_retention("queue", 0, admin.clone(), "batch", &old.digest, &none)
                .is_err()
        );
        assert_eq!(
            serde_json::to_vec(&s.state).unwrap(),
            serde_json::to_vec(&before).unwrap()
        );
        let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
        s.answer(pending, actor(1002, "reply"), "reply", "private-reply")
            .unwrap();
        assert!(
            s.apply_retention("queue", 0, admin.clone(), "batch", &plan.digest, &none)
                .is_err()
        );
        let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
        s.acknowledge("queue", pending, actor(1002, "ack"), "ack")
            .unwrap();
        assert!(
            s.apply_retention("queue", 0, admin, "batch", &plan.digest, &none)
                .is_err()
        );
    }
    #[test]
    fn one_atomic_decision_preserves_audit_dedup_and_exact_retry_after_restart() {
        let (r, mut s) = fixture();
        let admin = actor(1003, "original");
        let none = BTreeSet::new();
        let first = send(&mut s, "one", Kind::Informational, true);
        let second = send(&mut s, "two", Kind::Diagnostic, true);
        let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
        let d = s
            .apply_retention("queue", 0, admin, "batch", &plan.digest, &none)
            .unwrap()
            .unwrap();
        assert_eq!(d.numbers, [first, second]);
        drop(s);
        let mut s = Store::open(&r.path().join("messages")).unwrap();
        let bytes = fs::read(r.path().join("messages/state.json")).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private-"));
        assert_eq!(
            s.apply_retention(
                "queue",
                0,
                actor(1003, "retry"),
                "batch",
                &plan.digest,
                &none
            )
            .unwrap(),
            Some(d)
        );
        assert_eq!(
            fs::read(r.path().join("messages/state.json")).unwrap(),
            bytes
        );
        assert!(
            s.apply_retention(
                "queue",
                1,
                actor(1003, "retry"),
                "batch",
                &plan.digest,
                &none
            )
            .is_err()
        );
        assert!(
            s.apply_retention(
                "queue",
                0,
                actor(1003, "retry"),
                "batch",
                &"a".repeat(64),
                &none
            )
            .is_err()
        );
        assert!(
            s.send_typed(
                "queue",
                actor(1001, "retry"),
                "one",
                "private-one",
                Kind::Informational
            )
            .is_err()
        );
        let empty = s
            .plan_retention("queue", 0, &actor(1003, "new"), &none)
            .unwrap();
        assert!(
            s.apply_retention(
                "queue",
                0,
                actor(1003, "new"),
                "empty",
                &empty.digest,
                &none
            )
            .unwrap()
            .is_none()
        );
        assert_eq!(
            fs::read(r.path().join("messages/state.json")).unwrap(),
            bytes
        );
    }
    #[test]
    fn insufficient_tombstones_never_partially_remove_a_reviewed_batch() {
        let (r, mut s) = fixture();
        let admin = actor(1003, "admin");
        let none = BTreeSet::new();
        send(&mut s, "one", Kind::Informational, true);
        send(&mut s, "two", Kind::Informational, true);
        let mut state = s.state.clone();
        let template = state.inquiries[0].clone();
        for i in 1..MAX_RETIRED {
            let mut message = template.clone();
            message.number = i as u64;
            message.key = format!("old-{i}");
            state
                .retired
                .push(Retired::from_message(&message, admin.clone(), "remove").unwrap());
        }
        for (i, m) in state.inquiries.iter_mut().enumerate() {
            m.number = (MAX_RETIRED + i) as u64;
        }
        state.next_number = (MAX_RETIRED + 2) as u64;
        s.install(state).unwrap();
        let bytes = fs::read(r.path().join("messages/state.json")).unwrap();
        let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
        assert_eq!(plan.retired_available, 1);
        assert_eq!(plan.numbers.len(), 2);
        assert!(
            s.apply_retention("queue", 0, admin, "batch", &plan.digest, &none)
                .is_err()
        );
        assert_eq!(
            fs::read(r.path().join("messages/state.json")).unwrap(),
            bytes
        );
        assert_eq!(s.queue("queue").unwrap().len(), 2);
    }
    #[test]
    fn legacy_presence_and_corrupt_ledger_members_are_rejected_without_repair() {
        let (r, mut s) = fixture();
        let admin = actor(1003, "admin");
        let none = BTreeSet::new();
        send(&mut s, "one", Kind::Informational, true);
        let mut original = s.state.clone();
        // Model an actual pre8 snapshot, whose ACK has no clock provenance.
        for message in &mut original.inquiries {
            message.acknowledged_at_ms = None;
        }
        let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
        s.apply_retention("queue", 0, admin, "batch", &plan.digest, &none)
            .unwrap();
        let valid = serde_json::to_value(&s.state).unwrap();
        for version in 1..=6 {
            for ledger in [
                serde_json::json!([]),
                serde_json::Value::Null,
                valid["retention"].clone(),
            ] {
                let mut v = serde_json::to_value(&original).unwrap();
                v["version"] = version.into();
                v["retention"] = ledger;
                assert!(decode_snapshot(&serde_json::to_vec(&v).unwrap()).is_err());
            }
        }
        for (key, value) in [
            ("plan", serde_json::json!("bad")),
            ("keep", serde_json::json!(65)),
            ("numbers", serde_json::json!([])),
            ("numbers", serde_json::json!([1, 1])),
            ("numbers", serde_json::json!([2])),
        ] {
            let mut v = valid.clone();
            v["retention"][0][key] = value;
            assert!(decode_snapshot(&serde_json::to_vec(&v).unwrap()).is_err());
        }
        let mut v = valid.clone();
        v["retention"][0]["actor"]["job"] = "substituted".into();
        assert!(decode_snapshot(&serde_json::to_vec(&v).unwrap()).is_err());
        drop(s);
        let path = r.path().join("messages/state.json");
        let mut v = serde_json::to_value(&original).unwrap();
        v["version"] = 6.into();
        crate::persistence::atomic_write(&path, &serde_json::to_vec(&v).unwrap(), 0o600).unwrap();
        let s = Store::open(&r.path().join("messages")).unwrap();
        assert_eq!(s.state.version, VERSION);
        assert_eq!(s.state.inquiries, original.inquiries);
    }
    #[test]
    fn uncertain_atomic_write_before_or_after_commit_blocks_until_reopen_without_replay() {
        for after in [false, true] {
            let (r, mut s) = fixture();
            let admin = actor(1003, "admin");
            let none = BTreeSet::new();
            send(&mut s, "one", Kind::Informational, true);
            send(&mut s, "two", Kind::Diagnostic, true);
            let before = s.state.clone();
            let plan = s.plan_retention("queue", 0, &admin, &none).unwrap();
            let d = s
                .apply_retention("queue", 0, admin.clone(), "batch", &plan.digest, &none)
                .unwrap()
                .unwrap();
            let candidate = s.state.clone();
            s.install(before).unwrap();
            assert!(
                s.install_with(candidate, |path, bytes| {
                    if after {
                        crate::persistence::atomic_write(path, bytes, 0o600)?;
                    }
                    Err(io::Error::other("synthetic persistence window"))
                })
                .is_err()
            );
            assert!(
                s.apply_retention("queue", 0, admin.clone(), "batch", &plan.digest, &none)
                    .is_err()
            );
            drop(s);
            let mut s = Store::open(&r.path().join("messages")).unwrap();
            assert_eq!(s.queue("queue").unwrap().len(), if after { 0 } else { 2 });
            assert_eq!(
                s.apply_retention("queue", 0, admin, "batch", &plan.digest, &none)
                    .unwrap(),
                Some(d)
            );
            assert!(s.queue("queue").unwrap().is_empty());
            assert_eq!(s.state.retention.len(), 1);
        }
    }
}
