use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, Paragraph},
};
use std::process::Command;

use crate::cl_parser::tokenize_cl_command;
use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::help_bar::{HelpAction, HelpBar};
use crate::widgets::input_field::InputField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Cmd,
    Job,
    Jobq,
    User,
}

pub struct SubmitJob {
    cmd: InputField,
    job: InputField,
    jobq: InputField,
    user: InputField,
    active: Field,
    status: String,
    session: SessionContext,
}

impl SubmitJob {
    pub fn new(session: SessionContext) -> Self {
        let user = session.snapshot().user_profile;
        let authenticated = session.uses_runtime();
        Self {
            cmd: InputField::new("CMD", 60)
                .with_value(if authenticated { "" } else { "WRKSYSSTS" })
                .required(),
            job: InputField::new("JOB", 16)
                .with_value("BATCHJOB")
                .uppercase()
                .required(),
            jobq: InputField::new("JOBQ", 16)
                .with_value("QBATCH")
                .uppercase()
                .required(),
            user: InputField::new(
                if authenticated {
                    "USER (authenticated)"
                } else {
                    "USER"
                },
                16,
            )
            .with_value(user)
            .uppercase()
            .required(),
            active: Field::Cmd,
            status: if authenticated {
                "Enter CALL PGM(...) and job parameters; user is authenticated.".into()
            } else {
                "Enter job parameters.".into()
            },
            session,
        }
    }

    fn active_field_mut(&mut self) -> &mut InputField {
        match self.active {
            Field::Cmd => &mut self.cmd,
            Field::Job => &mut self.job,
            Field::Jobq => &mut self.jobq,
            Field::User => &mut self.user,
        }
    }

    fn move_focus(&mut self) {
        self.active = match self.active {
            Field::Cmd => Field::Job,
            Field::Job => Field::Jobq,
            Field::Jobq if self.session.uses_runtime() => Field::Cmd,
            Field::Jobq => Field::User,
            Field::User => Field::Cmd,
        };
    }

    fn submit(&mut self) -> ScreenResult {
        if [
            self.cmd.value.trim(),
            self.job.value.trim(),
            self.jobq.value.trim(),
        ]
        .contains(&"")
        {
            self.status = "CMD, JOB and JOBQ are required.".into();
            return ScreenResult::none();
        }
        if self.session.uses_runtime() {
            let arguments = vec![
                format!("CMD({})", self.cmd.value.trim()),
                format!("JOB({})", self.job.value.trim()),
                format!("JOBQ({})", self.jobq.value.trim()),
            ];
            return match self.session.execute_runtime("SBMJOB", &arguments) {
                Ok(response) => {
                    self.status = format!("{} {}", response.code, response.message);
                    self.session
                        .remember_command(&format!("SBMJOB {}", arguments.join(" ")));
                    ScreenResult::back()
                }
                Err(error) => {
                    self.status = format!("Error submitting job: {error}");
                    ScreenResult::none()
                }
            };
        }
        let command = format!(
            "SBMJOB CMD({}) JOB({}) JOBQ({}) USER({})",
            self.cmd.value.trim(),
            self.job.value.trim(),
            self.jobq.value.trim(),
            self.user.value.trim()
        );
        let state = self.session.snapshot();
        match Command::new("l400cmd")
            .args(tokenize_cl_command(&command))
            .env("L400_USER", &state.user_profile)
            .env("L400_CURLIB", &state.current_library)
            .env("L400_LIBLIST", state.library_list.join(":"))
            .output()
        {
            Ok(output) => self.finish_local_output(output),
            Err(error) => {
                self.status = format!("Error submitting job: {error}");
                ScreenResult::none()
            }
        }
    }
    fn finish_local_output(&mut self, output: std::process::Output) -> ScreenResult {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail = stdout
            .lines()
            .chain(stderr.lines())
            .last()
            .unwrap_or("No command output.");
        if !output.status.success() {
            self.status = format!("Error submitting job: {tail}");
            self.session.set_last_message(self.status.clone());
            return ScreenResult::none();
        }
        self.status = format!(
            "Job {} submitted to {}. {}",
            self.job.value.trim(),
            self.jobq.value.trim(),
            tail
        );
        self.session.set_last_message(self.status.clone());
        ScreenResult::with_data(ScreenId::WorkManagement, "WRKUSRJOB USER(*CURRENT)")
    }
}

