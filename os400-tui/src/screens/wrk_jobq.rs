//! Queue dispatch controls over the existing authenticated command transport.
//! The model can run against an in-process transport without a service or terminal.
use super::{Screen, ScreenResult, classic};
use crate::{session::SessionContext, style::*};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::{
    scheduler::queue_control::QueueChange,
    service::{JobQueueBudgetView, JobQueueView, Response},
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};

mod budget;

const HELP: &str = "WRKJOBQ JOBQ(name) uses a registered plain queue name (default QBATCH). 2 changes its maximum active jobs; 3 holds new dispatch; 6 releases it. 4 opens its declared class-AS budget (ALL required even for budget query). Enter reviews then confirms a control; F12 cancels or returns; F5 refreshes without retrying a control. Queue USE is required to query, ALL to change. Current running jobs are not stopped. The subsystem also limits dispatch. A replaced queue requires reopening this screen. No local fallback, process control or recovery is performed.";
const PREVIEW_HELP: &str = "Read-only registry snapshot: exact library/name and OBJID, associated subsystem and declared class-AS reservations. This is not live authority, process state, RSS or physical capacity. F5 only redraws the same snapshot; load another snapshot explicitly to observe changes. No command transport, controls, scheduler activation, sidecar migration or job dispatch is available. F1=Help F12=Back F3=Exit.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    View,
    EditMaximum,
    Confirm(QueueChange),
}

