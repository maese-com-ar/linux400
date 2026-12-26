use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    text::Line,
    widgets::{Block, Borders, Paragraph},
};
use std::process::Command;

use crate::cl_parser::tokenize_cl_command;
use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;

pub struct SystemPanel {
    title: String,
    command: String,
    lines: Vec<String>,
    scroll: usize,
    status: String,
    session: SessionContext,
}

impl SystemPanel {
    pub fn new(command: impl Into<String>, session: SessionContext) -> Self {
        let command = command.into();
        let mut screen = Self {
            title: command_title(&command),
            command,
            lines: Vec::new(),
            scroll: 0,
            status: String::new(),
            session,
        };
        screen.refresh();
        screen
    }

    fn refresh(&mut self) {
        if self.session.uses_runtime() {
            let tokens = tokenize_cl_command(&self.command);
            match tokens.split_first() {
                Some((command, arguments)) => {
                    match self.session.execute_runtime(command, arguments) {
                        Ok(response) => {
                            self.lines = response.message.lines().map(str::to_string).collect();
                            self.status = format!("{} {}", response.code, self.command);
                        }
                        Err(error) => {
                            let error = if l400::status::is_cpf_identifier(
                                error.split_whitespace().next().unwrap_or(""),
                            ) {
                                error
                            } else {
                                format!("CPF9898 {error}")
                            };
                            self.status = error.clone();
                            self.lines = vec![error];
                        }
                    }
                }
                None => {
                    self.lines = vec!["CPF0006 Command is required".into()];
                    self.status = "CPF0006".into();
                }
            }
            self.scroll = self.scroll.min(self.lines.len().saturating_sub(1));
            return;
        }
        let state = self.session.snapshot();
        match Command::new("l400cmd")
            .args(tokenize_cl_command(&self.command))
            .env("L400_USER", &state.user_profile)
            .env("L400_CURLIB", &state.current_library)
            .env("L400_LIBLIST", state.library_list.join(":"))
            .output()
        {
            Ok(output) => {
                self.lines = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .chain(String::from_utf8_lossy(&output.stderr).lines())
                    .map(str::to_string)
                    .collect();
                if self.lines.is_empty() {
                    self.lines
                        .push("Sin datos de runtime para mostrar.".to_string());
                }
                self.status = format!(
                    "{} finalizo con estado {}.",
                    self.command,
                    output.status.code().unwrap_or_default()
                );
            }
            Err(error) => {
                self.lines = vec![format!("No se pudo ejecutar '{}': {}", self.command, error)];
                self.status = "Runtime no disponible.".to_string();
            }
        }
        self.scroll = self.scroll.min(self.lines.len().saturating_sub(1));
    }
}

impl Screen for SystemPanel {
    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(3),
                Constraint::Length(3),
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.render_body(frame, chunks[1]);
        self.render_status(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) => ScreenResult::goto(ScreenId::MainMenu),
            KeyCode::F(4) => ScreenResult::goto(ScreenId::CommandLine),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Up => {
                self.scroll = self.scroll.saturating_sub(1);
                ScreenResult::none()
            }
            KeyCode::Down => {
                self.scroll = self
                    .scroll
                    .saturating_add(1)
                    .min(self.lines.len().saturating_sub(1));
                ScreenResult::none()
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(10);
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.scroll = self
                    .scroll
                    .saturating_add(10)
                    .min(self.lines.len().saturating_sub(1));
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl SystemPanel {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(format!(" {} ", self.title))
            .style(STYLE_HEADER)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(format!("Command: {}", self.command)).style(STYLE_NORMAL),
            inner,
        );
    }

    fn render_body(&self, frame: &mut Frame, area: Rect) {
        let height = area.height.saturating_sub(2) as usize;
        let text = self
            .lines
            .iter()
            .skip(self.scroll)
            .take(height)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), inner);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(self.status.clone()).style(STYLE_NORMAL),
            inner,
        );
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let help_text = Line::from(vec![
            "F3=Exit   ".into(),
            "F4=Prompt   ".into(),
            "F5=Refresh   ".into(),
            "PgUp/PgDn=Roll   ".into(),
            "F12=Cancel".into(),
        ]);
        let block = Block::default()
            .style(STYLE_HELP)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(Paragraph::new(help_text).style(STYLE_HELP), inner);
    }
}

fn command_title(command: &str) -> String {
    tokenize_cl_command(command)
        .first()
        .cloned()
        .unwrap_or_else(|| "DISPLAY".to_string())
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, server_with_optional_response, status};
    use super::*;
    #[test]
    fn native_system_status_panel_uses_bound_client_and_clears_data_on_denial() {
        let (_root, context, worker) = server(vec![
            status("CPF0000", "AUTHENTICATED_RUNTIME stored: 2"),
            status("CPF2204", "permission revoked"),
        ]);
        let mut panel = SystemPanel::new("WRKSYSSTS", context);
        assert!(panel.lines.join(" ").contains("AUTHENTICATED_RUNTIME"));
        panel.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(!panel.lines.join(" ").contains("stored: 2"));
        assert!(panel.status.contains("CPF2204"));
        let requests = worker.join().unwrap();
        assert_eq!(
            requests.iter().filter(|r| r.command == "WRKSYSSTS").count(),
            2
        );
    }
    #[test]
    fn native_system_status_panel_transport_failure_keeps_no_ambient_fallback_or_old_rows() {
        let (_root, context, worker) =
            server_with_optional_response(vec![Some(status("CPF0000", "bound stored: 9")), None]);
        let mut panel = SystemPanel::new("WRKSYSSTS", context);
        assert!(panel.lines.join(" ").contains("stored: 9"));
        panel.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(!panel.lines.join(" ").contains("stored: 9"));
        assert!(panel.lines.join(" ").contains("CPF9898"));
        worker.join().unwrap();
    }
}
