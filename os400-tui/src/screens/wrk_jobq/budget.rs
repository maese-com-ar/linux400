//! JOBQ budget editor over existing commands, isolated from process control.
use crate::{
    screens::{classic, screen_area},
    style::*,
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400::service::{JobQueueBudgetView, JobQueueView, PROTOCOL_VERSION, Response};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};

pub(super) const HELP: &str = "This JOBQ budget limits admission by the sum of declared class address-space caps. It is not RSS, CPU quota or physical memory. Existing/uncertain attempts retain reservations. 2 edits 64..1048576 MiB or *NONE (remove the budget). Enter reviews, then a distinct Enter confirms. Query and change require the existing JOBQ ALL authority. Active jobs are not stopped. The captured queue identity is retained. F5 discards a draft and queries; it never repeats a change. F12 cancels/back; F3 exits WRKJOBQ. Profile/SBS budget editors and physical memory pools are outside this panel.";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    View,
    Edit,
    Confirm(Option<u64>),
}
pub(super) struct Panel {
    queue: String,
    object_id: String,
    view: Option<JobQueueBudgetView>,
    mode: Mode,
    draft: String,
    replace: bool,
    draft_error: bool,
    status: String,
    help: bool,
}
impl Panel {
    pub(super) fn new(target: &JobQueueView) -> Self {
        Self {
            queue: target.queue.clone(),
            object_id: target.object_id.clone(),
            view: None,
            mode: Mode::View,
            draft: String::new(),
            replace: false,
            draft_error: false,
            status: String::new(),
            help: false,
        }
    }
    fn arguments(&self) -> Vec<String> {
        vec![
            "SCOPE(*JOBQ)".into(),
            format!(
                "OBJ({})",
                l400::cl::quote_value(&format!("QSYS/{}", self.queue))
            ),
            format!("OBJID({})", l400::cl::quote_value(&self.object_id)),
        ]
    }
    pub(super) fn refresh(
        &mut self,
        send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>,
    ) {
        self.view = None;
        self.mode = Mode::View;
        self.draft.clear();
        self.draft_error = false;
        let result = send("L400DSPBUD", &self.arguments()).and_then(|r| {
            JobQueueBudgetView::decode(&r, &self.queue, &self.object_id).map_err(|e| e.to_string())
        });
        match result {
            Ok(view) => {
                self.view = Some(view);
                self.status="Declared class AS reservations, not measured physical memory. 2 changes the budget.".into();
            }
            Err(e) => self.status = e,
        }
    }
    fn confirm(
        &mut self,
        limit: Option<u64>,
        send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>,
    ) {
        self.mode = Mode::View;
        if self.view.take().is_none() {
            return;
        }
        let mut args = self.arguments();
        args.push(format!(
            "ASMB({})",
            limit.map_or("*NONE".into(), |n| n.to_string())
        ));
        args.push("CONFIRM(*YES)".into());
        // Consume the reviewed state before transport, including an unknown outcome.
        match send("L400CHGBUD", &args) {
            Ok(r) if r.version == PROTOCOL_VERSION && r.succeeded() => {
                self.refresh(send);
                self.status = format!("{} {}; {}", r.code, r.message, self.status);
            }
            Ok(r) if r.version != PROTOCOL_VERSION => self.status =
                "Budget change outcome unknown: response version differs. F5 to query; no retry."
                    .into(),
            Ok(r) => {
                self.status = format!("{} {}; F5 to query, no automatic retry", r.code, r.message)
            }
            Err(e) => {
                self.status =
                    format!("Budget change outcome unknown: {e}; F5 to query, no automatic retry")
            }
        }
    }
    pub(super) fn key(
        &mut self,
        key: KeyEvent,
        send: &mut impl FnMut(&str, &[String]) -> Result<Response, String>,
    ) -> bool {
        if key.kind == KeyEventKind::Release
            || (key.code == KeyCode::Enter && key.kind == KeyEventKind::Repeat)
        {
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
            self.status = "Budget change cancelled; no command sent".into();
            return false;
        }
        if key.code == KeyCode::F(5) {
            self.refresh(send);
            return false;
        }
        match (self.mode, key.code) {
            (Mode::View, KeyCode::Char('2')) => {
                if let Some(v) = &self.view {
                    self.draft = v.declared_as_mb.map_or("*NONE".into(), |n| n.to_string());
                    self.replace = true;
                    self.draft_error = false;
                    self.mode = Mode::Edit;
                    self.status =
                        "Budget MiB (64..1048576) or *NONE; Enter reviews, F12 cancels".into();
                } else {
                    self.status = "F5 must load a current budget before editing".into();
                }
            }
            (Mode::Edit, KeyCode::Enter) => match JobQueueBudgetView::parse_limit(&self.draft) {
                Ok(limit) if !self.draft_error => {
                    self.mode = Mode::Confirm(limit);
                    self.status = format!(
                        "Set {} declared AS budget to {}? Enter confirms; F12 cancels. Active jobs continue.",
                        self.queue,
                        limit.map_or("*NONE".into(), |n| n.to_string())
                    );
                }
                _ => {
                    self.status =
                        "ASMB requires decimal 64..1048576 or *NONE; input was not truncated".into()
                }
            },
            (Mode::Confirm(limit), KeyCode::Enter) => self.confirm(limit, send),
            (Mode::Edit, KeyCode::Backspace) => {
                if self.replace {
                    self.draft.clear();
                } else {
                    self.draft.pop();
                }
                self.replace = false;
                self.draft_error = false;
            }
            (Mode::Edit, KeyCode::Char(c))
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if c.is_ascii()
                    && (c.is_ascii_alphanumeric() || c == '*')
                    && (self.replace || self.draft.len() < 7)
                {
                    if self.replace {
                        self.draft.clear();
                    }
                    self.replace = false;
                    self.draft.push(c.to_ascii_uppercase());
                } else {
                    self.draft_error = true;
                    self.status =
                        "Invalid or overlong budget input; it cannot be confirmed truncated".into();
                }
            }
            _ => {}
        }
        false
    }
    pub(super) fn render(&self, frame: &mut Frame) {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(1),
                Constraint::Length(4),
                Constraint::Length(2),
            ])
            .split(screen_area(frame));
        classic::title(frame, parts[0], "WRKJOBQ", "Declared Address-Space Budget");
        let text = if self.help {
            HELP.into()
        } else if let Some(v) = &self.view {
            format!(
                "Queue: {}\nDeclared AS budget MiB: {}\nReserved class caps MiB: {}\nUnclassified attempts: {}\n\n2=Change declared budget\nNot measured memory. No running job is stopped.{}",
                v.queue,
                v.declared_as_mb.map_or("*NONE".into(), |n| n.to_string()),
                v.reserved_as_mb,
                v.unclassified,
                if self.mode == Mode::Edit {
                    format!("\nNew budget: {}", self.draft)
                } else {
                    String::new()
                }
            )
        } else {
            "No current budget. F5 queries; no local fallback or automatic change retry.".into()
        };
        for (area, text) in [
            (parts[1], text.as_str()),
            (parts[2], self.status.as_str()),
            (
                parts[3],
                "Enter=Review/Confirm F1=Help F5=Query F12=Cancel/Back F3=Exit",
            ),
        ] {
            frame.render_widget(
                Paragraph::new(text)
                    .style(STYLE_NORMAL)
                    .wrap(Wrap { trim: false }),
                area,
            );
        }
    }
}

#[cfg(test)]
mod tests;
