mod custom;
use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::{
    command_input::CommandInput,
    help_bar::{HelpAction, HelpBar},
};
use crossterm::event::{KeyCode, KeyEvent};
use custom::Menu;
pub(crate) use custom::menu_route;
use ratatui::Frame;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderAction {
    Enter,
    Install,
}

pub struct MainMenu {
    command_input: CommandInput,
    session: SessionContext,
    kind: String,
    custom: Option<Menu>,
    retrieve_index: usize,
    order_action: Option<OrderAction>,
    install_pending: bool,
    order_result: Option<Result<String, String>>,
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
            custom: None,
            retrieve_index: 0,
            order_action: None,
            install_pending: false,
            order_result: None,
        }
    }
    pub fn command_menu(target: &str, session: SessionContext) -> Self {
        let mut screen = Self::with_session(session);
        let target = target.trim();
        let (name, id) = target
            .split_once(' ')
            .map_or((target, None), |(name, id)| (name, Some(id)));
        let upper = name.to_ascii_uppercase();
        let name = upper.as_str();
        if Self::valid_menu(name) && id.is_none() {
            screen.kind = name.into();
        } else if let Some(menu) = Menu::load(&screen.session, name, id) {
            screen.kind = menu.name.clone();
            if !menu.id.is_empty() {
                screen.custom = Some(menu);
            }
        } else {
            screen.session.set_last_message(
                "CPF9802 Menu unavailable or authority insufficient. MAIN selected.",
            );
        }
        screen
    }
    pub fn valid_menu(target: &str) -> bool {
        l400::cmd::builtin_menu(target)
    }
    fn title(&self) -> &str {
        if let Some(menu) = &self.custom {
            return &menu.title;
        }
        match self.kind.as_str() {
            "MAIN" => "Linux/400 Main Menu",
            "USER" => "User Tasks",
            "ORDAPP" => "Work with Orders",
            "OFFICE" => "Office Tasks",
            "BACKUP" => "Save and Restore",
            "OPERATOR" => "System Operator Tasks",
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
    fn menu_items(&self) -> Vec<(&str, &str, &str)> {
        if let Some(menu) = &self.custom {
            let mut items: Vec<_> = menu
                .items
                .iter()
                .map(|(number, label, command)| (number.as_str(), label.as_str(), command.as_str()))
                .collect();
            items.push(("90", "Sign off", "SIGNOFF"));
            return items;
        }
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
            "USER" => {
                let mut items = vec![
                    ("1", "Work with jobs", "WRKACTJOB"),
                    ("2", "Work with spooled files", "WRKSPLF"),
                    ("3", "Command entry", "CMD"),
                    ("4", "Work with orders", "GO ORDAPP"),
                ];
                if self.session.uses_runtime() {
                    items.extend([
                        (
                            "5",
                            "Work with my interactive jobs",
                            "WRKACTJOB TYPE(*INTERACT)",
                        ),
                        ("6", "Display my job log", "DSPJOBLOG JOB(*)"),
                    ]);
                }
                items
            }
            "ORDAPP" => {
                let mut items = vec![
                    ("1", "Enter a new order", ""),
                    ("2", "Work with spooled files", "WRKSPLF"),
                    ("3", "Work with output queues", "WRKOUTQ"),
                    ("4", "Work with source members", "STRPDM"),
                ];
                if self.may_install() {
                    items.push(("9", "Install the sample order application", ""));
                }
                items
            }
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
                ("9", "Save and restore", "GO BACKUP"),
                ("10", "System operator tasks", "GO OPERATOR"),
                ("90", "Power down system", "PWRDWNSYS"),
            ],
            "OPERATOR" => vec![
                (
                    "1",
                    "Work with pending inquiries",
                    "DSPMSG MSGQ(QSYS/QSYSOPR) MSGTYPE(*INQ) STATUS(*PENDING)",
                ),
                (
                    "2",
                    "Work with unattended messages",
                    "DSPMSG MSGQ(QSYS/QSYSOPR) ATTENDED(*NO)",
                ),
                (
                    "3",
                    "Work with all operator messages",
                    "DSPMSG MSGQ(QSYS/QSYSOPR)",
                ),
                (
                    "4",
                    "Send a message to the operator",
                    "SNDPGMMSG TOMSGQ(QSYS/QSYSOPR)",
                ),
                ("5", "Work with active jobs", "WRKACTJOB"),
                ("6", "Work with subsystems", "WRKSBS"),
                ("7", "Work with job queues", "WRKJOBQ"),
                ("8", "Work with output queues", "WRKOUTQ"),
                ("9", "Work with writers", "WRKWTR"),
                ("10", "Display system status", "WRKSYSSTS"),
                ("11", "Save and restore", "GO BACKUP"),
                ("12", "Display operator events", "L400OPS OP(EVENTS)"),
            ],
            "BACKUP" => vec![
                ("1", "Work with save files", "WRKSAVF"),
                ("2", "Save an object", "SAVOBJ"),
                ("3", "Save an application or data library", "SAVLIB"),
                ("4", "Verify a save file", "DSPSAVF"),
                ("5", "Restore a missing object", "RSTOBJ"),
                ("6", "Restore a library", "RSTLIB"),
                ("7", "Manage journal receivers", "L400JRNRCV OP(LIST)"),
                ("8", "List recovery times", "L400JRNRCV OP(POINTS)"),
                (
                    "9",
                    "Recover records to a temporary file",
                    "L400JRNRCV OP(RECOVER)",
                ),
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
                ("3", "Display services and network", "L400OPS"),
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
                ("5", "Display installed services", "L400OPS"),
                ("6", "Display support report", "L400OPS OP(SUPPORT)"),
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
    fn may_install(&self) -> bool {
        self.session.uses_runtime() && self.session.snapshot().user_profile == "QSECOFR"
    }
    fn refresh_selection(&mut self) -> bool {
        let input = self.command_input.value.trim();
        if let Some(menu) = &self.custom
            && !input.is_empty()
            && input != "90"
            && input.bytes().all(|b| b.is_ascii_digit())
            && Menu::load(&self.session, &menu.name, Some(&menu.id)).as_ref() != Some(menu)
        {
            self.session.set_last_message(
                "CPF9802 Menu changed or authority insufficient. Reopen with GO.",
            );
            self.custom = None;
            self.kind = "MAIN".into();
            self.command_input.clear();
            return false;
        }
        true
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
                .filter(|item| !item.2.is_empty())
                .map(|item| item.2.to_string())
        } else {
            Some(value.to_string())
        }
    }
    fn route_command(&self, command: &str) -> ScreenResult {
        let Ok(tokens) = crate::cl_parser::checked_command(command) else {
            return ScreenResult::with_data(ScreenId::CommandLine, command);
        };
        // Use the same selections as command entry, without pushing a blank
        // command screen between a valid menu option and its parent.
        match super::cmd_line::selection_route(command, &tokens, &self.session) {
            Ok(Some(route)) => return route,
            Err(_) => return ScreenResult::with_data(ScreenId::CommandLine, command),
            Ok(None) => {}
        }
        let uppercase = command.to_uppercase();
        if tokens
            .first()
            .is_some_and(|token| token.eq_ignore_ascii_case("GO"))
            && let Some(route) = menu_route(&tokens[1..], self.session.uses_runtime())
        {
            return route;
        }
        match uppercase.as_str() {
            "SIGNOFF" => ScreenResult::goto(ScreenId::SignOn),
            "WRKSAVF" if self.session.uses_runtime() => ScreenResult::goto(ScreenId::SaveFiles),
            "SAVOBJ"
            | "SAVLIB"
            | "DSPSAVF"
            | "RSTOBJ"
            | "RSTLIB"
            | "L400JRNRCV OP(LIST)"
            | "L400JRNRCV OP(POINTS)"
            | "L400JRNRCV OP(RECOVER)" => ScreenResult::with_data(ScreenId::CommandPrompt, command),
            "WRKOBJ" => ScreenResult::goto(ScreenId::ObjectBrowser),
            "WRKACTJOB" => ScreenResult::goto(ScreenId::WorkManagement),
            "WRKJOBQ" => ScreenResult::goto(ScreenId::WrkJobQueue),
            "DSPDTAQ" => ScreenResult::with_data(ScreenId::DataQueueViewer, command),
            "CMD" => ScreenResult::goto(ScreenId::CommandLine),
            "SBMJOB" => ScreenResult::goto(ScreenId::SubmitJob),
            "STRPDM" => ScreenResult::goto(ScreenId::PdmBrowser),
            "STRSQL" => ScreenResult::goto(ScreenId::StrSql),
            "PWRDWNSYS" => ScreenResult::goto(ScreenId::PowerDown),
            "WRKSYSSTS"
            | "DSPCMD"
            | "WRKCMD"
            | "L400OPS"
            | "L400OPS OP(STATUS)"
            | "L400OPS OP(EVENTS)"
            | "L400OPS OP(SUPPORT)" => ScreenResult::with_data(ScreenId::SystemPanel, command),
            "WRKUSRPRF" => ScreenResult::goto(ScreenId::UserProfiles),
            "WRKWTR" | "L400DSPWTR" => ScreenResult::with_data(ScreenId::Writers, command),
            "WRKOUTQ" if self.session.uses_runtime() => {
                ScreenResult::with_data(ScreenId::OutputQueues, command)
            }
            "WRKSPLF" | "WRKOUTQ" => ScreenResult::with_data(ScreenId::SpoolOutq, command),
            "DSPMSG" => ScreenResult::goto(ScreenId::MessageQueue),
            "WRKSBS" | "DSPSBS" => ScreenResult::with_data(ScreenId::BatchRegistry, command),
            "SNDPGMMSG TOMSGQ(QSYS/QSYSOPR)" => {
                ScreenResult::with_data(ScreenId::CommandPrompt, command)
            }
            _ if uppercase.starts_with("DSPMSG ") && self.session.uses_runtime() => {
                ScreenResult::with_data(ScreenId::MessageQueue, command)
            }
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
    fn prompt_submitted(&mut self) {
        self.command_input.clear();
        self.retrieve_index = 0;
    }

    #[cfg(feature = "terminal-5250")]
    fn device_fields(&mut self, area: ratatui::layout::Rect) -> Vec<crate::app::block::Input> {
        if self.install_pending {
            return Vec::new();
        }
        vec![crate::app::block::Input::command(
            area,
            &self.command_input.value,
            self.command_input.cursor,
        )]
    }

    #[cfg(feature = "terminal-5250")]
    fn device_edit(&mut self, _id: usize, value: Option<&str>, _focus: bool) {
        if let Some(value) = value {
            self.command_input.clear();
            self.command_input.value = value.into();
            self.command_input.cursor = value.len();
        }
    }

    fn take_order_action(&mut self) -> Option<OrderAction> {
        self.order_action.take()
    }
    fn finish_order_action(&mut self, result: Result<String, String>) {
        self.order_result = Some(result.map_err(|message| {
            message
                .chars()
                .take(1024)
                .map(|c| if c.is_ascii_graphic() { c } else { ' ' })
                .collect()
        }));
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, &self.kind, self.title());
        if self.install_pending {
            for (index, text) in [
                "Create library ORDAPP with sample customers, articles and stock?",
                "This compiles the sources on this system. Allow several minutes.",
                "An existing library cannot be replaced. A failed install can leave",
                "a partial library. Review it before taking further action.",
                "Operators need separate grants to use the application.",
                "",
                "F10=Create    F12=Cancel    F3=Sign off",
            ]
            .iter()
            .enumerate()
            {
                classic::line(frame, area, 5 + index as u16, 4, *text, STYLE_NORMAL);
            }
            return;
        }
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
        if let Some(result) = &self.order_result {
            let (text, style) = match result {
                Ok(text) => (text, STYLE_NORMAL),
                Err(text) => (text, STYLE_ERROR),
            };
            frame.render_widget(
                ratatui::widgets::Paragraph::new(text.as_str())
                    .style(style)
                    .wrap(ratatui::widgets::Wrap { trim: true }),
                ratatui::layout::Rect::new(
                    area.x + 2,
                    area.y + 11,
                    area.width.saturating_sub(4),
                    area.height.saturating_sub(17),
                ),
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
        if self.install_pending {
            match key.code {
                KeyCode::F(10) if self.may_install() => {
                    self.install_pending = false;
                    self.order_action = Some(OrderAction::Install);
                    self.order_result = Some(Ok("Installing ORDAPP. Please wait...".into()));
                }
                KeyCode::F(12) | KeyCode::Esc => self.install_pending = false,
                KeyCode::F(3) => return ScreenResult::goto(ScreenId::SignOn),
                _ => {}
            }
            return ScreenResult::none();
        }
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
            KeyCode::F(4) | KeyCode::Enter if !self.refresh_selection() => ScreenResult::none(),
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
                if self.kind == "ORDAPP" {
                    self.order_result = None;
                    match self.command_input.value.trim() {
                        "1" => self.order_action = Some(OrderAction::Enter),
                        "9" if self.may_install() => self.install_pending = true,
                        _ => {}
                    }
                    if self.order_action.is_some() || self.install_pending {
                        self.command_input.clear();
                        return ScreenResult::none();
                    }
                }
                let Some(command) = self.selected_command() else {
                    if !self.command_input.value.trim().is_empty() {
                        self.session
                            .set_last_message("CPF0006 Selection not valid.");
                    }
                    return ScreenResult::none();
                };
                let prompt = self.custom.is_some()
                    && self
                        .command_input
                        .value
                        .trim()
                        .bytes()
                        .all(|c| c.is_ascii_digit())
                    && command
                        .split_whitespace()
                        .next()
                        .is_some_and(|s| s.eq_ignore_ascii_case("CALL"));
                self.retrieve_index = 0;
                self.command_input.clear();
                if prompt {
                    // A visible confirmation is mandatory for saved program calls.
                    return ScreenResult::with_data(ScreenId::CommandPrompt, command);
                }
                self.session.remember_command(&command);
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
    fn installed_actions_never_use_a_refreshable_panel() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700100, root.path().join("never-connected.sock"));
        let menu = MainMenu::command_menu("COMM", session);
        for cmd in [
            "L400OPS",
            "L400OPS OP(STATUS)",
            "L400OPS OP(EVENTS)",
            "L400OPS OP(SUPPORT)",
        ] {
            assert_eq!(menu.route_command(cmd).next, Some(ScreenId::SystemPanel));
        }
        assert_eq!(
            menu.route_command("L400OPS OP(ENDSSH) CONFIRM(*YES)").next,
            Some(ScreenId::CommandLine)
        );
    }
    #[test]
    fn operator_tasks_route_without_sending_or_resolving_a_message() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700123, root.path().join("unused.sock"));
        let mut general = MainMenu::command_menu("GENERAL", session.clone());
        general.command_input.value = "10".into();
        let route = general.handle_key(key(KeyCode::Enter));
        assert_eq!(route.next, Some(ScreenId::CommandMenu));
        assert_eq!(route.data.as_deref(), Some("OPERATOR"));
        let mut menu = MainMenu::command_menu("OPERATOR", session);
        for (i, id) in [
            ScreenId::MessageQueue,
            ScreenId::MessageQueue,
            ScreenId::MessageQueue,
            ScreenId::CommandPrompt,
            ScreenId::WorkManagement,
            ScreenId::BatchRegistry,
            ScreenId::WrkJobQueue,
            ScreenId::OutputQueues,
            ScreenId::Writers,
            ScreenId::SystemPanel,
            ScreenId::CommandMenu,
            ScreenId::SystemPanel,
        ]
        .into_iter()
        .enumerate()
        {
            menu.command_input.value = (i + 1).to_string();
            let route = menu.handle_key(key(KeyCode::Enter));
            assert_eq!(route.next, Some(id), "option {}", i + 1);
            if i <= 3 {
                assert!(route.data.unwrap().contains("QSYS/QSYSOPR"));
            }
        }
    }
    #[test]
    fn recovery_menu_prompts_before_every_operation() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700102, root.path().join("unused.sock"));
        let mut menu = MainMenu::command_menu("BACKUP", session);
        assert_eq!(menu.title(), "Save and Restore");
        menu.command_input.value = "1".into();
        assert_eq!(
            menu.handle_key(key(KeyCode::Enter)).next,
            Some(ScreenId::SaveFiles)
        );
        for (i, command) in [
            "SAVOBJ",
            "SAVLIB",
            "DSPSAVF",
            "RSTOBJ",
            "RSTLIB",
            "L400JRNRCV OP(LIST)",
            "L400JRNRCV OP(POINTS)",
            "L400JRNRCV OP(RECOVER)",
        ]
        .iter()
        .enumerate()
        {
            menu.command_input.value = (i + 2).to_string();
            let result = menu.handle_key(key(KeyCode::Enter));
            assert_eq!(result.next, Some(ScreenId::CommandPrompt));
            assert_eq!(result.data.as_deref(), Some(*command));
        }
    }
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
    fn orders_start_only_after_selection_and_install_requires_confirmation() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700102, root.path().join("not-connected.sock"));
        let mut menu = MainMenu::command_menu("USER", session.clone());
        menu.handle_key(key(KeyCode::Char('4')));
        assert_eq!(
            menu.handle_key(key(KeyCode::Enter)).data.as_deref(),
            Some("ORDAPP")
        );
        let mut menu = MainMenu::command_menu("ORDAPP", session);
        menu.handle_key(key(KeyCode::Char('1')));
        assert_eq!(menu.take_order_action(), None);
        assert_eq!(menu.handle_key(key(KeyCode::F(4))).next, None);
        assert_eq!(menu.handle_key(key(KeyCode::Enter)).next, None);
        assert_eq!(menu.take_order_action(), Some(OrderAction::Enter));
        assert_eq!(menu.take_order_action(), None);
        for action in [KeyCode::F(12), KeyCode::F(10)] {
            menu.handle_key(key(KeyCode::Char('9')));
            menu.handle_key(key(KeyCode::Enter));
            menu.handle_key(key(KeyCode::Enter));
            assert_eq!(menu.take_order_action(), None);
            menu.handle_key(key(action));
            assert_eq!(
                menu.take_order_action(),
                (action == KeyCode::F(10)).then_some(OrderAction::Install)
            );
        }
        menu.finish_order_action(Err("bad\u{1b}[0m\r\nmessage".into()));
        assert_eq!(menu.order_result, Some(Err("bad [0m  message".into())));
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
