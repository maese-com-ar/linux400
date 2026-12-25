use super::*;
use l400::{
    scheduler::{JobContext, JobQueue, QueueBinding, Scheduler, Subsystem},
    service::{PROTOCOL_VERSION, ResultTable},
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn response(code: &str, tables: Vec<ResultTable>) -> Response {
    Response {
        version: PROTOCOL_VERSION,
        code: code.into(),
        message: "queue fixture".into(),
        session: None,
        tables,
    }
}
pub(super) struct Backend {
    pub(super) _root: tempfile::TempDir,
    pub(super) store: Scheduler,
    pub(super) commands: Vec<(String, Vec<String>)>,
}
impl Backend {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut store = Scheduler::open(&root.path().join("scheduler")).unwrap();
        store
            .configure_subsystem(
                "QBATCH",
                Subsystem {
                    active: true,
                    max_active: 2,
                },
            )
            .unwrap();
        store
            .configure_queue(
                "QBATCH",
                JobQueue {
                    subsystem: "QBATCH".into(),
                    held: false,
                    max_active: 1,
                },
            )
            .unwrap();
        store.bind_catalog_subsystem("QBATCH", "s-id").unwrap();
        store
            .bind_catalog_queue(
                "QBATCH",
                QueueBinding {
                    queue: "QBATCH".into(),
                    queue_id: "q-id".into(),
                    subsystem: "QBATCH".into(),
                    subsystem_id: "s-id".into(),
                },
            )
            .unwrap();
        Self {
            _root: root,
            store,
            commands: vec![],
        }
    }
    // Trusted in-process scheduler adapter, not an authenticated service fixture.
    pub(super) fn send(&mut self, command: &str, arguments: &[String]) -> Result<Response, String> {
        self.commands.push((command.into(), arguments.into()));
        let result = (|| -> Result<Response, String> {
            let fields = l400::cl::parse_fields(&arguments.join(" ")).map_err(|e| e.to_string())?;
            if matches!(command, "L400DSPBUD" | "L400CHGBUD") {
                use l400::scheduler::resources::{Budget, Scope};
                if fields.get("SCOPE").map(String::as_str) != Some("*JOBQ") {
                    return Err("Queue budget scope required".into());
                }
                let queue = fields
                    .get("OBJ")
                    .and_then(|v| v.strip_prefix("QSYS/"))
                    .ok_or("QSYS budget object required")?;
                let id = fields.get("OBJID").ok_or("OBJID required")?;
                if self
                    .store
                    .snapshot()
                    .unwrap()
                    .catalog_queues
                    .get(queue)
                    .is_none_or(|b| &b.queue_id != id)
                {
                    return Err("Reviewed budget queue identity changed".into());
                }
                if command == "L400CHGBUD" {
                    if fields.get("CONFIRM").map(String::as_str) != Some("*YES") {
                        return Err("Explicit budget confirmation required".into());
                    }
                    let limit = l400::service::JobQueueBudgetView::parse_limit(
                        fields.get("ASMB").ok_or("ASMB required")?,
                    )
                    .map_err(|e| e.to_string())?;
                    self.store
                        .set_resource_budget(
                            Scope::Queue,
                            queue,
                            limit.map(|n| Budget { declared_as_mb: n }),
                        )
                        .map_err(|e| e.to_string())?;
                }
                let view = l400::service::JobQueueBudgetView::from_snapshot(
                    self.store.snapshot().unwrap(),
                    queue,
                    id,
                )
                .map_err(|e| e.to_string())?;
                return Ok(response("CPF0000", vec![view.table().unwrap()]));
            }
            let queue = fields.get("JOBQ").ok_or("JOBQ required")?;
            if command == "WRKJOBQ" {
                return Ok(response(
                    "CPF0000",
                    vec![
                        JobQueueView::from_snapshot(self.store.snapshot().unwrap(), queue)
                            .unwrap()
                            .table()
                            .unwrap(),
                    ],
                ));
            }
            let change = match command {
                "HLDJOBQ" => QueueChange::Hold(true),
                "RLSJOBQ" => QueueChange::Hold(false),
                "CHGJOBQ" => QueueChange::MaxActive(
                    fields
                        .get("MAXACT")
                        .ok_or("MAXACT required")?
                        .parse()
                        .map_err(|_| "Invalid maximum")?,
                ),
                _ => return Err("Unsupported fixture command".into()),
            };
            self.store
                .change_reviewed_queue(queue, fields.get("OBJID").ok_or("OBJID required")?, change)
                .map_err(|e| e.to_string())?;
            Ok(response("CPF0000", vec![]))
        })();
        Ok(result.unwrap_or_else(|error| Response {
            message: error,
            ..response("CPF0001", vec![])
        }))
    }
    pub(super) fn press(&mut self, model: &mut Model, code: KeyCode) -> bool {
        model.key(key(code), &mut |c, a| self.send(c, a))
    }
    pub(super) fn load(&mut self) -> Model {
        let mut model = Model::new(Some("WRKJOBQ JOBQ(QBATCH)"));
        model.refresh(&mut |c, a| self.send(c, a));
        assert!(model.view.is_some(), "{}", model.status);
        model
    }
}

