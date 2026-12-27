use crossterm::event::{KeyCode, KeyEvent};
use l400::service::Response;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout},
    widgets::{Block, Borders, Paragraph},
};
use std::{fs, process::Command};

// A session display can outlive its connection. Recheck the original job,
// current catalog authority and installed supervisor at confirmation time.
fn authorized(reply: &Response, job: &str, option: &str) -> bool {
    let [table] = reply.tables.as_slice() else {
        return false;
    };
    let same_job = reply.session.as_ref().is_some_and(|info| {
        info.uid == 0 && info.profile == "QSECOFR" && info.job_id == job && !job.is_empty()
    });
    let exactly_one = |name: &str, expected: &str| {
        let mut rows = table
            .rows
            .iter()
            .filter(|row| row.first().and_then(Option::as_deref) == Some(name));
        matches!(rows.next().map(Vec::as_slice), Some([_, Some(value)]) if value == expected)
            && rows.next().is_none()
    };
    reply.succeeded()
        && same_job
        && table.columns == ["ITEM", "VALUE"]
        && exactly_one("PWRDWNSYS", "*YES")
        && exactly_one("OPTION", option)
}

fn power_command(option: &str) -> Option<&'static str> {
    match option {
        "*RESTART" => Some("/sbin/reboot"),
        "POWEROFF" | "*CNTRLD" => Some("/sbin/poweroff"),
        _ => None,
    }
}

