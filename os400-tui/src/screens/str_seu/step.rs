//! Synchronous, effect-free execution of a checked scalar source subset.
//! No compiled image, external command, connection or catalog handle is used.
mod c;
mod cl;
mod cobol;
mod control;
mod syntax;
#[cfg(test)]
mod tests;
mod value;

use super::*;
use control::Builder;
use std::collections::BTreeSet;
use value::{Condition, Expr, Kind, Value, Variables};

type Result<T> = std::result::Result<T, String>;
const MAX_STEPS: usize = 10000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Language {
    Cl,
    C,
    Cobol,
}
impl Language {
    fn name(self) -> &'static str {
        match self {
            Self::Cl => "CL",
            Self::C => "C",
            Self::Cobol => "COBOL",
        }
    }
    fn select(source_type: &str) -> Option<Self> {
        match source_type.to_ascii_uppercase().as_str() {
            "CL" | "CLP" | "CLLE" => Some(Self::Cl),
            "C" => Some(Self::C),
            "CBL" | "CBLLE" | "COB" | "COBOL" => Some(Self::Cobol),
            _ => None,
        }
    }
}

enum Action {
    Define(String, Kind, Expr),
    Set(String, Expr),
    Write(Vec<Expr>),
    Branch(Condition, usize),
    Jump(usize),
    Return(Option<Expr>),
}
struct Instruction {
    line: usize,
    action: Action,
}
struct Run {
    language: Language,
    code: Vec<Instruction>,
    pc: usize,
    variables: Variables,
    steps: usize,
    output: String,
}
impl Run {
    fn new(language: Language, lines: &[String]) -> Result<Self> {
        if lines.is_empty()
            || lines.len() > 1024
            || lines
                .iter()
                .any(|line| line.len() > 512 || line.chars().any(|c| c.is_control() && c != '\t'))
            || lines.iter().map(|line| line.len() + 1).sum::<usize>() > 65536
        {
            return Err("Use up to 1024 printable lines, 512 bytes each, 64 KiB total.".into());
        }
        let mut plan = Builder::default();
        match language {
            Language::Cl => cl::prepare(lines, &mut plan)?,
            Language::C => c::prepare(lines, &mut plan)?,
            Language::Cobol => cobol::prepare(lines, &mut plan)?,
        };
        let code = plan.finish()?;
        Ok(Self {
            language,
            code,
            pc: 0,
            variables: Variables::new(),
            steps: 0,
            output: String::new(),
        })
    }
    fn line(&self) -> Option<usize> {
        self.code.get(self.pc).map(|op| op.line)
    }
    fn execute(&mut self) -> Result<()> {
        if self.steps >= MAX_STEPS {
            return Err("10,000 step limit. Check loop conditions.".into());
        }
        let integer = self.language == Language::C;
        let mut next = self.pc + 1;
        self.steps += 1;
        match &self.code[self.pc].action {
            Action::Define(name, kind, init) => {
                let value = kind.coerce(init.eval(&self.variables, integer)?)?;
                self.variables.insert(name.clone(), (*kind, value));
            }
            Action::Set(name, expr) => {
                let value = expr.eval(&self.variables, integer)?;
                let (kind, slot) = self
                    .variables
                    .get_mut(name)
                    .ok_or_else(|| format!("undefined {name}"))?;
                *slot = kind.coerce(value)?;
            }
            Action::Write(parts) => {
                let mut value = String::new();
                for part in parts {
                    value.push_str(&part.eval(&self.variables, integer)?.text());
                    if value.len() > 4096 {
                        return Err("output preview too long".into());
                    }
                }
                self.output = value;
            }
            Action::Branch(test, dest) => {
                if !test.test(&self.variables, integer)? {
                    next = *dest;
                }
            }
            Action::Jump(dest) => next = *dest,
            Action::Return(expr) => {
                if let Some(expr) = expr {
                    self.output = format!("Return {}", expr.eval(&self.variables, integer)?.text());
                }
                next = self.code.len();
            }
        }
        // Compiler-generated control transfers have no separate source stop.
        while let Some(Instruction {
            line: 0,
            action: Action::Jump(target),
        }) = self.code.get(next)
        {
            next = *target;
            self.steps += 1;
            if self.steps > MAX_STEPS {
                return Err("step limit".into());
            }
        }
        self.pc = next;
        Ok(())
    }
}

