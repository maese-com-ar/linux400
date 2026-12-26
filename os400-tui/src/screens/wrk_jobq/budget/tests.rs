use super::super::{Mode as QueueMode, Model, render_model, tests::Backend};
use super::*;
use l400::scheduler::{
    DefinitionRef, ExecutionPolicy, JobContext,
    resources::{Budget, Scope},
};
fn status(code: &str, message: &str) -> Response {
    Response {
        version: PROTOCOL_VERSION,
        code: code.into(),
        message: message.into(),
        session: None,
        tables: vec![],
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn open(b: &mut Backend) -> Model {
    let mut m = b.load();
    b.press(&mut m, KeyCode::Char('4'));
    assert!(m.budget.as_ref().unwrap().view.is_some());
    m
}
fn draft(b: &mut Backend, m: &mut Model, text: &str) {
    b.press(m, KeyCode::Char('2'));
    for c in text.chars() {
        b.press(m, KeyCode::Char(c));
    }
    b.press(m, KeyCode::Enter);
}
fn changes(b: &Backend) -> usize {
    b.commands.iter().filter(|(c, _)| c == "L400CHGBUD").count()
}
fn policy() -> ExecutionPolicy {
    let r = DefinitionRef {
        spec: "QGPL/BOUND".into(),
        id: "fixture-definition".into(),
        digest: "a".repeat(64),
    };
    ExecutionPolicy {
        jobd: r.clone(),
        class: r,
        cpu_seconds: 1,
        memory_mb: 64,
        elapsed_seconds: 5,
        run_priority: None,
        aging_step: None,
        routing: None,
    }
}
#[test]
fn confirmed_panel_change_updates_real_budget_and_scheduler_admission() {
    let mut b = Backend::new();
    b.store
        .change_reviewed_queue(
            "QBATCH",
            "q-id",
            l400::scheduler::queue_control::QueueChange::MaxActive(2),
        )
        .unwrap();
    b.store
        .set_resource_budget(Scope::Queue, "QBATCH", Some(Budget { declared_as_mb: 64 }))
        .unwrap();
    for n in ["FIRST", "SECOND"] {
        b.store
            .submit_with_policy(
                n,
                "QBATCH",
                "WRKSYSSTS",
                JobContext {
                    uid: 1001,
                    gid: 1001,
                    supplementary_gids: vec![],
                    profile: "TEST".into(),
                    current_library: "QGPL".into(),
                    library_list: vec!["QGPL".into(), "QSYS".into()],
                },
                50,
                Some(policy()),
            )
            .unwrap();
    }
    assert!(b.store.claim_next().unwrap().is_some());
    assert!(b.store.claim_next().unwrap().is_none());
    let before = b.store.snapshot().unwrap().clone();
    let mut m = open(&mut b);
    assert_eq!(
        m.budget
            .as_ref()
            .unwrap()
            .view
            .as_ref()
            .unwrap()
            .reserved_as_mb,
        64
    );
    draft(&mut b, &mut m, "128");
    assert_eq!(changes(&b), 0);
    b.press(&mut m, KeyCode::Enter);
    assert_eq!(changes(&b), 1);
    assert_eq!(b.store.snapshot().unwrap().jobs, before.jobs);
    assert_eq!(b.store.snapshot().unwrap().next_number, before.next_number);
    assert_eq!(
        m.budget
            .as_ref()
            .unwrap()
            .view
            .as_ref()
            .unwrap()
            .declared_as_mb,
        Some(128)
    );
    assert!(b.store.claim_next().unwrap().is_some()); // Durable admission only; no executor/process.
    let stored: l400::scheduler::Snapshot = serde_json::from_slice(
        &std::fs::read(b._root.path().join("scheduler/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(&stored, b.store.snapshot().unwrap());
}
#[test]
fn remove_budget_preserves_queue_controls_jobs_and_requires_distinct_confirmation() {
    let mut b = Backend::new();
    b.store
        .set_resource_budget(
            Scope::Queue,
            "QBATCH",
            Some(Budget {
                declared_as_mb: 128,
            }),
        )
        .unwrap();
    b.store
        .submit_with_policy(
            "RESERVED",
            "QBATCH",
            "WRKSYSSTS",
            JobContext {
                uid: 1001,
                gid: 1001,
                supplementary_gids: vec![],
                profile: "TEST".into(),
                current_library: "QGPL".into(),
                library_list: vec!["QGPL".into(), "QSYS".into()],
            },
            50,
            Some(policy()),
        )
        .unwrap();
    assert!(b.store.claim_next().unwrap().is_some());
    let before = b.store.snapshot().unwrap().clone();
    let mut m = open(&mut b);
    draft(&mut b, &mut m, "*none");
    for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
        let mut event = key(KeyCode::Enter);
        event.kind = kind;
        m.key(event, &mut |c, a| b.send(c, a));
    }
    assert_eq!(changes(&b), 0);
    b.press(&mut m, KeyCode::Enter);
    b.press(&mut m, KeyCode::Enter);
    assert_eq!(changes(&b), 1);
    let after = b.store.snapshot().unwrap();
    assert!(!after.resources.queues.contains_key("QBATCH"));
    assert_eq!(after.jobs, before.jobs);
    assert_eq!(after.queues, before.queues);
    assert_eq!(
        m.budget
            .as_ref()
            .unwrap()
            .view
            .as_ref()
            .unwrap()
            .reserved_as_mb,
        64
    );
}

#[test]
fn backend_rejects_a_budget_below_reservations_without_changing_snapshot() {
    let mut b = Backend::new();
    b.store
        .set_resource_budget(
            Scope::Queue,
            "QBATCH",
            Some(Budget {
                declared_as_mb: 256,
            }),
        )
        .unwrap();
    let mut p = policy();
    p.memory_mb = 128;
    b.store
        .submit_with_policy(
            "RESERVED",
            "QBATCH",
            "WRKSYSSTS",
            JobContext {
                uid: 1001,
                gid: 1001,
                supplementary_gids: vec![],
                profile: "TEST".into(),
                current_library: "QGPL".into(),
                library_list: vec!["QGPL".into(), "QSYS".into()],
            },
            50,
            Some(p),
        )
        .unwrap();
    assert!(b.store.claim_next().unwrap().is_some());
    let before = b.store.snapshot().unwrap().clone();
    let mut m = open(&mut b);
    draft(&mut b, &mut m, "64");
    b.press(&mut m, KeyCode::Enter);
    assert_eq!(changes(&b), 1);
    assert_eq!(&before, b.store.snapshot().unwrap());
    assert!(m.budget.as_ref().unwrap().status.contains("CPF0001"));
    assert!(m.budget.as_ref().unwrap().view.is_none());
    b.press(&mut m, KeyCode::Enter);
    assert_eq!(changes(&b), 1);
    b.press(&mut m, KeyCode::F(5));
    let v = m.budget.as_ref().unwrap().view.as_ref().unwrap();
    assert_eq!((v.declared_as_mb, v.reserved_as_mb), (Some(256), 128));
}
#[test]
fn invalid_or_overlong_input_never_confirms_a_truncated_limit() {
    for text in ["0", "63", "1048577", "10485760", "64X", "+64", "064"] {
        let mut b = Backend::new();
        let mut m = open(&mut b);
        draft(&mut b, &mut m, text);
        b.press(&mut m, KeyCode::Enter);
        assert_eq!(changes(&b), 0, "{text}");
        assert_eq!(m.budget.as_ref().unwrap().mode, Mode::Edit);
    }
}
#[test]
fn cancellation_refresh_and_back_do_not_send_a_change() {
    let mut b = Backend::new();
    let mut m = open(&mut b);
    draft(&mut b, &mut m, "128");
    b.press(&mut m, KeyCode::F(12));
    assert!(m.budget.is_some());
    b.press(&mut m, KeyCode::Char('2'));
    b.press(&mut m, KeyCode::F(5));
    assert_eq!(m.budget.as_ref().unwrap().mode, Mode::View);
    b.press(&mut m, KeyCode::F(12));
    assert!(m.budget.is_none());
    assert_eq!(m.mode, QueueMode::View);
    assert!(m.view.is_some());
    assert_eq!(changes(&b), 0);
}
#[test]
fn uncertain_control_clears_review_and_query_never_replays_it() {
    let mut b = Backend::new();
    let mut m = open(&mut b);
    draft(&mut b, &mut m, "128");
    let mut controls = 0;
    m.key(key(KeyCode::Enter), &mut |c, _| {
        assert_eq!(c, "L400CHGBUD");
        controls += 1;
        Err("disconnected fixture".into())
    });
    let p = m.budget.as_ref().unwrap();
    assert!(p.view.is_none());
    assert!(p.status.contains("outcome unknown"));
    m.key(key(KeyCode::Enter), &mut |_, _| panic!("no replay"));
    assert_eq!(controls, 1);
    b.press(&mut m, KeyCode::F(5));
    assert!(m.budget.as_ref().unwrap().view.is_some());
    assert_eq!(changes(&b), 0);
}
#[test]
fn stale_identity_and_malformed_or_unauthorized_query_cannot_enable_editing() {
    let mut b = Backend::new();
    let mut m = b.load();
    m.key(key(KeyCode::Char('4')), &mut |_, _| {
        Ok(status("CPF0001", "not authorized fixture"))
    });
    assert!(m.budget.as_ref().unwrap().view.is_none());
    b.press(&mut m, KeyCode::Char('2'));
    assert_eq!(m.budget.as_ref().unwrap().mode, Mode::View);
    let p = m.budget.as_mut().unwrap();
    p.refresh(&mut |_, _| Ok(status("CPF0000", "missing table")));
    assert!(p.view.is_none());
    let mut replacement = JobQueueBudgetView {
        queue: "QBATCH".into(),
        object_id: "replacement".into(),
        declared_as_mb: Some(128),
        reserved_as_mb: 0,
        unclassified: 0,
    };
    p.refresh(&mut |_, _| {
        Ok(Response {
            tables: vec![replacement.table().unwrap()],
            ..status("CPF0000", "fixture")
        })
    });
    assert!(p.view.is_none());
    assert_eq!(p.object_id, "q-id");
    replacement.object_id = "q-id".into();
    p.refresh(&mut |_, _| {
        Ok(Response {
            tables: vec![replacement.table().unwrap()],
            ..status("CPF0000", "fixture")
        })
    });
    assert!(p.view.is_some());
}
#[test]
fn confirmed_change_with_failed_followup_keeps_acknowledgement_and_does_not_replay() {
    let mut b = Backend::new();
    let mut m = open(&mut b);
    draft(&mut b, &mut m, "128");
    let mut controls = 0;
    m.key(key(KeyCode::Enter), &mut |c, a| {
        if c == "L400CHGBUD" {
            controls += 1;
            b.send(c, a)
        } else {
            Err("read unavailable fixture".into())
        }
    });
    let p = m.budget.as_ref().unwrap();
    assert!(p.view.is_none());
    assert!(p.status.contains("CPF0000") && p.status.contains("read unavailable"));
    m.key(key(KeyCode::Enter), &mut |_, _| panic!("no replay"));
    assert_eq!(controls, 1);
}
#[test]
fn panel_renders_actual_reservations_and_help_at_small_and_normal_sizes() {
    for (width, height) in [(80, 24), (132, 27), (40, 12)] {
        let mut b = Backend::new();
        let mut m = open(&mut b);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| render_model(&m, f)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(text.contains("WRKJOBQ"));
        if height >= 24 {
            assert!(text.contains("Declared AS budget MiB"));
            assert!(text.contains("Reserved class caps MiB"));
        }
        b.press(&mut m, KeyCode::F(1));
        terminal.draw(|f| render_model(&m, f)).unwrap();
    }
}
