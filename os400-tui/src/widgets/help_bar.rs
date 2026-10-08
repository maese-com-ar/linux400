use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Widget},
};
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use crate::style::*;
use crate::widgets::{ellipsize, sanitize_runtime_message};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpAction {
    pub key: &'static str,
    pub label: &'static str,
}

impl HelpAction {
    pub const fn new(key: &'static str, label: &'static str) -> Self {
        Self { key, label }
    }
}

pub struct HelpBar {
    command: Option<String>,
    actions: Vec<HelpAction>,
}

impl HelpBar {
    pub fn new() -> Self {
        Self {
            command: None,
            actions: Vec::new(),
        }
    }

    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn actions(mut self, actions: impl Into<Vec<HelpAction>>) -> Self {
        self.actions = actions.into();
        self
    }

    pub fn render(self, frame: &mut Frame, area: Rect) {
        frame.render_widget(
            Paragraph::new(self.line_string())
                .style(STYLE_HELP)
                .wrap(ratatui::widgets::Wrap { trim: true }),
            area,
        );
    }

    fn line_string(&self) -> String {
        let mut text = String::new();
        for action in &self.actions {
            text.push_str(&format!("{}={}   ", action.key, action.label));
        }

        if self.actions.is_empty()
            && let Some(command) = self.command.as_deref()
            && let Some(metadata) = l400::command_metadata(command)
        {
            text.push_str(&format!("{}: {}", metadata.name, metadata.text));
        }

        text
    }
}

impl Default for HelpBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for HelpBar {
    fn render(self, area: Rect, buf: &mut ratatui::buffer::Buffer) {
        Paragraph::new(self.line_string())
            .style(STYLE_HELP)
            .wrap(ratatui::widgets::Wrap { trim: true })
            .render(area, buf);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CpfMessage {
    pub id: String,
    pub text: String,
    pub error: bool,
}

impl CpfMessage {
    pub fn info(id: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let id = id.into();
        log_cpf_once(&id, &text);
        Self {
            id,
            text,
            error: false,
        }
    }

    pub fn error(id: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let id = id.into();
        log_cpf_once(&id, &text);
        Self {
            id,
            text,
            error: true,
        }
    }

    pub fn from_status(message: String) -> Self {
        if let Some((code, text)) = message.split_once(' ')
            && code.len() == 7
            && code.starts_with("CPF")
            && code[3..].bytes().all(|b| b.is_ascii_digit())
        {
            return if code == "CPF0000" {
                Self::info(code, text)
            } else {
                Self::error(code, text)
            };
        }
        if message.to_ascii_lowercase().contains("error") {
            Self::error("CPF9898", message)
        } else {
            Self::info("CPF0000", message)
        }
    }

    pub fn render(&self, frame: &mut Frame, area: Rect) {
        let style = if self.error {
            STYLE_ERROR
        } else {
            STYLE_NORMAL
        };
        frame.render_widget(
            Paragraph::new(ellipsize(
                format!("{} {}", self.id, sanitize_runtime_message(&self.text)),
                area.width as usize,
            ))
            .style(style),
            area,
        );
    }
}

fn log_cpf_once(id: &str, text: &str) {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let key = format!("{id}:{}", sanitize_runtime_message(text));
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut seen) = seen.lock()
        && seen.insert(key)
    {
        let _ = l400::audit_event("TUI_CPF", "TUI", "os400-tui", &format!("{id} {text}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_status_preserves_failure_code_and_severity() {
        let failed = CpfMessage::from_status("CPF3202 Catalog is in use".into());
        assert_eq!(failed.id, "CPF3202");
        assert!(failed.error);
        assert_eq!(failed.text, "Catalog is in use");
        assert!(!CpfMessage::from_status("CPF0000 Source saved".into()).error);
    }

    #[test]
    fn help_bar_line_has_predictable_order() {
        let line = HelpBar::new()
            .command("WRKOBJ")
            .actions(vec![
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
            ])
            .line_string();
        assert!(line.starts_with("F3=Back   F5=Refresh"));
    }
}