pub(super) struct Debugger {
    run: Run,
    breakpoints: BTreeSet<usize>,
    cursor: usize,
    showing_variables: bool,
    variable_top: usize,
    paused: bool,
    failure: Option<String>,
    notice: String,
    usable: bool,
}
impl Debugger {
    pub(super) fn accepts(source_type: &str) -> bool {
        Language::select(source_type).is_some()
    }
    pub(super) fn new(lines: &[String], source_type: &str) -> Result<Self> {
        let language = Language::select(source_type).ok_or("Unsupported source type")?;
        let run = Run::new(language, lines)?;
        let cursor = run.line().ok_or("No executable statements")?;
        Ok(Self {
            run,
            cursor,
            breakpoints: BTreeSet::new(),
            showing_variables: false,
            variable_top: 0,
            paused: false,
            failure: None,
            notice: "Local preview. No program calls, messages or external I/O.".into(),
            usable: false,
        })
    }
    fn state(&self) -> &'static str {
        if self.failure.is_some() {
            "Failed"
        } else if self.run.line().is_none() {
            "Completed"
        } else if self.paused {
            "Paused"
        } else {
            "Ready"
        }
    }
    fn advance(&mut self, step: bool) {
        if self.failure.is_some() || self.run.line().is_none() {
            return;
        }
        self.notice.clear();
        let mut skip = self.paused;
        while let Some(line) = self.run.line() {
            self.cursor = line;
            if !step && !skip && self.breakpoints.contains(&line) {
                self.notice =
                    format!("Breakpoint at line {line}. F5 continues, F6 executes one statement.");
                break;
            }
            skip = false;
            if let Err(error) = self.run.execute() {
                self.failure = Some(format!("Line {line}  {error}"));
                break;
            }
            if step {
                self.cursor = self.run.line().unwrap_or(line);
                break;
            }
        }
        self.paused = true;
    }

    pub(super) fn key(&mut self, key: KeyEvent, lines: usize) -> bool {
        use crossterm::event::KeyEventKind;
        if key.kind != KeyEventKind::Press
            || key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL)
        {
            return false;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::F(12) | KeyCode::F(3)) {
            return true;
        }
        if !self.usable {
            return false;
        }
        match key.code {
            KeyCode::F(5) => self.advance(false),
            KeyCode::F(6) => self.advance(true),
            KeyCode::F(9)
                if !self.showing_variables
                    && self.run.line().is_some()
                    && self.failure.is_none() =>
            {
                if !self.run.code.iter().any(|i| i.line == self.cursor) {
                    self.notice = "Select a line with an executable statement.".into();
                } else if self.breakpoints.remove(&self.cursor) {
                    self.notice = "Breakpoint cleared.".into();
                } else {
                    self.breakpoints.insert(self.cursor);
                    self.notice = format!("Breakpoint set at line {}.", self.cursor);
                }
            }
            KeyCode::Tab | KeyCode::BackTab => self.showing_variables = !self.showing_variables,
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Home
            | KeyCode::End => {
                let (position, min, max) = if self.showing_variables {
                    (
                        &mut self.variable_top,
                        0,
                        self.run.variables.len().saturating_sub(1),
                    )
                } else {
                    (&mut self.cursor, 1, lines.max(1))
                };
                *position = match key.code {
                    KeyCode::Up => position.saturating_sub(1),
                    KeyCode::Down => *position + 1,
                    KeyCode::PageUp => position.saturating_sub(10),
                    KeyCode::PageDown => *position + 10,
                    KeyCode::Home => min,
                    _ => max,
                }
                .clamp(min, max);
            }
            _ => {}
        }
        false
    }

    pub(super) fn render(&mut self, frame: &mut Frame, source: &[String]) {
        let area = crate::screens::screen_area(frame);
        // The installed session reserves the last physical row for identity
        // and protection status. Keep that row intact at exactly 80x24.
        self.usable = frame.area().height >= 24 && area.width >= 80 && area.height >= 23;
        if !self.usable {
            frame.render_widget(
                Paragraph::new("Local debugger requires 80x24. F12=Return.").style(STYLE_WARNING),
                area,
            );
            return;
        }
        let code_height = usize::from(area.height) - 6;
        let mut rows = vec![Line::styled(
            format!(
                "Local {} debugger | {} | {} | {} step{}",
                self.run.language.name(),
                self.state(),
                if self.showing_variables {
                    "Variables"
                } else {
                    "Source"
                },
                self.run.steps,
                if self.run.steps == 1 { "" } else { "s" }
            ),
            STYLE_TITLE,
        )];
        if self.showing_variables {
            rows.push(Line::styled(
                "  Variable            Type              Current value",
                STYLE_HELP,
            ));
            for (name, (kind, v)) in self
                .run
                .variables
                .iter()
                .skip(self.variable_top)
                .take(code_height)
            {
                rows.push(Line::from(format!(
                    "  {name:<19} {:<17} [{}]",
                    kind.label(),
                    v.text()
                )));
            }
            if self.run.variables.is_empty() {
                rows.push(Line::from("  Step over a declaration to inspect it."));
            }
        } else {
            rows.push(Line::styled(
                "  > Next   B Breakpoint       Local variables with Tab",
                STYLE_HELP,
            ));
            let offset = self
                .cursor
                .saturating_sub(1 + code_height / 2)
                .min(source.len().saturating_sub(code_height));
            for (i, s) in source.iter().enumerate().skip(offset).take(code_height) {
                let line = i + 1;
                let marker = if self.run.line() == Some(line) {
                    ">"
                } else {
                    " "
                };
                let bp = if self.breakpoints.contains(&line) {
                    "B"
                } else {
                    " "
                };
                let style = if line == self.cursor {
                    STYLE_INPUT_ACTIVE
                } else {
                    STYLE_NORMAL
                };
                rows.push(Line::styled(
                    format!("{marker} {bp} {line:04}  {}", s.replace('\t', "    ")),
                    style,
                ));
            }
        }
        rows.resize(2 + code_height, Line::from(""));
        rows.push(Line::from(format!("  Preview  {}", self.run.output)));
        rows.push(Line::styled(
            self.failure.as_ref().unwrap_or(&self.notice).as_str(),
            STYLE_WARNING,
        ));
        rows.push(Line::from(
            "  Local source only. F12 preserves the original editor buffer.",
        ));
        rows.push(Line::styled(
            "F1=Help  F5=Run  F6=Step  F9=Breakpoint  Tab=View  Up/Down=Move  F12=Return",
            STYLE_HELP,
        ));
        frame.render_widget(Paragraph::new(rows).style(STYLE_NORMAL), area);
    }
}
