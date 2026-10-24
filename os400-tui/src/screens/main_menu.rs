use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::{
    command_input::CommandInput,
    help_bar::{HelpAction, HelpBar},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;

pub struct MainMenu {
    command_input: CommandInput,
    session: SessionContext,
    kind: String,
    retrieve_index: usize,
}

impl MainMenu {
    pub fn new() -> Self {
        Self::with_session(SessionContext::new(std::process::id() as u64))
    }
    pub fn with_session(session: SessionContext) -> Self {
        let mut command_input = CommandInput::new();
        command_input.active = true;
        Self {
            command_input,
            session,
            kind: "MAIN".into(),
            retrieve_index: 0,
        }
    }
    pub fn command_menu(target: &str, session: SessionContext) -> Self {
        Self {
            kind: target.trim().to_uppercase(),
            ..Self::with_session(session)
        }
    }
    pub fn valid_menu(target: &str) -> bool {
        matches!(
            target,
            "MAIN"
                | "USER"
                | "OFFICE"
                | "GENERAL"
                | "FILES"
                | "PROGRAM"
                | "COMM"
                | "DEFINE"
                | "PROBLEM"
                | "MENUS"
                | "L400"
                | "CMDOBJ"
                | "CMDSQL"
                | "CMDSYS"
        )
    }
    fn title(&self) -> &'static str {
        match self.kind.as_str() {
            "MAIN" => "Linux/400 Main Menu",
            "USER" => "User Tasks",
            "OFFICE" => "Office Tasks",
            "GENERAL" => "General System Tasks",
            "FILES" => "Files, Libraries, and Folders",
            "PROGRAM" => "Programming",
            "COMM" => "Communications",
            "DEFINE" => "Define or Change the System",
            "PROBLEM" => "Problem Handling",
            "MENUS" => "Display a Menu",
            "L400" => "Linux/400 Tasks",
            "CMDOBJ" => "Object Commands",
            "CMDSQL" => "SQL Commands",
            _ => "System Commands",
        }
    }
    fn menu_items(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        match self.kind.as_str() {
            "MAIN" => vec![
                ("1", "User tasks", "GO USER"),
                ("2", "Office tasks", "GO OFFICE"),
                ("3", "General system tasks", "GO GENERAL"),
                ("4", "Files, libraries, and folders", "GO FILES"),
                ("5", "Programming", "GO PROGRAM"),
                ("6", "Communications", "GO COMM"),
                ("7", "Define or change the system", "GO DEFINE"),
                ("8", "Problem handling", "GO PROBLEM"),
                ("9", "Display a menu", "GO MENUS"),
                ("11", "Linux/400 tasks", "GO L400"),
                ("90", "Sign off", "SIGNOFF"),
            ],
            "USER" => vec![
                ("1", "Work with jobs", "WRKACTJOB"),
                ("2", "Work with spooled files", "WRKSPLF"),
                ("3", "Command entry", "CMD"),
            ],
            "OFFICE" => vec![
                ("1", "Work with spooled files", "WRKSPLF"),
                ("2", "Work with output queues", "WRKOUTQ"),
            ],
            "GENERAL" | "CMDSYS" => vec![
                ("1", "Work with active jobs", "WRKACTJOB"),
                ("2", "Display system status", "WRKSYSSTS"),
                ("3", "Submit a batch job", "SBMJOB"),
                ("4", "Work with spooled files", "WRKSPLF"),
                ("5", "Message queue inquiries", "DSPMSG"),
                ("6", "Work with synthetic writers", "WRKWTR"),
                ("7", "Work with job queue dispatch", "WRKJOBQ"),
                ("8", "Work with logical pools", "WRKPOOL"),
                ("90", "Power down system", "PWRDWNSYS"),
            ],
            "FILES" | "CMDOBJ" => vec![
                ("1", "Work with libraries", "WRKLIB"),
                ("2", "Work with objects", "WRKOBJ"),
                ("3", "Display object description", "DSPOBJD"),
                ("4", "Display object authority", "DSPOBJAUT"),
                ("5", "Display a physical file member", "DSPPFM"),
            ],
            "PROGRAM" => vec![
                ("1", "Start Programming Development Manager", "STRPDM"),
                ("2", "Start interactive SQL", "STRSQL"),
                ("3", "Command entry", "CMD"),
            ],
            "COMM" => vec![
                ("1", "Display data queue", "DSPDTAQ"),
                ("2", "Display runtime session", "SESSION"),
            ],
            "DEFINE" => vec![
                ("1", "Work with system values", "WRKSYSVAL"),
                ("2", "Work with user profiles", "WRKUSRPRF"),
                ("3", "Display object authority", "DSPOBJAUT"),
            ],
            "PROBLEM" => vec![
                ("1", "Display log", "DSPLOG"),
                ("2", "Display policy status", "DSPPOLICY"),
                ("3", "Display audit", "DSPAUD"),
                ("4", "Work with PTFs", "WRKPTF"),
            ],
            "MENUS" => vec![
                ("1", "Main menu", "GO MAIN"),
                ("2", "Object commands", "GO CMDOBJ"),
                ("3", "SQL commands", "GO CMDSQL"),
                ("4", "System commands", "GO CMDSYS"),
            ],
            "CMDSQL" => vec![
                ("1", "Start interactive SQL", "STRSQL"),
                ("2", "Command entry", "CMD"),
            ],
            _ => vec![
                ("1", "Display policy status", "DSPPOLICY"),
                ("2", "Display system status", "WRKSYSSTS"),
                ("3", "Command entry", "CMD"),
            ],
        }
    }
    fn selected_command(&self) -> Option<String> {
        let value = self.command_input.value.trim();
        if value.is_empty() {
            return None;
        }
        if value.chars().all(|c| c.is_ascii_digit()) {
            self.menu_items()
                .into_iter()
                .find(|item| item.0 == value)
                .map(|item| item.2.to_string())
        } else {
            Some(value.to_string())
        }
    }
    fn route_command(&self, command: &str) -> ScreenResult {
        if crate::cl_parser::checked_command(command).is_err() {
            return ScreenResult::with_data(ScreenId::CommandLine, command);
        }
        let uppercase = command.to_uppercase();
        if let Some(target) = uppercase.strip_prefix("GO ") {
            if target == "MAIN" {
                return ScreenResult::goto(ScreenId::MainMenu);
            }
            if Self::valid_menu(target) {
                return ScreenResult::with_data(ScreenId::CommandMenu, target);
            }
        }
        match uppercase.as_str() {
            "SIGNOFF" => ScreenResult::goto(ScreenId::SignOn),
            "WRKLIB" => ScreenResult::goto(ScreenId::WrkLib),
            "WRKOBJ" => ScreenResult::goto(ScreenId::ObjectBrowser),
            "WRKACTJOB" => ScreenResult::goto(ScreenId::WorkManagement),
            "WRKJOBQ" => ScreenResult::goto(ScreenId::WrkJobQueue),
            "DSPDTAQ" => ScreenResult::with_data(ScreenId::DataQueueViewer, command),
            "DSPPFM" => ScreenResult::goto(ScreenId::DspPfm),
            "CMD" => ScreenResult::goto(ScreenId::CommandLine),
            "SBMJOB" => ScreenResult::goto(ScreenId::SubmitJob),
            "STRPDM" => ScreenResult::goto(ScreenId::PdmBrowser),
            "STRSQL" => ScreenResult::goto(ScreenId::StrSql),
            "PWRDWNSYS" => ScreenResult::goto(ScreenId::PowerDown),
            "WRKSYSVAL" => ScreenResult::goto(ScreenId::WrkSysVal),
            "WRKSYSSTS" | "DSPCMD" | "WRKCMD" => {
                ScreenResult::with_data(ScreenId::SystemPanel, command)
            }
            "WRKUSRPRF" => ScreenResult::goto(ScreenId::UserProfiles),
            "WRKWTR" | "L400DSPWTR" => ScreenResult::with_data(ScreenId::Writers, command),
            "WRKSPLF" | "WRKOUTQ" => ScreenResult::with_data(ScreenId::SpoolOutq, command),
            "DSPMSG" => ScreenResult::goto(ScreenId::MessageQueue),
            "DSPLOG" => ScreenResult::goto(ScreenId::DspLog),
            "DSPPOLICY" => ScreenResult::with_data(ScreenId::DspPolicy, command),
            "DSPAUD" => ScreenResult::with_data(ScreenId::PolicyAudit, "DSPAUD"),
            "DSPOBJD" => ScreenResult::with_data(ScreenId::ObjectDetail, command),
            "DSPOBJAUT" => ScreenResult::with_data(ScreenId::ObjectAuthority, command),
            "WRKPTF" => ScreenResult::goto(ScreenId::PtfMaintenance),
            _ => ScreenResult::with_data(ScreenId::CommandLine, command),
        }
    }
}
impl Screen for MainMenu {
    fn render(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, &self.kind, self.title());
        classic::line(
            frame,
            area,
            3,
            1,
            "Select one of the following:",
            STYLE_NORMAL,
        );
        for (index, (number, label, _)) in self.menu_items().iter().enumerate() {
            let gap = u16::from(*number == "90");
            classic::line(
                frame,
                area,
                5 + index as u16 + gap,
                5,
                format!("{number:>2}. {label}"),
                STYLE_NORMAL,
            );
        }
        classic::line(
            frame,
            area,
            area.height.saturating_sub(5),
            1,
            "Selection or command",
            STYLE_NORMAL,
        );
        self.command_input.render(
            frame,
            classic::field_area(area, area.height.saturating_sub(4), 1),
        );
        HelpBar::new()
            .actions(vec![
                HelpAction::new("F3", "Exit"),
                HelpAction::new("F4", "Prompt"),
                HelpAction::new("F9", "Retrieve"),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(
                frame,
                classic::field_area(area, area.height.saturating_sub(2), 1),
            );
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(3) => ScreenResult::goto(ScreenId::SignOn),
            KeyCode::F(12) | KeyCode::Esc => {
                if !self.command_input.value.is_empty() {
                    self.command_input.clear();
                    ScreenResult::none()
                } else if self.kind == "MAIN" {
                    ScreenResult::none()
                } else {
                    ScreenResult::back()
                }
            }
            KeyCode::F(4) => self
                .selected_command()
                .map(|cmd| ScreenResult::with_data(ScreenId::CommandPrompt, cmd))
                .unwrap_or_else(ScreenResult::none),
            KeyCode::F(9) => {
                if let Some(cmd) =
                    self.session
                        .retrieve_command(self.retrieve_index)
                        .or_else(|| {
                            self.retrieve_index = 0;
                            self.session.retrieve_command(0)
                        })
                {
                    self.retrieve_index += 1;
                    self.command_input.cursor = cmd.len();
                    self.command_input.value = cmd;
                }
                ScreenResult::none()
            }
            KeyCode::Enter => {
                let Some(command) = self.selected_command() else {
                    if !self.command_input.value.trim().is_empty() {
                        self.session
                            .set_last_message("CPF0006 Selection not valid.");
                    }
                    return ScreenResult::none();
                };
                self.session.remember_command(&command);
                self.retrieve_index = 0;
                self.command_input.clear();
                self.route_command(&command)
            }
            _ => {
                self.command_input.handle_key(key);
                ScreenResult::none()
            }
        }
    }
}
impl Default for MainMenu {
    fn default() -> Self {
        Self::new()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn system_menu_opens_queue_dispatch_without_executing_it() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700100, root.path().join("never-connected.sock"));
        let menu = MainMenu::command_menu("CMDSYS", session);
        assert!(
            menu.menu_items()
                .contains(&("7", "Work with job queue dispatch", "WRKJOBQ"))
        );
        assert_eq!(
            menu.route_command("WRKJOBQ").next,
            Some(ScreenId::WrkJobQueue)
        );
    }
    #[test]
    fn system_menu_prefills_logical_pool_command_without_execution() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700101, root.path().join("never-connected.sock"));
        let menu = MainMenu::command_menu("CMDSYS", session);
        assert!(
            menu.menu_items()
                .contains(&("8", "Work with logical pools", "WRKPOOL"))
        );
        let route = menu.route_command("WRKPOOL");
        assert_eq!(route.next, Some(ScreenId::CommandLine));
        assert_eq!(route.data.as_deref(), Some("WRKPOOL"));
    }
    use super::*;
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }
    #[test]
    fn audit_menu_preserves_explicit_scope_in_view() {
        let result = MainMenu::new().route_command("DSPAUD");
        assert_eq!(result.next, Some(ScreenId::PolicyAudit));
        assert_eq!(result.data.as_deref(), Some("DSPAUD"));
    }
    #[test]
    fn selection_requires_enter() {
        let mut menu = MainMenu::new();
        assert_eq!(menu.handle_key(key(KeyCode::Char('4'))).next, None);
        let result = menu.handle_key(key(KeyCode::Enter));
        assert_eq!(result.next, Some(ScreenId::CommandMenu));
        assert_eq!(result.data.as_deref(), Some("FILES"));
    }
    #[test]
    fn empty_enter_has_no_action() {
        assert_eq!(MainMenu::new().handle_key(key(KeyCode::Enter)).next, None);
    }
    #[test]
    fn option_ninety_signs_off_on_enter() {
        let mut menu = MainMenu::new();
        for c in "90".chars() {
            assert_eq!(menu.handle_key(key(KeyCode::Char(c))).next, None);
        }
        assert_eq!(
            menu.handle_key(key(KeyCode::Enter)).next,
            Some(ScreenId::SignOn)
        );
    }
    #[test]
    fn f9_retrieves_commands_with_literal_case() {
        let session = SessionContext::new(19);
        session.remember_command("CALL PGM(QGPL/Test) PARM('Mi texto')");
        let mut menu = MainMenu::with_session(session);
        menu.handle_key(key(KeyCode::F(9)));
        assert_eq!(
            menu.command_input.value,
            "CALL PGM(QGPL/Test) PARM('Mi texto')"
        );
    }
    #[test]
    fn f4_prompts_typed_command_without_executing() {
        let mut menu = MainMenu::new();
        for c in "CRTLIB".chars() {
            menu.handle_key(key(KeyCode::Char(c)));
        }
        let result = menu.handle_key(key(KeyCode::F(4)));
        assert_eq!(result.next, Some(ScreenId::CommandPrompt));
        assert_eq!(result.data.as_deref(), Some("CRTLIB"));
    }
}
