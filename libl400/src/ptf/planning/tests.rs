use super::*;

fn package(id: &str, origin: &str, target: &str) -> PtfPackage {
    PtfPackage {
        id: id.into(),
        name: "Synthetic version scenario, not a trusted package".into(),
        version: target.into(),
        origin_version: origin.into(),
        target_version: target.into(),
        release_date: String::new(),
        description: String::new(),
    }
}
fn advance(scenario: &Scenario, package: &PtfPackage) -> Scenario {
    scenario
        .preview_apply(package)
        .unwrap()
        .project(scenario)
        .unwrap()
}

#[test]
fn review_complete_chain_and_reverse_each_top_level_back_to_declared_base() {
    let base = Scenario::new("0.2.0").unwrap();
    let inputs = [
        package("PTF1", "0.2.0", "0.2.1"),
        package("PTF2", "0.2.1", "0.2.2"),
    ];
    let plan = base.preview_apply_chain(&inputs).unwrap();
    assert_eq!(plan.before(), &base);
    assert_eq!(base.current_version(), "0.2.0");
    assert!(base.levels().is_empty());
    assert_eq!(plan.after().current_version(), "0.2.2");
    assert_eq!(plan.after().revision(), 1);
    assert_eq!(
        plan.changes(),
        &[
            Change::Apply(Level {
                id: "PTF1".into(),
                origin: "0.2.0".into(),
                target: "0.2.1".into()
            }),
            Change::Apply(Level {
                id: "PTF2".into(),
                origin: "0.2.1".into(),
                target: "0.2.2".into()
            }),
        ]
    );
    let applied = plan.project(&base).unwrap();
    let remove = applied.preview_remove("PTF2").unwrap();
    assert_eq!(remove.after().current_version(), "0.2.1");
    assert!(matches!(&remove.changes()[0], Change::Remove(level) if level.id == "PTF2"));
    let previous = remove.project(&applied).unwrap();
    let restored = previous
        .preview_remove("PTF1")
        .unwrap()
        .project(&previous)
        .unwrap();
    assert_eq!(restored.current_version(), base.base_version());
    assert_eq!(restored.base_version(), "0.2.0");
    assert_eq!(restored.revision(), 3);
    assert!(restored.levels().is_empty());
    assert_eq!(applied.levels().len(), 2); // projections never mutate prior values
}

#[test]
fn invalid_middle_edge_duplicate_and_reordered_chain_have_no_partial_projection() {
    let base = Scenario::new("A").unwrap();
    let before = base.clone();
    let first = package("PTF1", "A", "B");
    let second = package("PTF2", "B", "C");
    assert!(
        matches!(base.preview_apply_chain(&[first.clone(), package("PTF3", "X", "C")]),
        Err(PlanError::WrongOrigin { expected, supplied }) if expected == "B" && supplied == "X")
    );
    assert!(
        matches!(base.preview_apply_chain(&[first.clone(), package("PTF1", "B", "C")]),
        Err(PlanError::AlreadyApplied(id)) if id == "PTF1")
    );
    assert!(matches!(
        base.preview_apply_chain(&[second, first]),
        Err(PlanError::WrongOrigin { .. })
    ));
    assert_eq!(base.preview_apply_chain(&[]), Err(PlanError::EmptyChain));
    assert_eq!(base, before);
}

#[test]
fn active_id_cannot_be_rebound_to_a_different_version_edge() {
    let base = Scenario::new("A").unwrap();
    let applied = advance(&base, &package("PTF1", "A", "B"));
    let before = applied.clone();
    for candidate in [package("PTF1", "A", "B"), package("PTF1", "B", "C")] {
        assert_eq!(
            applied.preview_apply(&candidate),
            Err(PlanError::AlreadyApplied("PTF1".into()))
        );
    }
    assert_eq!(applied, before);
}

#[test]
fn cannot_remove_an_earlier_or_unknown_level_under_a_declared_dependent() {
    let base = Scenario::new("A").unwrap();
    assert_eq!(base.preview_remove("PTF1"), Err(PlanError::NotLastApplied));
    let applied = base
        .preview_apply_chain(&[package("PTF1", "A", "B"), package("PTF2", "B", "C")])
        .unwrap()
        .project(&base)
        .unwrap();
    let before = applied.clone();
    for id in ["PTF1", "UNKNOWN"] {
        assert_eq!(applied.preview_remove(id), Err(PlanError::NotLastApplied));
    }
    assert_eq!(applied, before);
}

#[test]
fn stale_review_rejects_changed_chain_even_when_version_or_revision_matches() {
    let base = Scenario::new("A").unwrap();
    let preview = base.preview_apply(&package("PTF1", "A", "B")).unwrap();
    let other_base = Scenario::new("B").unwrap();
    assert_eq!(
        preview.clone().project(&other_base),
        Err(PlanError::StaleScenario)
    );
    let branch1 = advance(&base, &package("PTF1", "A", "B"));
    let branch2 = advance(&base, &package("OTHER", "A", "B"));
    assert_eq!(branch1.current_version(), branch2.current_version());
    assert_eq!(branch1.revision(), branch2.revision());
    let remove = branch1.preview_remove("PTF1").unwrap();
    assert_eq!(remove.project(&branch2), Err(PlanError::StaleScenario));
    assert_eq!(preview.project(&base.clone()).unwrap(), branch1);
}