struct Model {
    queue: Result<String, String>,
    reviewed_id: Option<String>,
    view: Option<JobQueueView>,
    mode: Mode,
    draft: String,
    replace_draft: bool,
    draft_error: bool,
    status: String,
    help: bool,
    budget: Option<budget::Panel>,
    preview: Option<JobQueueBudgetView>,
}
impl Model {
    fn new(command: Option<&str>) -> Self {
        let queue = (|| {
            let tokens = crate::cl_parser::checked_command(command.unwrap_or("WRKJOBQ"))
                .map_err(|e| e.to_string())?;
            if tokens
                .first()
                .is_none_or(|name| !name.eq_ignore_ascii_case("WRKJOBQ"))
                || tokens.len() > 2
                || tokens[1..]
                    .iter()
                    .any(|s| l400::cl::named_argument(s).ok().flatten().is_none())
            {
                return Err("Usage: WRKJOBQ JOBQ(registered-plain-name)".into());
            }
            let fields =
                l400::cl::parse_fields(&tokens[1..].join(" ")).map_err(|e| e.to_string())?;
            if fields.keys().any(|key| key != "JOBQ") {
                return Err("Unsupported WRKJOBQ parameter".into());
            }
            let queue = fields
                .get("JOBQ")
                .map_or("QBATCH", String::as_str)
                .to_ascii_uppercase();
            l400::object::validate_object_name(&queue).map_err(|e| e.to_string())?;
            Ok(queue)
        })();
        Self {
            queue,
            reviewed_id: None,
            view: None,
            mode: Mode::View,
            draft: String::new(),
            replace_draft: false,
            draft_error: false,
            status: String::new(),
            help: false,
            budget: None,
            preview: None,
        }
    }
    fn refresh(&mut self, send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>) {
        if self.preview.is_some() {
            self.status = "Read-only snapshot retained; no live query or authority check".into();
            return;
        }
        self.budget = None;
        self.view = None;
        self.mode = Mode::View;
        self.draft.clear();
        self.draft_error = false;
        let result = (|| {
            let queue = self.queue.as_ref().map_err(Clone::clone)?;
            let response = send(
                "WRKJOBQ",
                &[format!("JOBQ({})", l400::cl::quote_value(queue))],
            )?;
            let view = JobQueueView::decode(&response, queue).map_err(|e| e.to_string())?;
            if self
                .reviewed_id
                .as_ref()
                .is_some_and(|id| id != &view.object_id)
            {
                return Err(
                    "Queue identity changed; close and reopen before reviewing controls".into(),
                );
            }
            self.reviewed_id = Some(view.object_id.clone());
            self.view = Some(view);
            Ok(())
        })();
        self.status = match result {
            Ok(()) => "Current queue configuration. Controls require JOBQ *ALL.".into(),
            Err(error) => error,
        };
    }
    fn confirm(
        &mut self,
        change: QueueChange,
        send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>,
    ) {
        if self.preview.is_some() {
            self.status = "Read-only registry snapshot; controls unavailable".into();
            return;
        }
        self.mode = Mode::View;
        let Some(view) = self.view.take() else {
            return;
        };
        let mut arguments = vec![
            format!("JOBQ({})", l400::cl::quote_value(&view.queue)),
            format!("OBJID({})", l400::cl::quote_value(&view.object_id)),
        ];
        let command = match change {
            QueueChange::Hold(true) => "HLDJOBQ",
            QueueChange::Hold(false) => "RLSJOBQ",
            QueueChange::MaxActive(maximum) => {
                arguments.push(format!("MAXACT({maximum})"));
                "CHGJOBQ"
            }
        };
        // Consume the review before sending. Neither Enter nor refresh retries it.
        match send(command, &arguments) {
            Ok(response) if response.version != l400::service::PROTOCOL_VERSION => {
                self.status = "Control outcome unknown: unsupported response version. F5 to review; no automatic retry".into();
            }
            Ok(response)
                if response.version == l400::service::PROTOCOL_VERSION && response.succeeded() =>
            {
                self.refresh(send);
                self.status = format!("{} {}; {}", response.code, response.message, self.status);
            }
            Ok(response) => {
                self.status = format!(
                    "{} {}; F5 to review, no automatic retry",
                    response.code, response.message
                )
            }
            Err(error) => {
                self.status =
                    format!("Control outcome unknown: {error}. F5 to review; no automatic retry")
            }
        }
    }
    fn key(
        &mut self,
        key: KeyEvent,
        send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>,
    ) -> bool {
        // Review and confirmation require distinct presses, never a held Enter.
        if key.kind == crossterm::event::KeyEventKind::Release
            || (key.code == KeyCode::Enter && key.kind == crossterm::event::KeyEventKind::Repeat)
        {
            return false;
        }
        if key.code == KeyCode::F(3) {
            self.budget = None;
            self.mode = Mode::View;
            return true;
        }
        if self.preview.is_some() {
            match key.code {
                KeyCode::F(1) => self.help = !self.help,
                KeyCode::F(12) | KeyCode::Esc if self.help => self.help = false,
                KeyCode::F(12) | KeyCode::Esc => return true,
                KeyCode::F(5) => self.refresh(send),
                _ => self.status = "Read-only registry snapshot; no command sent".into(),
            }
            return false;
        }
        if let Some(panel) = self.budget.as_mut() {
            if panel.key(key, send) {
                self.budget = None;
                self.refresh(send);
            }
            return false;
        }
        if key.code == KeyCode::F(1) {
            self.help = !self.help;
            return false;
        }
        if self.help {
            if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
                self.help = false;
            }
            return false;
        }
        if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
            if self.mode == Mode::View {
                return true;
            }
            self.mode = Mode::View;
            self.draft.clear();
            self.status = "Control cancelled; no command sent".into();
            return false;
        }
        if key.code == KeyCode::F(5) {
            self.refresh(send);
            return false;
        }
        match (self.mode, key.code) {
            (Mode::View, KeyCode::Char('4'))
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(view) = &self.view {
                    let mut panel = budget::Panel::new(view);
                    panel.refresh(send);
                    self.budget = Some(panel);
                } else {
                    self.status = "F5 must load a current queue before its budget".into();
                }
            }
            (Mode::Confirm(change), KeyCode::Enter) => self.confirm(change, send),
            (Mode::EditMaximum, KeyCode::Enter) => match self.draft.parse::<u32>() {
                Ok(maximum) if maximum > 0 && !self.draft_error => {
                    self.mode = Mode::Confirm(QueueChange::MaxActive(maximum));
                    self.status = format!(
                        "Change maximum active jobs to {maximum}? Enter confirms, F12 cancels"
                    );
                }
                _ => self.status = "Maximum requires decimal digits 1..4294967295".into(),
            },
            (Mode::EditMaximum, KeyCode::Backspace) => {
                if self.replace_draft {
                    self.draft.clear();
                } else {
                    self.draft.pop();
                }
                self.replace_draft = false;
                self.draft_error = false;
            }
            (Mode::EditMaximum, KeyCode::Char(c))
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if c.is_ascii_digit() && (self.replace_draft || self.draft.len() < 10) {
                    if self.replace_draft {
                        self.draft.clear();
                    }
                    self.replace_draft = false;
                    self.draft_error = false;
                    self.draft.push(c);
                } else {
                    self.draft_error = true;
                    self.status = "Maximum requires decimal digits 1..4294967295".into();
                }
            }
            (Mode::View, KeyCode::Char(c @ ('2' | '3' | '6')))
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                let Some(view) = &self.view else {
                    self.status = "F5 must load a current queue before control".into();
                    return false;
                };
                if c == '2' {
                    self.mode = Mode::EditMaximum;
                    self.draft = view.max_active.to_string();
                    self.replace_draft = true;
                    self.draft_error = false;
                    self.status =
                        "Maximum active jobs: type digits, Enter reviews, F12 cancels".into();
                } else {
                    self.mode = Mode::Confirm(QueueChange::Hold(c == '3'));
                    self.status = format!(
                        "{} new dispatch for {}? Enter confirms, F12 cancels",
                        if c == '3' { "Hold" } else { "Release" },
                        view.queue
                    );
                }
            }
            _ => {}
        }
        false
    }
}

