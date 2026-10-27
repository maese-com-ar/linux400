//! Trusted admission primitives for the explicit Linux/400 routing subset.
//!
//! No catalog commands or implicit routing are enabled by this module. The
//! authenticated service must supply the complete reviewed rules and revalidate
//! current rule/class/subsystem authority before admission and before execution.
//! Selection happens once; recovery must use the captured decision, never a
//! fresh selection. Exact printable ASCII matching and 1..=9999 sequences are
//! Linux/400 choices, not a certified implementation of IBM routing steps.
use super::{DefinitionRef, ExecutionPolicy, QueueBinding, catalog_id, invalid, registry};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io};

fn data(value: &str) -> io::Result<()> {
    if value.is_empty() || value.len() > 80 || !value.bytes().all(|b| (32..=126).contains(&b)) {
        return Err(invalid(
            "Routing data must contain 1..=80 printable ASCII bytes",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingAdmission {
    pub rule: DefinitionRef,
    pub data: String,
    pub subsystem: String,
    pub subsystem_id: String,
}

impl RoutingAdmission {
    pub fn validate(&self) -> io::Result<()> {
        self.rule.validate()?;
        data(&self.data)?;
        registry::compatible_name(&self.subsystem)?;
        catalog_id(&self.subsystem_id)
    }

    pub fn verify_binding(&self, binding: &QueueBinding) -> io::Result<()> {
        self.validate()?;
        binding.validate()?;
        if registry::canonical_name(&self.subsystem)?
            != registry::canonical_name(&binding.subsystem)?
            || self.subsystem_id != binding.subsystem_id
        {
            return Err(invalid(
                "Routing subsystem differs from admitted queue binding",
            ));
        }
        Ok(())
    }
}

/// Reviewed immutable inputs; the class limits must come from the exact class
/// reference, not caller-selected overrides. Identity/grants are never inputs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingRule {
    pub reference: DefinitionRef,
    pub subsystem: String,
    pub subsystem_id: String,
    pub sequence: u16,
    pub comparison: String,
    pub class: DefinitionRef,
    pub cpu_seconds: u64,
    pub memory_mb: u64,
    pub elapsed_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_priority: Option<u8>,
}

impl RoutingRule {
    pub(crate) fn validate(&self) -> io::Result<()> {
        self.reference.validate()?;
        self.class.validate()?;
        super::priority::validate(self.run_priority)?;
        registry::compatible_name(&self.subsystem)?;
        catalog_id(&self.subsystem_id)?;
        data(&self.comparison)?;
        if !(1..=9999).contains(&self.sequence)
            || !(1..=20).contains(&self.cpu_seconds)
            || !(64..=2048).contains(&self.memory_mb)
            || !(1..=crate::scheduler::execution::MAX_SECONDS).contains(&self.elapsed_seconds)
        {
            return Err(invalid("Invalid routing sequence or bounded class limits"));
        }
        Ok(())
    }
}

pub(crate) fn validate_catalog(rules: &[RoutingRule]) -> io::Result<()> {
    let mut names = BTreeSet::new();
    let mut identities = BTreeSet::new();
    let mut sequences_by_name = BTreeSet::new();
    let mut sequences_by_id = BTreeSet::new();
    for rule in rules {
        rule.validate()
            .map_err(|_| invalid("Invalid routing catalog"))?;
        if !names.insert(&rule.reference.spec)
            || !identities.insert(&rule.reference.id)
            || !sequences_by_name
                .insert((registry::canonical_name(&rule.subsystem)?, rule.sequence))
            || !sequences_by_id.insert((&rule.subsystem_id, rule.sequence))
        {
            return Err(invalid("Ambiguous routing catalog"));
        }
    }
    Ok(())
}
/// Select from a complete catalog snapshot, including inaccessible rules.
/// Authorize only the deterministic winner; denial never falls back to another
/// rule. Error messages contain no private rule names or comparison payloads.
pub fn select_authorized<'a>(
    rules: &'a [RoutingRule],
    binding: &QueueBinding,
    routing_data: &str,
    authorize: impl FnOnce(&RoutingRule) -> io::Result<()>,
) -> io::Result<&'a RoutingRule> {
    binding.validate()?;
    data(routing_data)?;
    validate_catalog(rules)?;
    let mut selected: Option<&RoutingRule> = None;
    for rule in rules {
        if registry::canonical_name(&rule.subsystem)?
            == registry::canonical_name(&binding.subsystem)?
            && rule.subsystem_id == binding.subsystem_id
            && (rule.comparison == "*ANY" || rule.comparison == routing_data)
            && selected.is_none_or(|old| rule.sequence < old.sequence)
        {
            selected = Some(rule);
        }
    }
    let selected = selected.ok_or_else(|| invalid("No matching routing rule"))?;
    // Do not propagate an authorization error that might expose private data.
    authorize(selected).map_err(|_| invalid("Selected routing rule authority denied"))?;
    Ok(selected)
}

/// Capture a selection without altering the original JOBD or authenticated job
/// context. The supplied rule must already have been selected/authorized.
pub fn capture(
    base: &ExecutionPolicy,
    rule: &RoutingRule,
    binding: &QueueBinding,
    routing_data: &str,
) -> io::Result<ExecutionPolicy> {
    base.validate()?;
    rule.validate()?;
    if base.routing.is_some() {
        return Err(invalid("Routing admission cannot be refreshed"));
    }
    if registry::canonical_name(&rule.subsystem)? != registry::canonical_name(&binding.subsystem)?
        || rule.subsystem_id != binding.subsystem_id
    {
        return Err(invalid(
            "Routing subsystem differs from admitted queue binding",
        ));
    }
    if rule.comparison != "*ANY" && rule.comparison != routing_data {
        return Err(invalid("Captured routing comparison differs"));
    }
    let admission = RoutingAdmission {
        rule: rule.reference.clone(),
        data: routing_data.into(),
        subsystem: binding.subsystem.clone(),
        subsystem_id: rule.subsystem_id.clone(),
    };
    admission.verify_binding(binding)?;
    let policy = ExecutionPolicy {
        jobd: base.jobd.clone(),
        class: rule.class.clone(),
        cpu_seconds: rule.cpu_seconds,
        memory_mb: rule.memory_mb,
        elapsed_seconds: rule.elapsed_seconds,
        run_priority: rule.run_priority,
        aging_step: base.aging_step,
        routing: Some(admission),
    };
    policy.validate()?;
    Ok(policy)
}

/// Revalidate only the captured rule, never run selection again. The service
/// must resolve this exact reference and re-read its exact class dependency.
/// Current authority remains mandatory even when every pinned byte matches.
pub fn verify_admission(
    policy: &ExecutionPolicy,
    rule: &RoutingRule,
    binding: &QueueBinding,
    authorize: impl FnOnce(&RoutingRule) -> io::Result<()>,
) -> io::Result<()> {
    policy.validate()?;
    let admitted = policy
        .routing
        .as_ref()
        .ok_or_else(|| invalid("Routing admission missing"))?;
    admitted.verify_binding(binding)?;
    if admitted.rule != rule.reference {
        return Err(invalid("Captured routing identity/content changed"));
    }
    let mut base = policy.clone();
    base.routing = None;
    let mut expected = capture(&base, rule, binding, &admitted.data)?;
    // Preserve the pinned admission representation; only the legacy QSYS alias
    // is equivalent. Rule bytes, digest, IDs, class and all limits stay exact.
    expected.routing.as_mut().unwrap().subsystem = admitted.subsystem.clone();
    if expected != *policy {
        return Err(invalid("Captured routing class/content changed"));
    }
    authorize(rule).map_err(|_| invalid("Selected routing rule authority denied"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{
        JobState, Scheduler,
        tests::{context, fixture},
    };
    use std::fs;

    fn reference(name: &str) -> DefinitionRef {
        DefinitionRef {
            spec: format!("QGPL/{name}"),
            id: format!("id-{name}"),
            digest: "a".repeat(64),
        }
    }
    fn binding() -> QueueBinding {
        QueueBinding {
            queue: "QBATCH".into(),
            queue_id: "queue-id".into(),
            subsystem: "QBATCH".into(),
            subsystem_id: "sbs-id".into(),
        }
    }
    fn base() -> ExecutionPolicy {
        ExecutionPolicy {
            jobd: reference("JOBD"),
            class: reference("BASECLS"),
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 1,
            run_priority: None,
            aging_step: None,
            routing: None,
        }
    }
    fn rule(sequence: u16, comparison: &str) -> RoutingRule {
        RoutingRule {
            reference: reference(&format!("RTG{sequence}")),
            subsystem: "QBATCH".into(),
            subsystem_id: "sbs-id".into(),
            sequence,
            comparison: comparison.into(),
            class: reference("OTHERCLS"),
            cpu_seconds: 2,
            memory_mb: 128,
            elapsed_seconds: 2,
            run_priority: None,
        }
    }
    fn pinned(scheduler: &mut Scheduler) {
        scheduler
            .bind_catalog_subsystem("QBATCH", "sbs-id")
            .unwrap();
        scheduler.bind_catalog_queue("QBATCH", binding()).unwrap();
    }
    fn submit(scheduler: &mut Scheduler, policy: ExecutionPolicy) -> u64 {
        scheduler
            .submit_with_policy(
                "ROUTED",
                "QBATCH",
                "CALL PGM(QGPL/TRUE)",
                context(),
                50,
                Some(policy),
            )
            .unwrap()
    }

    #[test]
    fn qualified_namespace_preserves_exact_rule_and_legacy_policy_without_retargeting() {
        let r = rule(10, "*ANY");
        let bytes = serde_json::to_vec(&r).unwrap();
        let mut q = binding();
        q.queue = "QSYS/QBATCH".into();
        q.subsystem = "QSYS/QBATCH".into();
        let selected =
            select_authorized(std::slice::from_ref(&r), &q, "BATCH", |_| Ok(())).unwrap();
        let p = capture(&base(), selected, &q, "BATCH").unwrap();
        assert_eq!(p.routing.as_ref().unwrap().subsystem, q.subsystem);
        verify_admission(&p, &r, &q, |_| Ok(())).unwrap();
        let old = capture(&base(), &r, &binding(), "BATCH").unwrap();
        verify_admission(&old, &r, &q, |_| Ok(())).unwrap();
        let mut foreign = q.clone();
        foreign.subsystem = "APPA/QBATCH".into();
        assert!(
            select_authorized(std::slice::from_ref(&r), &foreign, "BATCH", |_| Ok(())).is_err()
        );
        assert!(capture(&base(), &r, &foreign, "BATCH").is_err());
        assert!(verify_admission(&p, &r, &foreign, |_| Ok(())).is_err());
        assert!(verify_admission(&p, &r, &q, |_| Err(invalid("revoked"))).is_err());
        assert_eq!(serde_json::to_vec(&r).unwrap(), bytes);
    }
    #[test]
    fn qualified_namespace_rejects_legacy_alias_sequence_collision_even_with_distinct_ids() {
        let a = rule(10, "*ANY");
        let mut b = a.clone();
        b.reference = reference("OTHER");
        b.subsystem = "QSYS/QBATCH".into();
        b.subsystem_id = "different-id".into();
        assert!(validate_catalog(&[a.clone(), b.clone()]).is_err());
        b.subsystem = "APPA/QBATCH".into();
        assert!(validate_catalog(&[a, b]).is_ok());
    }
    #[test]
    fn sequence_orders_exact_and_any_independently_of_catalog_order() {
        let b = binding();
        let rules = [rule(50, "*ANY"), rule(20, "LOW"), rule(10, "HIGH")];
        assert_eq!(
            select_authorized(&rules, &b, "LOW", |_| Ok(()))
                .unwrap()
                .sequence,
            20
        );
        assert_eq!(
            select_authorized(&rules, &b, "low", |_| Ok(()))
                .unwrap()
                .sequence,
            50
        );
        let earlier_any = [rule(1, "*ANY"), rule(20, "LOW")];
        assert_eq!(
            select_authorized(&earlier_any, &b, "LOW", |_| Ok(()))
                .unwrap()
                .sequence,
            1
        );
        let reversed: Vec<_> = rules.into_iter().rev().collect();
        assert_eq!(
            select_authorized(&reversed, &b, "HIGH", |_| Ok(()))
                .unwrap()
                .sequence,
            10
        );
    }
    #[test]
    fn winning_class_priority_replaces_base_even_when_inherited_and_cannot_refresh() {
        let mut original = base();
        original.run_priority = Some(99);
        original.aging_step = Some(1000);
        let mut selected = rule(1, "*ANY");
        selected.run_priority = Some(1);
        let captured = capture(&original, &selected, &binding(), "DATA").unwrap();
        assert_eq!(captured.run_priority, Some(1));
        assert_eq!(captured.aging_step, Some(1000));
        verify_admission(&captured, &selected, &binding(), |_| Ok(())).unwrap();
        selected.run_priority = Some(50);
        assert!(verify_admission(&captured, &selected, &binding(), |_| Ok(())).is_err());
        selected.run_priority = None;
        let inherited = capture(&original, &selected, &binding(), "DATA").unwrap();
        assert_eq!(inherited.run_priority, None);
        assert_eq!(inherited.aging_step, Some(1000));
        assert_eq!(original.run_priority, Some(99));
    }

    #[test]
    fn denial_never_falls_back_or_exposes_private_payload() {
        let rules = [rule(1, "SECRET"), rule(2, "*ANY")];
        let mut calls = 0;
        // FnOnce supports a single authority decision, never a fallback loop.
        let error = select_authorized(&rules, &binding(), "SECRET", |chosen| {
            calls += 1;
            assert_eq!(chosen.sequence, 1);
            Err(invalid("SECRET private QGPL/RTG1"))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(error.to_string(), "Selected routing rule authority denied");
        assert!(
            select_authorized(&[rule(1, "EXACT")], &binding(), "OTHER", |_| panic!(
                "no winner"
            ))
            .is_err()
        );
    }

    #[test]
    fn malformed_duplicate_and_replaced_subsystems_fail_closed() {
        for bad in ["", "\n", "é", &"X".repeat(81)] {
            assert!(
                select_authorized(&[rule(1, "*ANY")], &binding(), bad, |_| panic!(
                    "invalid data"
                ))
                .is_err()
            );
        }
        let original = rule(1, "*ANY");
        let mut duplicate = rule(1, "EXACT");
        duplicate.reference = reference("DUP");
        duplicate.subsystem_id = "replacement".into();
        assert!(
            select_authorized(
                &[original.clone(), duplicate],
                &binding(),
                "EXACT",
                |_| panic!("duplicate sequence by name")
            )
            .is_err()
        );
        let mut replaced = binding();
        replaced.subsystem_id = "replacement".into();
        assert!(
            select_authorized(
                std::slice::from_ref(&original),
                &replaced,
                "EXACT",
                |_| panic!("replacement must not match")
            )
            .is_err()
        );
        let mut invalid = rule(2, "*ANY");
        invalid.memory_mb = 1;
        assert!(
            select_authorized(&[original, invalid], &binding(), "EXACT", |_| panic!(
                "complete catalog invalid"
            ))
            .is_err()
        );
        let mut private = rule(3, "PRIVATE");
        private.subsystem = "private invalid name".into();
        let error = select_authorized(&[private], &binding(), "EXACT", |_| {
            panic!("private invalid catalog")
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "Invalid routing catalog");
    }

    #[test]
    fn capture_preserves_jobd_and_cannot_refresh_admission() {
        let base = base();
        let original = base.clone();
        let policy = capture(&base, &rule(20, "DATA"), &binding(), "DATA").unwrap();
        assert_eq!(base, original);
        assert_eq!(policy.jobd, base.jobd);
        assert_eq!(policy.cpu_seconds, 2);
        assert_eq!(policy.routing.as_ref().unwrap().data, "DATA");
        assert!(capture(&policy, &rule(1, "*ANY"), &binding(), "DATA").is_err());
        assert!(capture(&base, &rule(20, "DATA"), &binding(), "OTHER").is_err());
    }

    #[test]
    fn new_earlier_rule_changes_future_admissions_without_refreshing_history() {
        let (root, mut scheduler) = fixture(1);
        pinned(&mut scheduler);
        let policy = capture(&base(), &rule(20, "*ANY"), &binding(), "DATA").unwrap();
        let n = submit(&mut scheduler, policy.clone());
        let mut earlier = rule(1, "*ANY");
        earlier.cpu_seconds = 3;
        let rules = [earlier, rule(20, "*ANY")];
        let selected = select_authorized(&rules, &binding(), "DATA", |_| Ok(())).unwrap();
        let new_policy = capture(&base(), selected, &binding(), "DATA").unwrap();
        let newer = submit(&mut scheduler, new_policy.clone());
        scheduler.claim_next().unwrap();
        drop(scheduler);
        let recovered = Scheduler::open(&root.path().join("scheduler")).unwrap();
        let snapshot = recovered.snapshot().unwrap();
        assert_eq!(snapshot.jobs[&n].policy.as_ref(), Some(&policy));
        assert_eq!(snapshot.jobs[&n].state, JobState::Interrupted);
        assert_eq!(snapshot.jobs[&newer].policy.as_ref(), Some(&new_policy));
        assert_eq!(snapshot.jobs[&newer].state, JobState::Queued);
        assert_eq!(snapshot.jobs[&n].context, context());
        assert_eq!(snapshot.jobs[&newer].context, context());
    }

    #[test]
    fn missing_or_mismatched_binding_denies_without_persisting_or_allocating_number() {
        let (root, mut scheduler) = fixture(1);
        let path = root.path().join("scheduler/state.json");
        let before = fs::read(&path).unwrap();
        let policy = capture(&base(), &rule(1, "*ANY"), &binding(), "DATA").unwrap();
        assert!(
            scheduler
                .submit_with_policy(
                    "ROUTED",
                    "QBATCH",
                    "CALL PGM(QGPL/TRUE)",
                    context(),
                    50,
                    Some(policy.clone())
                )
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        pinned(&mut scheduler);
        let before = fs::read(&path).unwrap();
        let mut bad = policy;
        bad.routing.as_mut().unwrap().subsystem_id = "replacement".into();
        assert!(
            scheduler
                .submit_with_policy(
                    "ROUTED",
                    "QBATCH",
                    "CALL PGM(QGPL/TRUE)",
                    context(),
                    50,
                    Some(bad)
                )
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(scheduler.snapshot().unwrap().next_number, 1);
    }

    #[test]
    fn schema_four_migrates_without_inventing_routes_or_changing_history() {
        let (root, mut scheduler) = fixture(1);
        pinned(&mut scheduler);
        submit(&mut scheduler, base());
        let mut old = scheduler.snapshot().unwrap().clone();
        old.version = 4;
        drop(scheduler);
        let path = root.path().join("scheduler/state.json");
        let bytes = serde_json::to_vec(&old).unwrap();
        assert!(
            !String::from_utf8(bytes.clone())
                .unwrap()
                .contains("routing")
        );
        fs::write(&path, bytes).unwrap();
        let recovered = Scheduler::open(&root.path().join("scheduler")).unwrap();
        old.version = super::super::VERSION;
        assert_eq!(recovered.snapshot().unwrap(), &old);
    }

    #[test]
    fn old_schema_cannot_claim_routing_and_corrupt_identity_never_rewrites_state() {
        let (root, mut scheduler) = fixture(1);
        pinned(&mut scheduler);
        let n = submit(
            &mut scheduler,
            capture(&base(), &rule(1, "*ANY"), &binding(), "DATA").unwrap(),
        );
        let good = scheduler.snapshot().unwrap().clone();
        drop(scheduler);
        let path = root.path().join("scheduler/state.json");
        for version in 1..=4 {
            let mut old = good.clone();
            old.version = version;
            let bytes = serde_json::to_vec(&old).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        let mut corrupt = good;
        corrupt
            .jobs
            .get_mut(&n)
            .unwrap()
            .policy
            .as_mut()
            .unwrap()
            .routing
            .as_mut()
            .unwrap()
            .subsystem_id = "replacement".into();
        let bytes = serde_json::to_vec(&corrupt).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(Scheduler::open(&root.path().join("scheduler")).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn dispatch_revalidation_uses_pinned_rule_and_current_authority() {
        let original = rule(20, "DATA");
        let policy = capture(&base(), &original, &binding(), "DATA").unwrap();
        verify_admission(&policy, &original, &binding(), |_| Ok(())).unwrap();
        assert!(
            verify_admission(&policy, &rule(1, "*ANY"), &binding(), |_| panic!(
                "replacement"
            ))
            .is_err()
        );
        let error = verify_admission(&policy, &original, &binding(), |_| {
            Err(invalid("private revoked grant"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "Selected routing rule authority denied");
        assert_eq!(policy.routing.as_ref().unwrap().rule, original.reference);
    }

    #[test]
    fn replaced_rule_class_hash_or_limits_never_pass_dispatch_revalidation() {
        let original = rule(20, "DATA");
        let policy = capture(&base(), &original, &binding(), "DATA").unwrap();
        let mut variants = vec![original.clone(); 5];
        variants[0].reference.id = "replacement".into();
        variants[1].reference.digest = "b".repeat(64);
        variants[2].class.id = "replacement".into();
        variants[3].class.digest = "b".repeat(64);
        variants[4].cpu_seconds = 3;
        for changed in variants {
            assert!(
                verify_admission(&policy, &changed, &binding(), |_| panic!(
                    "changed definition"
                ))
                .is_err()
            );
        }
        assert!(
            verify_admission(&base(), &original, &binding(), |_| panic!("unrouted job")).is_err()
        );
    }
}
