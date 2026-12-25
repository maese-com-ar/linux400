use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Widget},
};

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

// Display text is not an audit event. The authenticated job records the
// command and result. In particular, never open QHST or QEZJOBLOG from a
// terminal, which would retain the catalog after the service shuts down.
impl CpfMessage {
    pub fn info(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            error: false,
        }
    }

    pub fn error(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpf_display_does_not_write_status_text_to_the_catalog() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::cpf_display_does_not_write_status_text_to_the_catalog"
            ),
            || {
                let root = tempfile::tempdir().unwrap();
                // Only this test runs in the child process.
                unsafe { std::env::set_var("L400_ROOT", root.path()) };
                let history = root.path().join("QSYS/QHST");
                assert_eq!(l400::qhst_path(), history);
                std::fs::create_dir(history.parent().unwrap()).unwrap();
                std::fs::write(&history, "prior event\n").unwrap();
                for code in ["CPF0000", "CPF9898"] {
                    let message = CpfMessage::from_status(format!("{code} Private terminal data"));
                    assert_eq!(message.id, code);
                    assert_eq!(message.text, "Private terminal data");
                }
                assert_eq!(std::fs::read_to_string(history).unwrap(), "prior event\n");
                assert!(!root.path().join("QUSRSYS").exists());
            },
        );
    }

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