pub struct WrkJobQueue {
    session: Option<SessionContext>,
    model: Model,
}
impl WrkJobQueue {
    pub fn new(command: Option<&str>, session: SessionContext) -> Self {
        let mut model = Model::new(command);
        model.refresh(&mut |command, arguments| session.execute_runtime(command, arguments));
        Self {
            session: Some(session),
            model,
        }
    }
    /// An explicit offline preview, never the live WRKJOBQ command/fallback.
    /// No authenticated session or runtime transport is created/adopted here.
    pub fn from_registry(
        registry: &l400::scheduler::registry::Registry,
        queue: &l400::scheduler::registry::Reference,
    ) -> std::io::Result<Self> {
        let view = JobQueueView::from_registry(registry, queue)?;
        let budget = JobQueueBudgetView::from_registry(registry, queue)?;
        // Exercise the same complete table decoders as the live screen. These
        // projections carry no authority claim and cannot enable its controls.
        let response = |table| Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "offline registry projection".into(),
            session: None,
            tables: vec![table],
        };
        let view = JobQueueView::decode(&response(view.table()?), queue.name.as_str())?;
        let budget = JobQueueBudgetView::decode(
            &response(budget.table()?),
            queue.name.as_str(),
            &queue.object_id,
        )?;
        let mut model = Model::new(None);
        model.queue = Ok(view.queue.clone());
        model.reviewed_id = Some(view.object_id.clone());
        model.view = Some(view);
        model.preview = Some(budget);
        model.status = "Read-only registry snapshot; no live authority or host observations".into();
        Ok(Self {
            session: None,
            model,
        })
    }
}
fn render_model(model: &Model, frame: &mut Frame) {
    if let Some(panel) = &model.budget {
        panel.render(frame);
        return;
    }
    let parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(1),
            Constraint::Length(4),
            Constraint::Length(2),
        ])
        .split(super::screen_area(frame));
    classic::title(
        frame,
        parts[0],
        "WRKJOBQ",
        if model.preview.is_some() {
            "Review Job Queue Snapshot"
        } else {
            "Work with Job Queue Dispatch"
        },
    );
    let content = if model.help {
        if model.preview.is_some() {
            PREVIEW_HELP.into()
        } else {
            HELP.into()
        }
    } else if let (Some(view), Some(budget)) = (&model.view, &model.preview) {
        format!(
            "READ-ONLY REGISTRY SNAPSHOT\nQueue: {} ({})\nSubsystem: {} ({})\nQueue state: {}  Maximum: {}\nSubsystem state: {}  Maximum: {}\nDeclared class-AS cap: {} MiB\nReserved declared AS: {} MiB  Unclassified: {}\nNo live authority/process/physical-memory observation.\nControls and job dispatch are unavailable.",
            view.queue,
            view.object_id,
            view.subsystem,
            view.subsystem_id,
            if view.held { "HELD" } else { "RELEASED" },
            view.max_active,
            if view.subsystem_active {
                "ACTIVE"
            } else {
                "STOPPED"
            },
            view.subsystem_max_active,
            budget
                .declared_as_mb
                .map_or("*NONE".into(), |n| n.to_string()),
            budget.reserved_as_mb,
            budget.unclassified
        )
    } else if let Some(view) = &model.view {
        format!(
            "Queue: {}\nSubsystem: {} ({})\nQueue dispatch: {}\nQueue maximum active jobs: {}\nSubsystem maximum active jobs: {}\n\n2=Change maximum   3=Hold dispatch   4=AS budget   6=Release dispatch\nExisting active jobs keep running. Both limits apply.{}",
            view.queue,
            view.subsystem,
            if view.subsystem_active {
                "ACTIVE"
            } else {
                "STOPPED"
            },
            if view.held { "HELD" } else { "RELEASED" },
            view.max_active,
            view.subsystem_max_active,
            if model.mode == Mode::EditMaximum {
                format!("\nNew maximum: {}", model.draft)
            } else {
                String::new()
            }
        )
    } else {
        "No current queue configuration. F5 refreshes; no local fallback.".into()
    };
    frame.render_widget(
        Paragraph::new(content)
            .style(STYLE_NORMAL)
            .wrap(Wrap { trim: false }),
        parts[1],
    );
    frame.render_widget(
        Paragraph::new(model.status.as_str())
            .style(STYLE_NORMAL)
            .wrap(Wrap { trim: false }),
        parts[2],
    );
    frame.render_widget(
        Paragraph::new(if model.preview.is_some() {
            "F1=Help F5=Redraw snapshot F12=Back F3=Exit"
        } else {
            "Enter=Review/Confirm F1=Help F5=Refresh F12=Cancel/Back F3=Exit"
        })
        .style(STYLE_NORMAL)
        .wrap(Wrap { trim: false }),
        parts[3],
    );
}
impl Screen for WrkJobQueue {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.model.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        vec![if self.model.preview.is_some() {
            PREVIEW_HELP.into()
        } else if self.model.budget.is_some() {
            budget::HELP.into()
        } else {
            HELP.into()
        }]
    }
    fn render(&mut self, frame: &mut Frame) {
        render_model(&self.model, frame);
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        let session = &self.session;
        if self.model.key(key, &mut |command, arguments| {
            session
                .as_ref()
                .ok_or_else(|| "Offline preview has no command transport".to_string())?
                .execute_runtime(command, arguments)
        }) {
            ScreenResult::back()
        } else {
            ScreenResult::none()
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod qualified_preview_tests {
    use super::*;
    use l400::scheduler::registry::{Reference, Registry};
    fn registry() -> Registry {
        let mut r = Registry::default();
        for (lib, n) in [("APPA", 1), ("APPB", 3)] {
            let s = Reference::new(&format!("{lib}/SBS"), &format!("{lib}-sbs")).unwrap();
            r.register_subsystem(&s, n).unwrap();
            r.register_queue(
                &Reference::new(&format!("{lib}/WORK"), &format!("{lib}-queue")).unwrap(),
                &s,
                n,
            )
            .unwrap();
        }
        Registry::read(&r.encode_cold().unwrap()).unwrap()
    }
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    #[test]
    fn actual_registry_preview_renders_exact_names_and_never_obtains_a_command_session() {
        let r = registry();
        let before = r.encode_cold().unwrap();
        for lib in ["APPA", "APPB"] {
            let q = Reference::new(&format!("{lib}/WORK"), &format!("{lib}-queue")).unwrap();
            let mut screen = WrkJobQueue::from_registry(&r, &q).unwrap();
            assert!(screen.session.is_none());
            for (w, h) in [(80, 24), (132, 27)] {
                let mut t =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                t.draw(|f| screen.render(f)).unwrap();
                let text = t
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>();
                for wanted in [
                    "READ-ONLY REGISTRY SNAPSHOT",
                    q.name.as_str(),
                    &q.object_id,
                    &format!("{lib}/SBS"),
                    "Reserved declared AS",
                    "Controls and job dispatch",
                ] {
                    assert!(text.contains(wanted), "missing {wanted}");
                }
            }
            let mut forbidden = |_: &str, _: &[String]| -> Result<Response, String> {
                panic!("preview must not call transport")
            };
            for k in [
                KeyCode::Char('2'),
                KeyCode::Char('3'),
                KeyCode::Char('4'),
                KeyCode::Char('6'),
                KeyCode::Enter,
                KeyCode::F(5),
            ] {
                assert!(!screen.model.key(key(k), &mut forbidden));
                assert_eq!(screen.model.mode, Mode::View);
                assert!(screen.model.budget.is_none());
            }
            screen
                .model
                .confirm(QueueChange::Hold(true), &mut forbidden);
            assert!(screen.model.key(key(KeyCode::F(12)), &mut forbidden));
            assert!(screen.contextual_help()[0].contains("not live authority"));
        }
        assert_eq!(r.encode_cold().unwrap(), before);
        assert!(
            WrkJobQueue::from_registry(&r, &Reference::new("APPA/WORK", "replaced").unwrap())
                .is_err()
        );
    }
    #[test]
    fn legacy_command_controls_still_send_once_and_qualified_command_is_not_silently_enabled() {
        let mut model = Model::new(Some("WRKJOBQ JOBQ(QBATCH)"));
        let mut calls = vec![];
        let mut v = JobQueueView {
            queue: "QBATCH".into(),
            object_id: "q-id".into(),
            subsystem: "QBATCH".into(),
            subsystem_id: "s-id".into(),
            held: false,
            max_active: 1,
            subsystem_active: true,
            subsystem_max_active: 2,
        };
        let mut transport = |cmd: &str, args: &[String]| {
            calls.push((cmd.to_string(), args.to_vec()));
            if cmd == "HLDJOBQ" {
                v.held = true;
                return Ok(Response {
                    version: l400::service::PROTOCOL_VERSION,
                    code: "CPF0000".into(),
                    message: "held fixture".into(),
                    session: None,
                    tables: vec![],
                });
            }
            assert_eq!(cmd, "WRKJOBQ");
            Ok(Response {
                version: l400::service::PROTOCOL_VERSION,
                code: "CPF0000".into(),
                message: "fixture".into(),
                session: None,
                tables: vec![v.table().unwrap()],
            })
        };
        model.refresh(&mut transport);
        model.key(key(KeyCode::Char('3')), &mut transport);
        model.key(key(KeyCode::Enter), &mut transport);
        model.key(key(KeyCode::Enter), &mut transport);
        assert!(model.view.as_ref().unwrap().held);
        assert_eq!(
            calls.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
            ["WRKJOBQ", "HLDJOBQ", "WRKJOBQ"]
        );
        let mut qualified = Model::new(Some("WRKJOBQ JOBQ(APPA/WORK)"));
        assert!(qualified.queue.is_err());
        qualified.refresh(&mut |_, _| {
            panic!("legacy command must still reject qualified request before transport")
        });
    }
}