impl Screen for SubmitJob {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        if self.session.uses_runtime() {
            vec!["CMD currently accepts CALL PGM(...). USER is the authenticated profile and cannot be edited. Enter submits; F12 cancels.".into()]
        } else {
            vec!["Enter CMD, JOB, JOBQ and USER. Enter submits; F12 cancels.".into()]
        }
    }
    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(0),
                Constraint::Length(3),
                Constraint::Length(3),
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.render_fields(frame, chunks[1]);
        self.render_status(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => ScreenResult::back(),
            KeyCode::Tab | KeyCode::Down | KeyCode::Up => {
                self.move_focus();
                ScreenResult::none()
            }
            KeyCode::Enter => self.submit(),
            KeyCode::Backspace => {
                self.active_field_mut().delete_back();
                ScreenResult::none()
            }
            KeyCode::Char(c) => {
                self.active_field_mut().insert_char(c);
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl SubmitJob {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(
            Block::default()
                .title(" SBMJOB ")
                .style(STYLE_HEADER)
                .borders(Borders::ALL)
                .border_style(STYLE_BORDER),
            area,
        );
    }

    fn render_fields(&mut self, frame: &mut Frame, area: Rect) {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .split(area);
        self.cmd.active = self.active == Field::Cmd;
        self.job.active = self.active == Field::Job;
        self.jobq.active = self.active == Field::Jobq;
        self.user.active = self.active == Field::User;
        self.cmd.render(frame, rows[0]);
        self.job.render(frame, rows[1]);
        self.jobq.render(frame, rows[2]);
        self.user.render(frame, rows[3]);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        frame.render_widget(
            Paragraph::new(self.status.clone())
                .style(STYLE_NORMAL)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(STYLE_BORDER),
                ),
            area,
        );
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        HelpBar::new()
            .command("SBMJOB")
            .actions(vec![
                HelpAction::new("Enter", "Submit"),
                HelpAction::new("Tab", "Next"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(frame, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l400::service::{PROTOCOL_VERSION, Request, Response, read_frame, write_frame};
    use std::os::unix::{net::UnixListener, process::ExitStatusExt};

    fn server(
        code: &str,
        count: usize,
    ) -> (
        tempfile::TempDir,
        SessionContext,
        std::thread::JoinHandle<Vec<Request>>,
    ) {
        let root = tempfile::tempdir().unwrap();
        let socket = root.path().join("runtime.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let code = code.to_string();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut requests = Vec::new();
            for index in 0..count {
                let request: Request = read_frame(&mut stream).unwrap();
                write_frame(
                    &mut stream,
                    &Response {
                        version: PROTOCOL_VERSION,
                        code: code.clone(),
                        message: format!("Job {} submitted durably", index + 1),
                        session: None,
                        tables: vec![],
                    },
                )
                .unwrap();
                requests.push(request);
            }
            requests
        });
        (root, SessionContext::with_runtime(700001, socket), worker)
    }
    #[test]
    fn submissions_share_the_runtime_connection_and_omit_untrusted_user() {
        let (_root, session, worker) = server("CPF0000", 2);
        let mut screen = SubmitJob::new(session.clone());
        screen.cmd.value = "CALL PGM(QGPL/PROGRAM) PARM('two words')".into();
        screen.user.value = "IMPOSTOR".into();
        assert_eq!(screen.submit().next, Some(ScreenId::Back));
        assert_eq!(screen.submit().next, Some(ScreenId::Back));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 2);
        for request in requests {
            assert_eq!(request.command, "SBMJOB");
            assert!(request.structured);
            assert_eq!(
                request.arguments,
                [
                    "CMD(CALL PGM(QGPL/PROGRAM) PARM('two words'))",
                    "JOB(BATCHJOB)",
                    "JOBQ(QBATCH)"
                ]
            );
        }
        assert!(!session.retrieve_command(0).unwrap().contains("USER("));
        assert!(session.snapshot().last_message.unwrap().contains("Job 2"));
    }
    #[test]
    fn service_rejection_preserves_form_and_reports_cpf() {
        let (_root, session, worker) = server("CPF0001", 1);
        let mut screen = SubmitJob::new(session);
        screen.cmd.value = "WRKSYSSTS".into();
        assert_eq!(screen.submit().next, None);
        assert!(screen.status.contains("CPF0001"));
        assert_eq!(screen.cmd.value, "WRKSYSSTS");
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn authenticated_user_is_skipped_by_focus_and_help_explains_identity() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700002, root.path().join("missing"));
        let mut screen = SubmitJob::new(session);
        let user = screen.user.value.clone();
        for _ in 0..3 {
            screen.handle_key(KeyEvent::from(KeyCode::Tab));
        }
        assert_eq!(screen.active, Field::Cmd);
        screen.handle_key(KeyEvent::from(KeyCode::Char('X')));
        assert_eq!(screen.user.value, user);
        assert!(screen.contextual_help()[0].contains("cannot be edited"));
    }
    #[test]
    fn blank_required_field_and_cancel_do_not_start_runtime_submission() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700003, root.path().join("missing"));
        let mut screen = SubmitJob::new(session.clone());
        assert!(screen.cmd.value.is_empty());
        assert_eq!(screen.submit().next, None);
        assert!(screen.status.contains("required"));
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::F(12))).next,
            Some(ScreenId::Back)
        );
        assert_eq!(session.snapshot().last_message, None);
    }
    #[test]
    fn transport_failure_remains_terminal_without_fallback_or_reconnection() {
        let root = tempfile::tempdir().unwrap();
        let socket = root.path().join("runtime.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request: Request = read_frame(&mut stream).unwrap();
            assert_eq!(request.command, "SBMJOB");
        });
        let mut screen = SubmitJob::new(SessionContext::with_runtime(700004, socket));
        screen.cmd.value = "CALL PGM(QGPL/PROGRAM)".into();
        assert_eq!(screen.submit().next, None);
        worker.join().unwrap();
        assert_eq!(screen.submit().next, None);
        assert!(screen.status.contains("Runtime session ended"));
    }
    #[test]
    fn nonzero_local_exit_is_not_reported_as_submitted() {
        let mut screen = SubmitJob::new(SessionContext::new(700005));
        let result = screen.finish_local_output(std::process::Output {
            status: std::process::ExitStatus::from_raw(256),
            stdout: vec![],
            stderr: b"CPF0001 rejected".to_vec(),
        });
        assert_eq!(result.next, None);
        assert!(screen.status.starts_with("Error submitting job:"));
        assert!(screen.status.contains("CPF0001 rejected"));
    }
}