#[test]
fn held_enter_cannot_turn_review_into_confirmation_without_another_press() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('2'));
    backend.press(&mut model, KeyCode::Char('2'));
    backend.press(&mut model, KeyCode::Enter);
    for kind in [
        crossterm::event::KeyEventKind::Repeat,
        crossterm::event::KeyEventKind::Release,
    ] {
        let mut event = key(KeyCode::Enter);
        event.kind = kind;
        model.key(event, &mut |c, a| backend.send(c, a));
    }
    assert_eq!(backend.commands.len(), 1);
    assert_eq!(
        backend.store.snapshot().unwrap().queues["QBATCH"].max_active,
        1
    );
    assert_eq!(model.mode, Mode::Confirm(QueueChange::MaxActive(2)));
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(
        backend.store.snapshot().unwrap().queues["QBATCH"].max_active,
        2
    );
}

#[test]
fn overlength_maximum_is_not_silently_confirmed_as_its_truncated_prefix() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('2'));
    for c in "10000000000".chars() {
        backend.press(&mut model, KeyCode::Char(c));
    }
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(model.mode, Mode::EditMaximum);
    assert!(model.status.contains("decimal digits"));
    assert_eq!(backend.commands.len(), 1);
    backend.press(&mut model, KeyCode::Backspace);
    backend.press(&mut model, KeyCode::Enter);
    assert!(matches!(model.mode, Mode::Confirm(_)));
}

#[test]
fn opaque_reviewed_identifier_remains_one_keyword_value() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    let opaque = "q'id)(JOBQ(OTHER)";
    model.view.as_mut().unwrap().object_id = opaque.into();
    backend.press(&mut model, KeyCode::Char('3'));
    let mut calls = 0;
    model.key(key(KeyCode::Enter), &mut |command, arguments| {
        calls += 1;
        assert_eq!(command, "HLDJOBQ");
        let fields = l400::cl::parse_fields(&arguments.join(" ")).unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields["JOBQ"], "QBATCH");
        assert_eq!(fields["OBJID"], opaque);
        Ok(response("CPF9802", vec![]))
    });
    assert_eq!(calls, 1);
}

#[test]
fn unsupported_control_response_version_is_uncertain_not_success() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    model.key(key(KeyCode::Enter), &mut |_, _| {
        let mut reply = response("CPF0000", vec![]);
        reply.version += 1;
        Ok(reply)
    });
    assert!(model.status.contains("outcome unknown"));
    assert!(!model.status.contains("CPF0000"));
    assert!(model.view.is_none());
}