use crate::screens::{Screen, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::confirm_dialog::ConfirmDialog;

pub struct PowerDownSystem {
    session: SessionContext,
    confirm: Option<ConfirmDialog>,
    message: String,
    option: String,
}

impl PowerDownSystem {
    pub fn with_option(session: SessionContext, option: String, _confirm_param: String) -> Self {
        let question = if option == "*RESTART" {
            "Confirm restart of Waimanu Linux?"
        } else {
            "Confirm power down of Waimanu Linux?"
        };
        Self {
            session,
            // A supplied CONFIRM value cannot simulate a keystroke.
            confirm: Some(ConfirmDialog::new("PWRDWNSYS", question)),
            message: "Enter=Confirm   F12=Cancel".to_string(),
            option,
        }
    }

    pub fn new(session: SessionContext) -> Self {
        Self::with_option(session, "*CNTRLD".into(), "*NO".into())
    }

    fn check_shutdown(&self, previous: Option<&str>) -> Result<(), &'static str> {
        const DENIED: &str = "CPF2204 Verify the installed QSECOFR job and PWRDWNSYS authority.";
        let job = previous.ok_or(DENIED)?;
        if !self.session.uses_runtime()
            || unsafe { libc::getuid() != 0 || libc::geteuid() != 0 }
            || !fs::read("/etc/l400/installed").is_ok_and(|v| v == b"installed-pg19\n")
            || !fs::read("/run/l400/boot-mode").is_ok_and(|v| v == b"installed\n")
        {
            return Err(DENIED);
        }
        let option = if self.option == "POWEROFF" {
            "*CNTRLD"
        } else {
            &self.option
        };
        match self.session.execute_runtime(
            "PWRDWNSYS",
            &[format!("OPTION({option})"), "CONFIRM(*YES)".into()],
        ) {
            Ok(response) if authorized(&response, job, option) => Ok(()),
            Err(reason)
                if reason.starts_with("CPF0001 Operator changes require an idle SQL job.") =>
            {
                Err("CPF0001 Review COMMIT or ROLLBACK before repeating PWRDWNSYS.")
            }
            _ => Err(DENIED),
        }
    }

    fn execute(&mut self) -> ScreenResult {
        let state = self.session.snapshot();
        if state.user_profile != "QSECOFR" {
            self.message =
                "CPF2204 Use the QSECOFR console and check PWRDWNSYS authority.".to_string();
            self.session.set_last_message(&self.message);
            return ScreenResult::none();
        }

        if std::env::var("L400_PWRDWNSYS_DRY_RUN").as_deref() == Ok("1") {
            self.message = "CPF0000: PWRDWNSYS dry-run completed.".to_string();
            self.session.set_last_message(&self.message);
            return ScreenResult::none();
        }

        let Some(system_command) = power_command(&self.option) else {
            self.message = "CPF0006 Use OPTION(*CNTRLD) or OPTION(*RESTART).".to_string();
            self.session.set_last_message(&self.message);
            return ScreenResult::none();
        };
        if let Err(reason) = self.check_shutdown(state.runtime_job_id.as_deref()) {
            self.message = reason.to_string();
            self.session.set_last_message(&self.message);
            return ScreenResult::none();
        }

        let result = Command::new(system_command)
            .env_clear()
            .output()
            .map(|output| output.status);
        self.finish(system_command, result)
    }

    fn finish(
        &mut self,
        command: &str,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> ScreenResult {
        // BusyBox only signals init. Release this terminal and its job before
        // the shutdown hook checkpoints PostgreSQL and exports the catalog.
        self.message = match result {
            Ok(status) if status.success() => return ScreenResult::exit(),
            Ok(status) => format!("CPF9999: {command} failed ({status})."),
            Err(error) => format!("CPF9999: {command} unavailable: {error}"),
        };
        self.session.set_last_message(&self.message);
        ScreenResult::none()
    }
}

impl Screen for PowerDownSystem {
    fn render(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(0),
                Constraint::Length(3),
            ])
            .split(area);

        let block = Block::default()
            .title(" PWRDWNSYS ")
            .style(STYLE_HEADER)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        frame.render_widget(block, chunks[0]);
        frame.render_widget(
            Paragraph::new(if self.option == "*RESTART" {
                "Restart Waimanu Linux"
            } else {
                "Power down Waimanu Linux"
            })
            .style(STYLE_NORMAL)
            .alignment(Alignment::Center),
            chunks[1],
        );
        frame.render_widget(
            Paragraph::new(self.message.clone())
                .style(STYLE_WARNING)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(STYLE_BORDER),
                ),
            chunks[2],
        );

        if let Some(confirm) = &self.confirm {
            confirm.render(frame, area);
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some(confirm) = &mut self.confirm {
            confirm.handle_key(key);
            match confirm.result() {
                Some(true) => {
                    self.confirm = None;
                    return self.execute();
                }
                Some(false) => return ScreenResult::back(),
                None => return ScreenResult::none(),
            }
        }

        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => ScreenResult::back(),
            _ => ScreenResult::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    struct EnvGuard {
        key: &'static str,
        original: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &str) -> Self {
            let original = std::env::var_os(key);
            unsafe {
                std::env::set_var(key, value);
            }
            Self { key, original }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.original {
                Some(value) => unsafe {
                    std::env::set_var(self.key, value);
                },
                None => unsafe {
                    std::env::remove_var(self.key);
                },
            }
        }
    }

    #[test]
    fn power_only_uses_two_fixed_installed_commands() {
        assert_eq!(power_command("*RESTART"), Some("/sbin/reboot"));
        assert_eq!(power_command("*CNTRLD"), Some("/sbin/poweroff"));
        assert_eq!(power_command("POWEROFF"), Some("/sbin/poweroff"));
        for option in ["", "reboot", "*IMMED", "*BAD"] {
            assert_eq!(power_command(option), None);
        }
        assert!(
            PowerDownSystem::new(SessionContext::new(923))
                .check_shutdown(None)
                .is_err()
        );
    }

    #[test]
    fn stale_display_or_ambiguous_authority_cannot_authorize_power() {
        use l400::service::{ResultTable, SessionInfo};
        let mut reply = crate::screens::job_test_support::status("CPF0000", "display");
        reply.session = Some(SessionInfo {
            profile: "QSECOFR".into(),
            uid: 0,
            job_id: "THISJOB".into(),
            current_library: "QGPL".into(),
            library_list: vec![],
        });
        let row = vec![Some("PWRDWNSYS".into()), Some("*YES".into())];
        reply.tables = vec![ResultTable {
            columns: vec!["ITEM".into(), "VALUE".into()],
            rows: vec![row.clone()],
        }];
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        let option = vec![Some("OPTION".into()), Some("*CNTRLD".into())];
        reply.tables[0].rows.push(option.clone());
        assert!(!authorized(&reply, "THISJOB", "*RESTART"));
        assert!(authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.tables[0].rows.push(option);
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.tables[0].rows.pop();
        assert!(!authorized(&reply, "OTHERJOB", "*CNTRLD"));
        reply.session.as_mut().unwrap().uid = 1001;
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.session.as_mut().unwrap().uid = 0;
        reply.session.as_mut().unwrap().profile = "OPERONE".into();
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.session.as_mut().unwrap().profile = "QSECOFR".into();
        reply.tables[0].rows.push(row);
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.tables[0].rows.pop();
        reply.tables[0].rows[0][1] = Some("*NO".into());
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
        reply.tables[0].rows[0][1] = Some("*YES".into());
        reply.code = "CPF0001".into();
        assert!(!authorized(&reply, "THISJOB", "*CNTRLD"));
    }

    #[test]
    fn only_an_accepted_power_request_closes_the_terminal() {
        use std::os::unix::process::ExitStatusExt;
        use std::process::ExitStatus;

        for command in ["/sbin/poweroff", "/sbin/reboot"] {
            let mut screen = PowerDownSystem::new(SessionContext::new(919));
            for failure in [
                Ok(ExitStatus::from_raw(256)),
                Ok(ExitStatus::from_raw(libc::SIGTERM)),
                Err(std::io::ErrorKind::NotFound.into()),
            ] {
                assert_eq!(screen.finish(command, failure).next, None);
                assert!(screen.message.starts_with("CPF9999:"));
            }
            assert_eq!(
                screen.finish(command, Ok(ExitStatus::from_raw(0))).next,
                Some(crate::screens::ScreenId::Exit)
            );
        }
    }

    #[test]
    fn prefilled_confirmation_cannot_skip_a_power_review() {
        let mut screen = PowerDownSystem::with_option(
            SessionContext::new(920),
            "*RESTART".into(),
            "*YES".into(),
        );
        assert!(screen.confirm.is_some());
        let result = screen.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert_eq!(result.next, Some(crate::screens::ScreenId::Back));
    }

    #[test]
    fn f12_cancels_with_back_navigation() {
        let mut screen = PowerDownSystem::new(SessionContext::new(920));
        let result = screen.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert_eq!(result.next, Some(crate::screens::ScreenId::Back));
    }

    #[test]
    fn enter_executes_dry_run_after_confirmation() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::enter_executes_dry_run_after_confirmation"
            ),
            || {
                let _guard = EnvGuard::set("L400_PWRDWNSYS_DRY_RUN", "1");
                let mut screen = PowerDownSystem::new(SessionContext::new(921));

                let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));

                assert_eq!(result.next, None);
                assert!(screen.message.contains("dry-run completed"));
            },
        );
    }
}