#[test]
fn apply_then_remove_does_not_make_an_old_review_current_again() {
    let base = Scenario::new("A").unwrap();
    let old_review = base.preview_apply(&package("PTF1", "A", "B")).unwrap();
    let applied = advance(&base, &package("PTF2", "A", "X"));
    let back = applied
        .preview_remove("PTF2")
        .unwrap()
        .project(&applied)
        .unwrap();
    assert_eq!(base.levels(), back.levels());
    assert_eq!(base.current_version(), back.current_version());
    assert_eq!(back.revision(), 2);
    assert_eq!(old_review.project(&back), Err(PlanError::StaleScenario));
}

#[test]
fn token_rules_match_staging_without_trimming_coercion_or_path_interpretation() {
    for invalid in [
        "", ".", "..", "A B", "A/B", "A\\B", " A", "A ", "A\nB", "Ä", "A\0",
    ] {
        assert_eq!(Scenario::new(invalid), Err(PlanError::InvalidToken));
        let base = Scenario::new("A").unwrap();
        assert_eq!(
            base.preview_apply(&package(invalid, "A", "B")),
            Err(PlanError::InvalidToken)
        );
        assert!(base.preview_apply(&package("PTF1", invalid, "B")).is_err());
        assert_eq!(
            base.preview_apply(&package("PTF1", "A", invalid)),
            Err(PlanError::InvalidToken)
        );
        assert_eq!(base.preview_remove(invalid), Err(PlanError::InvalidToken));
    }
    let max = "x".repeat(128);
    let excessive = "x".repeat(129);
    let base = Scenario::new(&max).unwrap();
    assert!(base.preview_apply(&package(&max, &max, "B+._-1")).is_ok());
    assert!(Scenario::new(&excessive).is_err());
    assert!(base.preview_apply(&package(&excessive, &max, "B")).is_err());
    assert!(
        base.preview_apply(&package("PTF1", &max, &excessive))
            .is_err()
    );
}

#[test]
fn missing_origin_inconsistent_alias_and_no_op_are_explicit_rejections() {
    let base = Scenario::new("A").unwrap();
    assert_eq!(
        base.preview_apply(&package("PTF1", "", "B")),
        Err(PlanError::MissingOrigin)
    );
    let mut candidate = package("PTF1", "A", "B");
    candidate.version = "C".into();
    assert_eq!(
        base.preview_apply(&candidate),
        Err(PlanError::InconsistentTarget)
    );
    assert_eq!(
        base.preview_apply(&package("PTF1", "A", "A")),
        Err(PlanError::UnchangedVersion)
    );
    assert!(matches!(
        base.preview_apply(&package("PTF1", "a", "B")),
        Err(PlanError::WrongOrigin { .. })
    ));
}

#[test]
fn opaque_versions_do_not_invent_semver_order_or_certify_downgrade_compatibility() {
    let base = Scenario::new("release-z").unwrap();
    let projected = advance(&base, &package("PTF1", "release-z", "release-a"));
    assert_eq!(projected.current_version(), "release-a");
    let missing_signature = package("UNSIGNED", "release-a", "0.1.0");
    // A version projection carries no signature/payload or authorization verdict.
    assert!(projected.preview_apply(&missing_signature).is_ok());
    // The operational barrier remains unavailable, including after a valid plan.
    assert!(
        super::super::apply_ptf("UNSIGNED", true)
            .unwrap_err()
            .contains("unavailable")
    );
    assert!(
        super::super::rollback_ptf("PTF1", true)
            .unwrap_err()
            .contains("unavailable")
    );
    assert!(
        super::super::check_ptf("UNSIGNED")
            .unwrap_err()
            .contains("unavailable")
    );
}

#[test]
fn long_linear_chain_reverses_in_exact_order_without_losing_prior_states() {
    let base = Scenario::new("v0").unwrap();
    let inputs = (0..32)
        .map(|i| package(&format!("PTF{i}"), &format!("v{i}"), &format!("v{}", i + 1)))
        .collect::<Vec<_>>();
    let mut state = base
        .preview_apply_chain(&inputs)
        .unwrap()
        .project(&base)
        .unwrap();
    for i in (0..32).rev() {
        assert_eq!(state.current_version(), format!("v{}", i + 1));
        state = state
            .preview_remove(&format!("PTF{i}"))
            .unwrap()
            .project(&state)
            .unwrap();
        assert_eq!(state.current_version(), format!("v{i}"));
        assert_eq!(state.levels().len(), i);
    }
    assert!(base.levels().is_empty());
    assert_eq!(state.revision(), 33);
}

#[test]
fn revision_overflow_rejects_both_directions_without_mutating_the_scenario() {
    let base = Scenario::new("A").unwrap();
    let mut state = advance(&base, &package("PTF1", "A", "B"));
    state.revision = u64::MAX;
    let before = state.clone();
    assert_eq!(
        state.preview_apply(&package("PTF2", "B", "C")),
        Err(PlanError::RevisionExhausted)
    );
    assert_eq!(
        state.preview_remove("PTF1"),
        Err(PlanError::RevisionExhausted)
    );
    assert_eq!(state, before);
}