#[test]
fn confirmed_operator_flow_changes_real_scheduler_settings_preserving_pending_jobs() {
    let mut backend = Backend::new();
    backend
        .store
        .submit(
            "TEST",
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
        )
        .unwrap();
    let original = backend.store.snapshot().unwrap().clone();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    assert_eq!(backend.commands.len(), 1); // review, no control yet
    backend.press(&mut model, KeyCode::Enter);
    assert!(backend.store.snapshot().unwrap().queues["QBATCH"].held);
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(backend.commands.len(), 3); // no duplicate effect
    backend.press(&mut model, KeyCode::Char('6'));
    backend.press(&mut model, KeyCode::Enter);
    assert!(!backend.store.snapshot().unwrap().queues["QBATCH"].held);
    backend.press(&mut model, KeyCode::Char('2'));
    backend.press(&mut model, KeyCode::Char('2'));
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(
        backend.store.snapshot().unwrap().queues["QBATCH"].max_active,
        1
    );
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(
        backend.store.snapshot().unwrap().queues["QBATCH"].max_active,
        2
    );
    assert_eq!(backend.store.snapshot().unwrap().jobs, original.jobs);
    assert_eq!(
        backend.store.snapshot().unwrap().next_number,
        original.next_number
    );
    assert_eq!(
        backend
            .commands
            .iter()
            .map(|(c, _)| c.as_str())
            .collect::<Vec<_>>(),
        [
            "WRKJOBQ", "HLDJOBQ", "WRKJOBQ", "RLSJOBQ", "WRKJOBQ", "CHGJOBQ", "WRKJOBQ"
        ]
    );
    for (_, arguments) in backend.commands.iter().filter(|(c, _)| c != "WRKJOBQ") {
        let fields = l400::cl::parse_fields(&arguments.join(" ")).unwrap();
        assert_eq!(fields["JOBQ"], "QBATCH");
        assert_eq!(fields["OBJID"], "q-id");
    }
    let saved: l400::scheduler::Snapshot = serde_json::from_slice(
        &std::fs::read(backend._root.path().join("scheduler/state.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(&saved, backend.store.snapshot().unwrap());
}

#[test]
fn invalid_selection_never_queries_or_falls_back_to_local_jobs() {
    for raw in [
        "",
        "WRKJOB",
        "WRKJOBQ QBATCH",
        "WRKJOBQ JOBQ(*ALL)",
        "WRKJOBQ JOBQ(QSYS/QBATCH)",
        "WRKJOBQ JOBQ('')",
        "WRKJOBQ OTHER(QBATCH)",
        "WRKJOBQ JOBQ(QBATCH) JOBQ(OTHER)",
        "WRKJOBQ JOBQ(QBATCH) OBJID(q-id)",
    ] {
        let mut model = Model::new(Some(raw));
        let mut calls = 0;
        model.refresh(&mut |_, _| {
            calls += 1;
            Err("must not send".into())
        });
        assert_eq!(calls, 0, "{raw}");
        assert!(model.view.is_none());
    }
    assert_eq!(Model::new(None).queue.unwrap(), "QBATCH");
    assert_eq!(
        Model::new(Some("wrkjobq jobq(other)")).queue.unwrap(),
        "OTHER"
    );
}

#[test]
fn maximum_editor_bounds_and_cancellation_never_send_a_control() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    for text in ["", "0", "4294967296"] {
        backend.press(&mut model, KeyCode::Char('2'));
        backend.press(&mut model, KeyCode::Backspace);
        for c in text.chars() {
            backend.press(&mut model, KeyCode::Char(c));
        }
        backend.press(&mut model, KeyCode::Enter);
        assert_eq!(model.mode, Mode::EditMaximum);
        assert!(model.status.contains("1..4294967295"));
        backend.press(&mut model, KeyCode::F(12));
        assert_eq!(model.mode, Mode::View);
    }
    backend.press(&mut model, KeyCode::Char('2'));
    backend.press(&mut model, KeyCode::Char('x'));
    assert_eq!(model.draft, "1");
    assert!(model.status.contains("decimal digits"));
    backend.press(&mut model, KeyCode::F(12));
    backend.press(&mut model, KeyCode::Char('2'));
    for c in "4294967295".chars() {
        backend.press(&mut model, KeyCode::Char(c));
    }
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(model.mode, Mode::Confirm(QueueChange::MaxActive(u32::MAX)));
    backend.press(&mut model, KeyCode::F(12));
    assert_eq!(backend.commands.len(), 1);
}

#[test]
fn refresh_help_back_and_cancel_do_not_replay_pending_controls() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    backend.press(&mut model, KeyCode::F(5));
    backend.press(&mut model, KeyCode::Enter);
    backend.press(&mut model, KeyCode::F(1));
    backend.press(&mut model, KeyCode::Char('6'));
    backend.press(&mut model, KeyCode::Enter);
    backend.press(&mut model, KeyCode::F(12));
    backend.press(&mut model, KeyCode::Char('6'));
    backend.press(&mut model, KeyCode::Esc);
    assert!(backend.press(&mut model, KeyCode::F(12)));
    assert!(backend.commands.iter().all(|(c, _)| c == "WRKJOBQ"));
}

#[test]
fn changed_identity_on_refresh_clears_view_without_adopting_replacement() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    let mut replacement = model.view.clone().unwrap();
    replacement.object_id = "replacement-id".into();
    model.refresh(&mut |_, _| Ok(response("CPF0000", vec![replacement.table().unwrap()])));
    assert!(model.view.is_none());
    assert_eq!(model.reviewed_id.as_deref(), Some("q-id"));
    assert!(model.status.contains("identity changed"));
    backend.press(&mut model, KeyCode::Char('3'));
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(backend.commands.len(), 1);
}

