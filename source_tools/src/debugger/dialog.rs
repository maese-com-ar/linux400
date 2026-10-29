//! One synchronous, caller-driven dialog for the existing pure source debugger.
//! No terminal access, threads, files, runtime, SQL dispatcher or record session.
use super::{Action, Command, Debugger, Options, Profile, Status, View, source_buffer};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};
use std::collections::BTreeMap;

pub struct Request {
    lines: Vec<String>,
}
impl Request {
    /// Capture a bounded unsaved buffer, never a path or catalog/program identity.
    pub fn new(lines: &[String], source_type: &str) -> Result<Self, String> {
        source_buffer(lines, source_type)?;
        if lines.iter().any(|line| line.contains('\0')) {
            return Err("Local debugger source contains NUL".into());
        }
        Ok(Self {
            lines: lines.into(),
        })
    }
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Cancelled,
    Completed,
    Stopped,
    Failed(String),
}
impl Outcome {
    pub fn message(&self) -> String {
        match self {
            Self::Cancelled => "Local RPG debugger cancelled before execution.".into(),
            Self::Completed => "Local RPG debugger completed. Source unchanged.".into(),
            Self::Stopped => "Local RPG debugger stopped. Source unchanged.".into(),
            Self::Failed(message) => format!("Local RPG debugger failed: {message}"),
        }
    }
}
/// The caller paints this panel and returns one normalized key, EOF or UI error.
/// Inspection/help never executes another instruction or reruns the interpreter.
pub enum Panel<'a> {
    Format { notice: &'a str },
    Debugger(&'a mut View),
    Help(&'a [String]),
}
const SETUP_HELP: &[&str] = &[
    "Local RPG interpreter over an immutable copy of the current SEU buffer.",
    "Choose F9=FREE or F10=COLUMN explicitly; this does not start execution.",
    "Use declaration initializers; this dialog supplies no external input values.",
    "Configure breakpoints in the source view, then F5 starts one invocation.",
    "No save, native program, installed CALL, SQL/file I/O or runtime service.",
    "F12 before starting returns without running; F12 paused stops cooperatively.",
    "Completed/stopped/failed invocations cannot be resumed or replayed.",
    "F12/Enter=Return from help.",
];
fn accepted(key: KeyEvent) -> bool {
    key.kind != KeyEventKind::Release
        && !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}
fn help(
    lines: &[String],
    ui: &mut impl FnMut(Panel<'_>) -> Result<Option<KeyEvent>, String>,
) -> Result<bool, String> {
    loop {
        let Some(key) = ui(Panel::Help(lines))? else {
            return Ok(false);
        };
        if accepted(key)
            && matches!(
                key.code,
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc | KeyCode::Enter
            )
        {
            return Ok(true);
        }
    }
}
fn action(
    view: &mut View,
    ui: &mut impl FnMut(Panel<'_>) -> Result<Option<KeyEvent>, String>,
) -> Result<Option<Action>, String> {
    loop {
        let Some(key) = ui(Panel::Debugger(view))? else {
            return Ok(None);
        };
        if !accepted(key) {
            continue;
        }
        if key.code == KeyCode::F(1) {
            if !help(&view.help(), ui)? {
                return Ok(None);
            }
            continue;
        }
        return Ok(Some(view.handle(key)));
    }
}
/// Drive exactly one pure interpreter invocation. `None` is EOF, never Continue.
/// While paused, EOF/UI failure stops that invocation; UI failures remain errors.
/// No SQL/record adapters or installed runtime are selected by the source type.
pub fn run(
    request: Request,
    mut ui: impl FnMut(Panel<'_>) -> Result<Option<KeyEvent>, String>,
) -> Result<Outcome, String> {
    let mut notice = String::new();
    let mut debugger = loop {
        let Some(key) = ui(Panel::Format { notice: &notice })? else {
            return Ok(Outcome::Cancelled);
        };
        if !accepted(key) {
            continue;
        }
        let profile = match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return Ok(Outcome::Cancelled),
            KeyCode::F(1) => {
                let lines = SETUP_HELP.iter().map(|s| (*s).into()).collect::<Vec<_>>();
                if !help(&lines, &mut ui)? {
                    return Ok(Outcome::Cancelled);
                }
                continue;
            }
            KeyCode::F(9) => Profile::Free,
            KeyCode::F(10) => Profile::Column,
            _ => continue,
        };
        match Debugger::new(&request.lines, "RPGLE", profile, Options::default()) {
            Ok(debugger) => break debugger,
            Err(error) => notice = error,
        }
    };
    let mut outcome = Outcome::Cancelled;
    loop {
        match action(debugger.view_mut(), &mut ui)? {
            None | Some(Action::Close) => return Ok(outcome),
            Some(Action::Start) => {
                let mut ui_error = None;
                let mut eof = false;
                let report = debugger.run(&request.lines, &BTreeMap::new(), |view| {
                    loop {
                        match action(view, &mut ui) {
                            Ok(Some(Action::Command(command))) => return command,
                            Ok(None) => {
                                eof = true;
                                return Command::Stop;
                            }
                            Err(error) => {
                                ui_error = Some(error);
                                return Command::Stop;
                            }
                            Ok(Some(Action::Close)) => return Command::Stop,
                            Ok(_) => {}
                        }
                    }
                });
                outcome = match report {
                    Ok(report) => match report.status {
                        Status::Completed => Outcome::Completed,
                        Status::Stopped => Outcome::Stopped,
                        Status::Failed(error) => Outcome::Failed(error.to_string()),
                    },
                    Err(error) => Outcome::Failed(error.to_string()),
                };
                if let Some(error) = ui_error {
                    return Err(format!(
                        "Local RPG debugger stopped after UI error: {error}"
                    ));
                }
                if eof {
                    return Ok(outcome);
                }
            }
            Some(Action::None | Action::Command(_)) => {}
        }
    }
}
impl Widget for Panel<'_> {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        let area = area.intersection(buffer.area);
        if area.is_empty() {
            return;
        }
        let (title, lines) = match self {
            Self::Debugger(view) => {
                view.render(area, buffer);
                return;
            }
            Self::Format { notice } => (
                "SEU - Local RPG source debugger",
                vec![
                    "Choose the pure source format; source is not saved or run yet.".into(),
                    "F9=FREE   F10=COLUMN   F1=Help   F12=Return".into(),
                    "Declaration initializers only; no external inputs.".into(),
                    "No installed program, SQL/file I/O or runtime service.".into(),
                    notice.into(),
                ],
            ),
            Self::Help(lines) => ("Local RPG debugger - Help", lines.to_vec()),
        };
        let style = Style::default().fg(Color::Green).bg(Color::Black);
        buffer.set_style(area, style);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                buffer[(x, y)].set_symbol(" ");
            }
        }
        for (row, line) in std::iter::once(title.to_string()).chain(lines).enumerate() {
            if row >= usize::from(area.height) || area.width < 2 {
                break;
            }
            let text = line
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>();
            buffer.set_stringn(
                area.x + 1,
                area.y + row as u16,
                text,
                usize::from(area.width - 2),
                style,
            );
        }
    }
}