#[test]
fn actual_scheduler_rejects_stale_review_without_partial_effects() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    model.view.as_mut().unwrap().object_id = "retired-id".into();
    let file = backend._root.path().join("scheduler/state.json");
    let before = std::fs::read(&file).unwrap();
    backend.press(&mut model, KeyCode::Char('3'));
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(model.status.starts_with("CPF0001"));
    assert!(model.view.is_none());
    backend.press(&mut model, KeyCode::Enter);
    assert_eq!(backend.commands.len(), 2); // query + one rejected control
}

#[test]
fn transport_uncertainty_consumes_review_without_automatic_retry() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    let mut sent = Vec::new();
    let mut send = |command: &str, _: &[String]| {
        sent.push(command.to_owned());
        Err("disconnected".into())
    };
    model.key(key(KeyCode::Enter), &mut send);
    assert!(model.status.contains("outcome unknown"));
    assert!(model.view.is_none());
    model.key(key(KeyCode::Enter), &mut send);
    model.key(key(KeyCode::Char('3')), &mut send);
    model.key(key(KeyCode::Enter), &mut send);
    model.key(key(KeyCode::F(5)), &mut send);
    assert_eq!(sent, ["HLDJOBQ", "WRKJOBQ"]);
}

#[test]
fn command_failure_and_invalid_query_remove_cached_configuration() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    model.key(key(KeyCode::Enter), &mut |_, _| {
        Ok(response("CPF9802", vec![]))
    });
    assert!(model.view.is_none());
    assert!(model.status.starts_with("CPF9802"));
    model.refresh(&mut |_, _| Ok(response("CPF0000", vec![])));
    assert!(model.view.is_none());
    assert!(model.status.contains("table"));
}

#[test]
fn confirmed_change_with_failed_readback_reports_both_without_resending() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('3'));
    let mut commands = Vec::new();
    model.key(key(KeyCode::Enter), &mut |command, _| {
        commands.push(command.to_string());
        if command == "HLDJOBQ" {
            Ok(response("CPF0000", vec![]))
        } else {
            Err("read unavailable".into())
        }
    });
    assert_eq!(commands, ["HLDJOBQ", "WRKJOBQ"]);
    assert!(model.status.contains("CPF0000") && model.status.contains("read unavailable"));
    assert!(model.view.is_none());
}

#[test]
fn queue_panel_and_editor_render_in_process_at_supported_and_small_sizes() {
    let mut backend = Backend::new();
    let mut model = backend.load();
    backend.press(&mut model, KeyCode::Char('2'));
    for (width, height) in [(80, 24), (132, 27), (40, 12)] {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render_model(&model, frame)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains("WRKJOBQ"));
        if width >= 80 {
            assert!(text.contains("New maximum: 1"));
            assert!(text.contains("Queue: QBATCH"));
        }
        model.help = true;
        terminal.draw(|frame| render_model(&model, frame)).unwrap();
        model.help = false;
    }
}
