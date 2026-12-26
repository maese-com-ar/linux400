use anyhow::Result;
use crossterm::event::KeyEvent;
use ratatui::{Frame, Terminal, layout::Rect};

#[cfg(feature = "terminal-5250")]
pub mod block;

use crate::screens::admin_views::AdminCommandView;
use crate::screens::cmd_line::CommandLine;
use crate::screens::dsp_log::DspLog;
use crate::screens::dsp_pfm::DspPfm;
use crate::screens::dsp_policy::DspPolicy;
use crate::screens::dtaq_viewer::DataQueueViewer;
use crate::screens::install_summary::InstallSummary;
use crate::screens::main_menu::MainMenu;
use crate::screens::object_authority::ObjectAuthority;
use crate::screens::object_browser::ObjectBrowser;
use crate::screens::object_detail::ObjectDetail;
use crate::screens::pdm_browser::PdmBrowser;
use crate::screens::power_down::PowerDownSystem;
use crate::screens::ptf_maintenance::PtfMaintenanceScreen;
use crate::screens::sign_on::SignOnScreen;
use crate::screens::str_seu::StrSeu;
use crate::screens::str_sql::StrSql;
use crate::screens::submit_job::SubmitJob;
use crate::screens::support_report::SupportReport;
use crate::screens::system_panel::SystemPanel;
use crate::screens::work_mgmt::WorkManagement;
use crate::screens::wrk_job::WrkJob;
use crate::screens::wrk_lib::WrkLib;
use crate::screens::wrk_mbr_pdm::WrkMbrPdm;
use crate::screens::wrk_sysval::WrkSysVal;
use crate::screens::wrk_usrprf::WrkUsrPrf;
use crate::screens::{Screen, ScreenId, with_screen_area_override};
use crate::session::SessionContext;
use crate::widgets::status_bar::StatusBar;

/// Maximum navigation stack depth to prevent unbounded growth.
const MAX_NAV_STACK: usize = 16;

fn display_area(viewport: Rect) -> Option<Rect> {
    if viewport.width < 80 || viewport.height < 24 {
        return None;
    }
    let (width, height) = if viewport.width >= 132 && viewport.height >= 27 {
        (132, 27)
    } else {
        (80, 24)
    };
    Some(Rect::new(
        viewport.x + (viewport.width - width) / 2,
        viewport.y + (viewport.height - height) / 2,
        width,
        height,
    ))
}

fn local_debug_key(key: KeyEvent, usable: bool) -> Option<KeyEvent> {
    let key = crate::keyboard::translate(key)?;
    (usable
        || matches!(
            key.code,
            crossterm::event::KeyCode::F(3)
                | crossterm::event::KeyCode::F(12)
                | crossterm::event::KeyCode::Esc
        ))
    .then_some(key)
}

/// A navigation entry in the screen stack.
struct NavEntry {
    screen: Box<dyn Screen>,
    screen_id: ScreenId,
    data: Option<String>,
}

pub struct App {
    current_screen: Box<dyn Screen>,
    current_screen_id: ScreenId,
    current_screen_data: Option<String>,
    should_exit: bool,
    account_terminal: bool,
    help_visible: bool,
    help_page: usize,
    /// Navigation stack for back-navigation (LIFO).
    /// Each entry records the screen we came from and the data it was created with.
    nav_stack: Vec<NavEntry>,
    session: SessionContext,
    reader: crate::terminal_input::Reader,
}

impl App {
    pub fn new() -> Self {
        // Check boot mode - show install summary if mode is "install"
        let boot_mode = crate::screens::install_summary::detect_boot_mode();
        let (screen, screen_id) = if boot_mode == "install" {
            (
                Box::new(InstallSummary::new()) as Box<dyn Screen>,
                ScreenId::InstallSummary,
            )
        } else {
            (
                Box::new(SignOnScreen::new()) as Box<dyn Screen>,
                ScreenId::SignOn,
            )
        };

        Self {
            current_screen: screen,
            current_screen_id: screen_id,
            current_screen_data: None,
            should_exit: false,
            account_terminal: false,
            help_visible: false,
            help_page: 0,
            nav_stack: Vec::new(),
            session: SessionContext::new(std::process::id() as u64),
            reader: crate::terminal_input::Reader::default(),
        }
    }

    /// getty/login or sshd has already changed to the enrolled operator's UID.
    /// Never select a profile from an environment variable or a client argument.
    pub fn installed_account() -> Result<Self> {
        let uid = l400::identity::current_uid();
        anyhow::ensure!(
            uid >= 1000
                && uid == unsafe { libc::getuid() }
                && std::fs::read_to_string("/etc/l400/installed")? == "installed-pg19\n"
                && l400::identity::current_groups()?
                    .iter()
                    .any(|g| g == "L400USERS"),
            "An enrolled operator is required."
        );
        let account =
            l400::identity::user_name(uid)?.ok_or_else(|| anyhow::anyhow!("Unknown operator."))?;
        let mut app = Self::new();
        app.open_account(&account)?;
        Ok(app)
    }

    fn open_account(&mut self, account: &str) -> Result<()> {
        anyhow::ensure!(
            self.current_screen_id == ScreenId::SignOn
                && self.session.uses_runtime()
                && (1..=10).contains(&account.len())
                && account.as_bytes()[0].is_ascii_lowercase()
                && account
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                && !matches!(account, "qsecofr" | "root"),
            "Invalid terminal or profile."
        );
        self.switch_screen(ScreenId::MainMenu, Some(account.to_ascii_uppercase()));
        anyhow::ensure!(
            self.current_screen_id == ScreenId::MainMenu,
            "Runtime refused the operator identity."
        );
        self.account_terminal = true;
        Ok(())
    }

    pub fn run<T>(&mut self, terminal: &mut Terminal<T>) -> Result<()>
    where
        T: ratatui::backend::Backend,
        T::Error: std::error::Error + Send + Sync + 'static,
    {
        loop {
            if self.should_exit {
                break;
            }

            terminal.draw(|frame| self.render(frame))?;

            self.handle_events()?;

            if let Some(arguments) = self.current_screen.take_runtime_call() {
                let result = self
                    .session
                    .call_runtime_display(&arguments, &mut |image, help| {
                        crate::runtime_display::drive(
                            terminal,
                            || self.reader.read(),
                            image,
                            help,
                            false,
                        )
                    });
                self.current_screen.finish_runtime_call(result);
            }
            if let Some(action) = self.current_screen.take_order_action() {
                terminal.draw(|frame| self.render(frame))?;
                let size = terminal.size()?;
                let wide = size.width >= 132 && size.height >= 27;
                let mut dialog =
                    crate::runtime_display::OrderDialog::new(terminal, || self.reader.read());
                let result = self.session.order_action(action, wide, &mut dialog);
                self.current_screen.finish_order_action(result);
            }
            if let Some(request) = self.current_screen.take_local_debug_request() {
                let result = l400_source_tools::debugger::dialog::run(request, |panel| {
                    let mut usable = false;
                    terminal
                        .draw(|frame| {
                            let viewport = frame.area();
                            frame.render_widget(
                                ratatui::widgets::Block::default()
                                    .style(crate::style::STYLE_NORMAL),
                                viewport,
                            );
                            if let Some(area) = display_area(viewport) {
                                usable = true;
                                frame.render_widget(panel, area);
                            } else {
                                crate::screens::classic::line(
                                    frame,
                                    viewport,
                                    0,
                                    0,
                                    "Local debugger requires 80x24; F12=Return/Stop.",
                                    crate::style::STYLE_NORMAL,
                                );
                            }
                        })
                        .map_err(|error| format!("Local debugger display: {error}"))?;
                    loop {
                        match self
                            .reader
                            .read()
                            .map_err(|error| format!("Local debugger input: {error}"))?
                        {
                            crossterm::event::Event::Key(key) => {
                                if let Some(key) = local_debug_key(key, usable) {
                                    return Ok(Some(key));
                                }
                            }
                            crossterm::event::Event::Resize(_, _) => {
                                return Ok(Some(KeyEvent::from(crossterm::event::KeyCode::Null)));
                            }
                            _ => {}
                        }
                    }
                });
                self.current_screen.finish_local_debug(result);
            }
        }

        Ok(())
    }

    /// Render the fixed-size Linux/400 screen inside the terminal viewport.
    pub fn render(&mut self, frame: &mut Frame) {
        use crate::screens::classic;
        use crate::style::*;
        let viewport = frame.area();
        frame.render_widget(
            ratatui::widgets::Block::default().style(STYLE_NORMAL),
            viewport,
        );
        let Some(area) = display_area(viewport) else {
            classic::line(
                frame,
                viewport,
                0,
                0,
                "Display requires at least 80 columns and 24 rows.",
                STYLE_NORMAL,
            );
            return;
        };
        let content = Rect::new(area.x, area.y, area.width, area.height - 1);
        if self.help_visible {
            classic::title(frame, content, "", "Help");
            let mut lines = self.current_screen.contextual_help();
            // Command and parameter errors may already have more specific
            // help. Otherwise explain a visible CPF without opening a new job.
            if self.current_screen_id != ScreenId::SignOn
                && !lines.first().is_some_and(|line| line.starts_with("CPF"))
            {
                let diagnostic = crate::widgets::diagnostic::help;
                let mut detail = diagnostic(
                    self.current_screen.displayed_status().unwrap_or_default(),
                    false,
                );
                if detail.is_empty()
                    && let Some(last) = self.session.snapshot().last_message
                {
                    detail = diagnostic(&last, false);
                    if !detail.is_empty() {
                        detail.insert(0, "Status line".into());
                    }
                }
                if !detail.is_empty() {
                    detail.push(String::new());
                    lines.splice(..0, detail);
                }
            }
            let rows = crate::widgets::text::wrapped_rows(
                lines.iter().map(String::as_str),
                usize::from(content.width - 4),
            );
            let size = usize::from(content.height - 6);
            let pages = rows.len().div_ceil(size).max(1);
            self.help_page = self.help_page.min(pages - 1);
            classic::line(
                frame,
                content,
                content.height - 2,
                2,
                format!(
                    "F12=Return   PgUp/PgDn   Page {}/{}",
                    self.help_page + 1,
                    pages
                ),
                STYLE_HELP,
            );
            for (index, text) in rows
                .into_iter()
                .skip(self.help_page * size)
                .take(size)
                .enumerate()
            {
                classic::line(frame, content, 4 + index as u16, 2, text, STYLE_NORMAL);
            }
        } else {
            with_screen_area_override(content, || self.current_screen.render(frame));
        }
        StatusBar::new(self.session.clone())
            .render(frame, Rect::new(area.x, area.bottom() - 1, area.width, 1));
    }

    fn handle_events(&mut self) -> Result<()> {
        use crossterm::event::Event;

        if let Some(event) = self.reader.poll(std::time::Duration::from_millis(100))? {
            match event {
                Event::Key(key) => {
                    self.handle_key(key);
                }
                Event::Mouse(_) => {}
                Event::Resize(_, _) => {
                    let _ = self
                        .current_screen
                        .handle_key(KeyEvent::from(crossterm::event::KeyCode::Null));
                }
                Event::FocusGained => {}
                Event::FocusLost => {}
                Event::Paste(value) => {
                    for c in value.chars().filter(|c| !c.is_control()) {
                        self.handle_key(KeyEvent::from(crossterm::event::KeyCode::Char(c)));
                    }
                }
            }
        }

        Ok(())
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        use crossterm::event::KeyCode;
        let Some(key) = crate::keyboard::translate(key) else {
            return;
        };
        if self.help_visible {
            match key.code {
                KeyCode::PageDown => self.help_page = self.help_page.saturating_add(1),
                KeyCode::PageUp => self.help_page = self.help_page.saturating_sub(1),
                _ => (),
            }
            if matches!(
                key.code,
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc | KeyCode::Enter
            ) {
                self.help_visible = false;
            }
            return;
        }
        if key.code == KeyCode::F(1) {
            self.help_page = 0;
            self.help_visible = true;
            return;
        }
        let submitting = key.code == KeyCode::Enter && self.current_screen.prompt_open();
        let result = self.current_screen.handle_key(key);
        // Keep the original menu input through cancellation or a failed
        // field validation. Once dispatched, F9 recalls the full command.
        if submitting
            && !self.current_screen.prompt_open()
            && let Some(parent) = self.nav_stack.last_mut()
        {
            parent.screen.prompt_submitted();
        }

        match result.next {
            Some(ScreenId::Back) => {
                self.navigate_back();
            }
            Some(next) => {
                if self
                    .nav_stack
                    .last()
                    .is_some_and(|entry| entry.screen_id == next && entry.data == result.data)
                    || matches!(key.code, KeyCode::F(12) | KeyCode::Esc)
                        && !self.nav_stack.is_empty()
                        && matches!(
                            next,
                            ScreenId::MainMenu
                                | ScreenId::PdmBrowser
                                | ScreenId::CommandMenu
                                | ScreenId::WrkMbrPdm
                        )
                {
                    self.navigate_back();
                } else {
                    self.switch_screen(next, result.data);
                }
            }
            None => {}
        }
    }

    /// Navigate back to the previous screen in the stack.
    fn navigate_back(&mut self) {
        if let Some(entry) = self.nav_stack.pop() {
            self.current_screen_id = entry.screen_id;
            self.current_screen_data = entry.data;
            self.current_screen = entry.screen;
            let result = self.current_screen.activate();
            if let Some(next) = result.next {
                self.switch_screen(next, result.data);
            }
        }
        // If stack is empty, stay on current screen.
    }

    fn switch_screen(&mut self, next: ScreenId, data: Option<String>) {
        let origin = self.current_screen_id;

        if matches!(next, ScreenId::SignOn | ScreenId::Exit) {
            self.session.sign_off();
            self.nav_stack.clear();
            if self.account_terminal || next == ScreenId::Exit {
                self.should_exit = true;
                return;
            }
        }

        let mut target = next;
        let mut target_data = data.clone();
        let signing_on = next == ScreenId::MainMenu && origin == ScreenId::SignOn && data.is_some();
        if signing_on {
            let value = data.as_deref().unwrap_or_default();
            let options = serde_json::from_str::<serde_json::Value>(value).ok();
            let user = options
                .as_ref()
                .and_then(|o| o["user"].as_str())
                .unwrap_or(value);
            if let Err(error) = self.session.sign_on(user) {
                self.session.sign_off();
                self.current_screen = Box::new(SignOnScreen::with_message(error));
                self.current_screen_id = ScreenId::SignOn;
                return;
            }
            self.nav_stack.clear();
            target_data = self.session.snapshot().initial_menu;
            if let Some(options) = options {
                if let Some(library) = options["library"].as_str()
                    && let Err(error) = self.session.change_current_library(library)
                {
                    self.session.sign_off();
                    self.current_screen = Box::new(SignOnScreen::with_message(error));
                    self.current_screen_id = ScreenId::SignOn;
                    return;
                }
                if let Some(menu) = options["menu"].as_str().filter(|m| *m != "*INL") {
                    if menu != "MAIN" {
                        target = ScreenId::CommandMenu;
                    }
                    target_data = Some(menu.into());
                }
                if let Some(program) = options["program"]
                    .as_str()
                    .filter(|p| !p.is_empty() && *p != "*NONE")
                {
                    self.current_screen =
                        self.create_screen(target, target_data.clone(), Some(origin));
                    self.current_screen_id = target;
                    self.current_screen_data = target_data;
                    self.switch_screen(ScreenId::CommandLine, Some(format!("CALL PGM({program})")));
                    return;
                }
            }
        }
        let new_screen = self.create_screen(target, target_data.clone(), Some(origin));
        let previous_screen = std::mem::replace(&mut self.current_screen, new_screen);
        if next != ScreenId::SignOn && !signing_on {
            self.nav_stack.push(NavEntry {
                screen: previous_screen,
                screen_id: origin,
                data: self.current_screen_data.clone(),
            });
            if self.nav_stack.len() > MAX_NAV_STACK {
                self.nav_stack.remove(0);
            }
        }
        self.current_screen_id = target;
        self.current_screen_data = target_data;

        let initial = self.current_screen.activate();
        if let Some(next) = initial.next {
            self.switch_screen(next, initial.data);
        }
    }

    fn create_screen(
        &self,
        screen_id: ScreenId,
        data: Option<String>,
        origin: Option<ScreenId>,
    ) -> Box<dyn Screen> {
        match screen_id {
            ScreenId::SignOn => Box::new(SignOnScreen::new()),
            ScreenId::MainMenu | ScreenId::CommandMenu => Box::new(MainMenu::command_menu(
                data.as_deref().unwrap_or("MAIN"),
                self.session.clone(),
            )),
            ScreenId::PowerDown => {
                let parts: Vec<&str> = data
                    .as_deref()
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect();
                let option = parts
                    .iter()
                    .find(|p| p.starts_with("OPTION("))
                    .and_then(|p| p.strip_prefix("OPTION("))
                    .and_then(|p| p.strip_suffix(')'))
                    .unwrap_or("POWEROFF")
                    .to_string();
                let confirm = parts
                    .iter()
                    .find(|p| p.starts_with("CONFIRM("))
                    .and_then(|p| p.strip_prefix("CONFIRM("))
                    .and_then(|p| p.strip_suffix(')'))
                    .unwrap_or("*NO")
                    .to_string();
                Box::new(PowerDownSystem::with_option(
                    self.session.clone(),
                    option,
                    confirm,
                ))
            }
            ScreenId::WorkManagement => Box::new(WorkManagement::with_command(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::InteractiveJobs => Box::new(crate::screens::interactive_jobs::Jobs::new(
                self.session.clone(),
                data.as_deref()
                    .unwrap_or(crate::screens::interactive_jobs::LIST),
            )),
            ScreenId::WrkJob => Box::new(WrkJob::selected(
                data.as_deref().unwrap_or_default(),
                self.session.clone(),
            )),
            ScreenId::SaveFiles => Box::new(crate::screens::save_files::SaveFiles::new(
                self.session.clone(),
            )),
            ScreenId::JournalReceivers => {
                Box::new(crate::screens::journal_receivers::Receivers::new(
                    self.session.clone(),
                    data.as_deref().unwrap_or_default(),
                ))
            }
            ScreenId::JournalRecovery => Box::new(CommandLine::journal_recovery(
                self.session.clone(),
                data.as_deref().unwrap_or_default(),
            )),
            ScreenId::WrkJobQueue => Box::new(crate::screens::wrk_jobq::WrkJobQueue::new(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::WrkLib => Box::new(WrkLib::with_selection(self.session.clone(), data)),
            ScreenId::ObjectBrowser => {
                if self.session.uses_runtime()
                    && let Some(filter) = data
                        .as_deref()
                        .filter(|text| text.contains(char::is_whitespace))
                        .and_then(ObjectBrowser::query)
                {
                    Box::new(ObjectBrowser::with_filter(filter, self.session.clone()))
                } else if let Some(library) = data {
                    Box::new(ObjectBrowser::for_library(library, self.session.clone()))
                } else {
                    Box::new(ObjectBrowser::with_session(self.session.clone()))
                }
            }
            ScreenId::DataQueueViewer => Box::new(DataQueueViewer::with_session(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::MessageQueue => Box::new(crate::screens::message_queue::MessageQueue::new(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::DspLog if self.session.uses_runtime() => {
                Box::new(SystemPanel::new("DSPLOG", self.session.clone()))
            }
            ScreenId::DspLog => Box::new(DspLog::new()),
            ScreenId::DspPolicy => Box::new(DspPolicy::with_command(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::DspPfm => Box::new(DspPfm::new(data.as_deref(), self.session.clone())),
            ScreenId::CommandLine => Box::new(CommandLine::with_command(
                self.session.clone(),
                data.as_deref(),
                false,
            )),
            ScreenId::CommandPrompt => Box::new(CommandLine::with_command(
                self.session.clone(),
                data.as_deref(),
                true,
            )),
            ScreenId::PdmBrowser => Box::new(PdmBrowser::with_library(self.session.clone(), data)),
            ScreenId::WrkMbrPdm => {
                let spec = data.as_deref().unwrap_or_default();
                let (parent, pattern) = spec
                    .rsplit_once('/')
                    .filter(|(parent, _)| parent.contains('/'))
                    .unwrap_or((spec, "*ALL"));
                let (library, file) = parse_library_file_spec(Some(parent), &self.session);
                Box::new(WrkMbrPdm::with_selection(
                    library,
                    file,
                    pattern.to_owned(),
                    self.session.clone(),
                ))
            }
            ScreenId::StrSeu | ScreenId::DisplaySource => {
                let (library, file, member) = parse_member_spec(data.as_deref(), &self.session);
                let origin = origin.unwrap_or(ScreenId::MainMenu);
                let return_data = if origin == ScreenId::WrkMbrPdm {
                    Some(format!("{library}/{file}"))
                } else {
                    None
                };
                Box::new(
                    StrSeu::from_member_spec_with_session(
                        &library,
                        &file,
                        &member,
                        origin,
                        return_data,
                        self.session.clone(),
                    )
                    .with_read_only(screen_id == ScreenId::DisplaySource),
                )
            }
            ScreenId::StrSql => {
                let context = data
                    .as_deref()
                    .map(|value| normalize_library_file_spec(value, &self.session));
                let origin = origin.unwrap_or(ScreenId::MainMenu);
                let return_data = if origin == ScreenId::WrkMbrPdm {
                    context.clone()
                } else {
                    None
                };
                Box::new(StrSql::with_session(
                    context,
                    origin,
                    return_data,
                    self.session.clone(),
                ))
            }
            ScreenId::SubmitJob => Box::new(SubmitJob::new(self.session.clone())),
            ScreenId::ObjectDetail => {
                Box::new(ObjectDetail::new(data.as_deref(), self.session.clone()))
            }
            ScreenId::ObjectAuthority => {
                Box::new(ObjectAuthority::new(data.as_deref(), self.session.clone()))
            }
            ScreenId::UserProfiles if self.session.uses_runtime() => Box::new(
                crate::screens::installed_profiles::InstalledProfiles::new(self.session.clone()),
            ),
            ScreenId::UserProfiles => Box::new(WrkUsrPrf::new()),
            ScreenId::WrkSysVal => Box::new(WrkSysVal::with_session(self.session.clone())),
            ScreenId::PolicyAudit => Box::new(AdminCommandView::policy_audit(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::WriterConfigure => Box::new(
                crate::screens::writer_config::WriterConfig::new(self.session.clone()),
            ),
            ScreenId::BatchRegistry => {
                Box::new(crate::screens::batch_registry::BatchRegistry::new(
                    data.as_deref(),
                    self.session.clone(),
                ))
            }
            ScreenId::Writers => Box::new(crate::screens::writers::WriterView::new(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::OutputQueues => Box::new(crate::screens::output_queues::OutputQueues::new(
                data.as_deref(),
                self.session.clone(),
            )),
            ScreenId::SpoolOutq => {
                if self.session.uses_runtime() {
                    Box::new(crate::screens::spool::SpoolView::new(
                        data.as_deref(),
                        self.session.clone(),
                    ))
                } else {
                    Box::new(AdminCommandView::spool_outq(
                        data.as_deref(),
                        self.session.clone(),
                    ))
                }
            }
            ScreenId::SystemPanel => Box::new(SystemPanel::new(
                data.unwrap_or_else(|| "WRKSYSSTS".to_string()),
                self.session.clone(),
            )),
            ScreenId::InstallSummary => Box::new(InstallSummary::new()),
            ScreenId::PtfMaintenance => Box::new(PtfMaintenanceScreen::new()),
            ScreenId::SupportReport if self.session.uses_runtime() => Box::new(SystemPanel::new(
                "L400OPS OP(SUPPORT)",
                self.session.clone(),
            )),
            ScreenId::SupportReport => Box::new(SupportReport::new()),
            ScreenId::Exit | ScreenId::Back => {
                // Exit is handled in switch_screen; Back is handled in handle_key.
                // This branch should not be reached.
                Box::new(MainMenu::with_session(self.session.clone()))
            }
        }
    }

    /// Current depth of the navigation stack (for testing).
    #[cfg(test)]
    pub fn nav_depth(&self) -> usize {
        self.nav_stack.len()
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

pub type AppResult<T> = anyhow::Result<T>;

fn normalize_library_file_spec(spec: &str, session: &SessionContext) -> String {
    let (library, file) = parse_library_file_spec(Some(spec), session);
    format!("{library}/{file}")
}

fn parse_library_file_spec(spec: Option<&str>, session: &SessionContext) -> (String, String) {
    let spec = spec.unwrap_or("").trim();
    if let Some((library, file)) = spec.split_once('/') {
        let library = library.trim().to_uppercase();
        let file = file.trim().to_uppercase();
        if !library.is_empty() && !file.is_empty() {
            return (library, file);
        }
    } else if !spec.is_empty() {
        return (session.snapshot().current_library, spec.to_uppercase());
    }

    (session.snapshot().current_library, "QCLSRC".to_string())
}

fn parse_member_spec(spec: Option<&str>, session: &SessionContext) -> (String, String, String) {
    let spec = spec.unwrap_or("").trim();
    let parts = spec
        .split('/')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();

    match parts.as_slice() {
        [library, file, member] => (
            library.to_uppercase(),
            file.to_uppercase(),
            member.to_uppercase(),
        ),
        [file, member] => (
            session.snapshot().current_library,
            file.to_uppercase(),
            member.to_uppercase(),
        ),
        [member] => (
            session.snapshot().current_library,
            "QCLSRC".to_string(),
            member.to_uppercase(),
        ),
        _ => (
            session.snapshot().current_library,
            "QCLSRC".to_string(),
            "NEWMBR.CLP".to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn f4_keeps_a_cancelled_command_but_consumes_the_menu_line_on_submit() {
        use super::*;
        use crate::screens::job_test_support::{server, status};
        use crossterm::event::KeyCode;
        let (_root, session, worker) = server(vec![status("CPF0000", "Library created")]);
        let mut app = App::new();
        app.session = session;
        app.current_screen_id = ScreenId::MainMenu;
        app.current_screen = Box::new(MainMenu::with_session(app.session.clone()));
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut value = |app: &mut App| -> String {
            terminal.draw(|frame| app.render(frame)).unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .as_chunks::<80>()
                .0
                .iter()
                .map(|line| line.iter().map(|c| c.symbol()).collect::<String>())
                .find_map(|s| s.trim().strip_prefix("===>").map(|v| v.trim().to_owned()))
                .unwrap()
        };
        for c in "CRTLIB".chars() {
            app.handle_key(KeyCode::Char(c).into());
        }
        app.handle_key(KeyCode::F(4).into());
        app.handle_key(KeyCode::Enter.into());
        assert!(app.current_screen.prompt_open());
        app.handle_key(KeyCode::F(12).into());
        assert_eq!(value(&mut app), "CRTLIB");
        app.handle_key(KeyCode::F(4).into());
        for c in "TESTLIB".chars() {
            app.handle_key(KeyCode::Char(c).into());
        }
        app.handle_key(KeyCode::Enter.into());
        assert!(!app.current_screen.prompt_open());
        app.handle_key(KeyCode::F(12).into());
        assert_eq!(value(&mut app), "");
        app.handle_key(KeyCode::F(9).into());
        assert!(value(&mut app).starts_with("CRTLIB LIB(TESTLIB)"));
        assert_eq!(worker.join().unwrap()[0].command, "CRTLIB");
    }

    #[test]
    fn f1_explains_the_visible_job_diagnostic_and_leaves_the_underlying_screen_intact() {
        use super::*;
        use crossterm::event::KeyCode;
        for (width, height) in [(80, 24), (132, 27)] {
            let mut app = App::new();
            app.current_screen_id = ScreenId::MainMenu;
            app.current_screen = Box::new(MainMenu::with_session(app.session.clone()));
            let mut terminal =
                Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            let mut draw = |app: &mut App| -> String {
                terminal.draw(|frame| app.render(frame)).unwrap();
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect()
            };
            app.session
                .set_last_message("CPF0001 SQLSTATE 42P01 (Session/NotSent): File not found");
            let initial = draw(&mut app);
            app.handle_key(KeyEvent::from(KeyCode::F(1)));
            let help = draw(&mut app);
            assert!(
                help.contains("Status line")
                    && help.contains("Cause:")
                    && help.contains("WRKOBJ")
                    && help.contains("QTEMP")
            );
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            assert_eq!(draw(&mut app), initial);
            app.session.set_last_message("CPF0000 Successful");
            app.handle_key(KeyEvent::from(KeyCode::F(1)));
            let cleared = draw(&mut app);
            assert!(!cleared.contains("Cause:") && !cleared.contains("42P01"));
        }
    }

    #[test]
    fn help_replaces_the_form_and_restores_pending_input_at_both_sizes() {
        use super::*;
        use crossterm::event::KeyCode;
        for (width, height) in [(80, 24), (132, 27)] {
            let mut app = App::new();
            app.current_screen = Box::new(SignOnScreen::new());
            let mut terminal =
                Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            let mut draw = |app: &mut App| -> String {
                terminal.draw(|frame| app.render(frame)).unwrap();
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect()
            };
            for c in "SYNTHTEST".chars() {
                app.handle_key(KeyEvent::from(KeyCode::Char(c)));
            }
            let form = draw(&mut app);
            assert!(form.contains("SYNTHTEST"));
            app.handle_key(KeyEvent::from(KeyCode::F(1)));
            let help = draw(&mut app);
            assert!(help.contains(" Help ") && help.contains(" F12=Return "));
            assert!(!help.contains("SYNTHTEST") && !help.contains("Program/procedure"));
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            assert_eq!(draw(&mut app), form);
        }
    }

    #[test]
    fn local_debug_keys_reject_execution_when_window_is_too_small() {
        use super::*;
        use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
        for code in [
            KeyCode::F(5),
            KeyCode::F(9),
            KeyCode::F(10),
            KeyCode::F(11),
            KeyCode::Enter,
        ] {
            assert!(local_debug_key(KeyEvent::from(code), false).is_none());
            assert_eq!(
                local_debug_key(KeyEvent::from(code), true).unwrap().code,
                code
            );
        }
        for code in [KeyCode::F(3), KeyCode::F(12), KeyCode::Esc] {
            assert_eq!(
                local_debug_key(KeyEvent::from(code), false).unwrap().code,
                code
            );
        }
        let mut release = KeyEvent::from(KeyCode::F(5));
        release.kind = KeyEventKind::Release;
        assert!(local_debug_key(release, true).is_none());
        assert_eq!(
            local_debug_key(KeyEvent::new(KeyCode::F(10), KeyModifiers::SHIFT), true)
                .unwrap()
                .code,
            KeyCode::F(22)
        );
    }

    #[test]
    fn local_debug_viewport_uses_same_fixed_geometry_and_rejects_small_windows() {
        use super::*;
        assert_eq!(display_area(Rect::new(0, 0, 79, 24)), None);
        assert_eq!(display_area(Rect::new(0, 0, 80, 23)), None);
        assert_eq!(
            display_area(Rect::new(0, 0, 80, 24)),
            Some(Rect::new(0, 0, 80, 24))
        );
        assert_eq!(
            display_area(Rect::new(0, 0, 132, 24)),
            Some(Rect::new(26, 0, 80, 24))
        );
        assert_eq!(
            display_area(Rect::new(7, 9, 200, 60)),
            Some(Rect::new(41, 25, 132, 27))
        );
    }

    use super::*;

    fn session_response(message: &str) -> l400::service::Response {
        l400::service::Response {
            session: Some(l400::service::SessionInfo {
                job_id: "12345678123456781234567812345678".into(),
                uid: l400::identity::current_uid(),
                profile: "QSECOFR".into(),
                current_library: "QGPL".into(),
                library_list: vec!["QTEMP".into(), "QGPL".into(), "QSYS".into()],
            }),
            ..crate::screens::job_test_support::status("CPF0000", message)
        }
    }

    #[test]
    fn installed_account_is_bound_to_the_session_and_exits_on_signoff() {
        use crate::screens::job_test_support::server;
        for profile in ["operone", "opertwo"] {
            let mut reply = session_response("Session context");
            reply.session.as_mut().unwrap().profile = "OPERONE".into();
            let (_dir, session, worker) = server(vec![reply]);
            let mut app = App::new();
            app.session = session;
            for denied in ["root", "qsecofr", "bad/profile", "", "1", "toolongname"] {
                assert!(app.open_account(denied).is_err());
            }
            let accepted = app.open_account(profile);
            if profile == "operone" {
                accepted.unwrap();
                assert_eq!(app.current_screen_id, ScreenId::MainMenu);
                assert_eq!(app.session.snapshot().user_profile, "OPERONE");
                app.switch_screen(ScreenId::SignOn, None);
                assert!(app.should_exit);
            } else {
                assert!(accepted.is_err());
                assert_eq!(app.current_screen_id, ScreenId::SignOn);
            }
            assert!(app.session.snapshot().runtime_job_id.is_none());
            assert_eq!(worker.join().unwrap()[0].command, "SESSION");
        }
    }

    #[test]
    fn sign_on_rejects_missing_profile_or_uid_mismatch_before_opening_menu() {
        use crate::screens::job_test_support::{server, status};
        let mut other_profile = session_response("Session context");
        other_profile.session.as_mut().unwrap().profile = "OTHER".into();
        let mut other_uid = session_response("Session context");
        other_uid.session.as_mut().unwrap().uid ^= 1;
        for reply in [
            status("CPF0000", "Session context"),
            other_profile,
            other_uid,
        ] {
            let (_dir, session, worker) = server(vec![reply]);
            let mut app = App::new();
            app.session = session;
            app.switch_screen(ScreenId::MainMenu, Some("QSECOFR".into()));
            assert_eq!(app.current_screen_id, ScreenId::SignOn);
            assert!(app.session.snapshot().runtime_job_id.is_none());
            assert_eq!(app.nav_depth(), 0);
            assert_eq!(worker.join().unwrap()[0].command, "SESSION");
        }
    }

    #[test]
    fn menu_job_details_revalidate_authority_and_never_acknowledge_on_navigation() {
        use crate::screens::job_test_support::{job, rows, server, status};
        use crossterm::event::KeyCode;
        use l400::scheduler::JobState;
        for (width, height) in [(80, 24), (132, 27)] {
            let mut view = job(77, JobState::Interrupted, Some(9001));
            view.result = Some("Interrupted".into());
            let (_dir, session, worker) = server(vec![
                session_response("Session context"),
                session_response("Library context changed"),
                rows(&[view]),
                status("CPF0001", "Revoked"),
            ]);
            let mut app = App::new();
            app.session = session;
            app.switch_screen(
                ScreenId::MainMenu,
                Some(r#"{"user":"QSECOFR","library":"QGPL","menu":"MAIN"}"#.into()),
            );
            for c in "WRKJOB JOB(77)".chars() {
                app.handle_key(KeyEvent::from(KeyCode::Char(c)));
            }
            app.handle_key(KeyEvent::from(KeyCode::Enter));
            assert_eq!(app.current_screen_id, ScreenId::WrkJob);
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            let mut draw = |app: &mut App| {
                term.draw(|frame| app.render(frame)).unwrap();
                term.backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
            };
            assert!(draw(&mut app).contains("WRKJOB Number 77"));
            app.handle_key(KeyEvent::from(KeyCode::F(1)));
            let help = draw(&mut app);
            assert!(help.contains("RCVJOB") && help.contains("after review."));
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            app.handle_key(KeyEvent::from(KeyCode::F(5)));
            let refreshed = draw(&mut app);
            assert!(refreshed.contains("Revoked") && !refreshed.contains("9001"));
            app.handle_key(KeyEvent::from(KeyCode::F(1)));
            assert!(!draw(&mut app).contains("RCVJOB"));
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            app.handle_key(KeyEvent::from(KeyCode::F(3)));
            assert_eq!(app.current_screen_id, ScreenId::CommandLine);
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            assert_eq!(app.current_screen_id, ScreenId::MainMenu);
            drop(app);
            let calls = worker.join().unwrap();
            assert_eq!(calls.len(), 4);
            assert!(
                calls[2..]
                    .iter()
                    .all(|r| r.command == "WRKJOB" && r.arguments == ["JOB(77)"])
            );
        }
    }

    #[test]
    fn menu_commands_use_one_authenticated_channel_and_show_runtime_results() {
        use crate::screens::job_test_support::server;
        use crossterm::event::KeyCode;
        let commands = [
            ("SESSION", "Session context"),
            (
                "CRTDTAARA DTAARA(QGPL/RCBOOT) TYPE(*CHAR) LEN(12) VALUE(ABCDEFGHIJKL)",
                "Data area created",
            ),
            ("RTVDTAARA DTAARA(QGPL/RCBOOT)", "ABCDEFGHIJKL"),
        ];
        let mut replies = vec![
            session_response("Session context"),
            session_response("Library context changed"),
        ];
        replies.extend(commands.iter().map(|(_, text)| session_response(text)));
        let (_dir, session, worker) = server(replies);
        let mut app = App::new();
        app.session = session;
        app.switch_screen(
            ScreenId::MainMenu,
            Some(r#"{"user":"QSECOFR","library":"QGPL","menu":"MAIN"}"#.into()),
        );
        for (command, result) in commands {
            assert_eq!(app.current_screen_id, ScreenId::MainMenu);
            for c in command.chars() {
                app.handle_key(KeyEvent::from(KeyCode::Char(c)));
            }
            app.handle_key(KeyEvent::from(KeyCode::Enter));
            assert_eq!(app.current_screen_id, ScreenId::CommandLine);
            for (width, height) in [(80, 24), (132, 27)] {
                let mut terminal =
                    Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
                terminal.draw(|frame| app.render(frame)).unwrap();
                let text: String = terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect();
                assert!(text.contains("Command Entry"));
                assert!(text.contains(&format!("CMD: {command}")));
                assert!(text.contains(&format!("CPF0000 {result}")));
                if command == "SESSION" {
                    assert!(text.contains("Profile: QSECOFR"));
                }
            }
            app.handle_key(KeyEvent::from(KeyCode::F(12)));
            assert_eq!(app.current_screen_id, ScreenId::MainMenu);
        }
        let requests = worker.join().unwrap();
        assert_eq!(
            requests
                .iter()
                .map(|r| r.command.as_str())
                .collect::<Vec<_>>(),
            ["SESSION", "CHGCURLIB", "SESSION", "CRTDTAARA", "RTVDTAARA"]
        );
        assert!(requests.iter().all(|r| r.structured));
    }

    #[test]
    fn message_operator_prompt_cancel_restores_instance_and_revalidates_same_session() {
        use crate::screens::job_test_support::{server, status};
        use crossterm::event::KeyCode;
        use l400::service::ResultTable;
        let response = || l400::service::Response {
            tables: vec![ResultTable {
                columns: [
                    "NUMBER",
                    "STATE",
                    "FROM_UID",
                    "FROM_PROFILE",
                    "FROM_JOB",
                    "TEXT",
                    "REPLY",
                    "ATTENDED",
                    "SEV",
                ]
                .map(String::from)
                .to_vec(),
                rows: vec![
                    vec![
                        "1",
                        "INFO",
                        "1000",
                        "SYNTHETIC",
                        "job-fixture",
                        "message-fixture",
                        "",
                        "NO",
                        "40",
                    ]
                    .into_iter()
                    .map(|s| Some(s.into()))
                    .collect(),
                ],
            }],
            ..status("CPF0000", "messages")
        };
        let (_root, session, worker) = server(vec![response(), response()]);
        let query = "DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY(1) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)";
        let mut app = App::new();
        app.session = session.clone();
        app.current_screen = Box::new(crate::screens::message_queue::MessageQueue::new(
            Some(query),
            session.clone(),
        ));
        app.current_screen_id = ScreenId::MessageQueue;
        app.current_screen_data = Some(query.into());
        let job = session.snapshot().runtime_job_id;
        app.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(app.current_screen_id, ScreenId::CommandPrompt);
        assert_eq!(app.nav_depth(), 1);
        app.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert_eq!(app.current_screen_id, ScreenId::MessageQueue);
        assert_eq!(app.nav_depth(), 0);
        assert_eq!(app.current_screen_data.as_deref(), Some(query));
        assert_eq!(session.snapshot().runtime_job_id, job);
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 2);
        for request in requests {
            assert_eq!(request.command, "DSPMSG");
            let fields = l400::cl::parse_fields(&request.arguments.join(" ")).unwrap();
            assert_eq!(fields["SEV"], "40");
            assert_eq!(fields["MSGKEY"], "1");
            assert_eq!(fields["ATTENDED"], "*NO");
        }
    }

    #[test]
    fn terminal_exit_releases_navigation_without_reopening_the_menu() {
        let mut app = App::new();
        app.session = SessionContext::with_runtime(931, "/invalid/unused".into());
        app.switch_screen(ScreenId::PowerDown, None);
        assert_eq!(app.nav_depth(), 1);
        app.switch_screen(ScreenId::Exit, None);
        assert!(app.should_exit);
        assert_eq!(app.nav_depth(), 0);
        assert_eq!(app.current_screen_id, ScreenId::PowerDown);
        assert_eq!(
            app.session.snapshot().last_message.as_deref(),
            Some("Signed off")
        );
    }

    #[test]
    fn back_navigation_restores_the_existing_screen() {
        struct Editor {
            value: String,
        }
        impl Screen for Editor {
            fn render(&mut self, frame: &mut Frame) {
                frame.render_widget(
                    ratatui::widgets::Paragraph::new(self.value.clone()),
                    frame.area(),
                );
            }
            fn handle_key(&mut self, key: KeyEvent) -> crate::screens::ScreenResult {
                if let crossterm::event::KeyCode::Char(c) = key.code {
                    self.value.push(c);
                }
                crate::screens::ScreenResult::none()
            }
        }
        let mut app = App::new();
        app.current_screen = Box::new(Editor {
            value: "Edited:".into(),
        });
        app.current_screen_id = ScreenId::CommandLine;
        app.handle_key(KeyEvent::from(crossterm::event::KeyCode::Char('A')));
        app.switch_screen(ScreenId::CommandMenu, Some("CMDOBJ".into()));
        app.navigate_back();
        app.handle_key(KeyEvent::from(crossterm::event::KeyCode::Char('B')));
        let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| app.current_screen.render(frame))
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(8, 0)].symbol(), "B");
    }

    #[test]
    fn navigation_stack_pops_through_five_levels() {
        let mut app = App::new();

        app.switch_screen(ScreenId::MainMenu, None);
        app.switch_screen(ScreenId::CommandMenu, Some("CMDOBJ".to_string()));
        app.switch_screen(ScreenId::CommandLine, None);
        app.switch_screen(ScreenId::ObjectBrowser, None);
        app.switch_screen(
            ScreenId::ObjectDetail,
            Some("DSPOBJD OBJ(QGPL/HELLO)".to_string()),
        );

        assert_eq!(app.nav_depth(), 5);

        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::ObjectBrowser);
        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::CommandLine);
        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::CommandMenu);
        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::MainMenu);
        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::SignOn);
    }

    #[test]
    fn back_navigation_preserves_screen_creation_data() {
        let mut app = App::new();
        app.switch_screen(ScreenId::MainMenu, None);
        app.switch_screen(ScreenId::ObjectBrowser, Some("QTEMP".to_string()));
        app.switch_screen(
            ScreenId::ObjectDetail,
            Some("DSPOBJD OBJ(QGPL/HELLO)".to_string()),
        );

        app.navigate_back();
        assert_eq!(app.current_screen_id, ScreenId::ObjectBrowser);
        assert_eq!(app.current_screen_data.as_deref(), Some("QTEMP"));
    }

    #[test]
    fn startup_constructs_under_500ms() {
        let start = std::time::Instant::now();
        let _app = App::new();
        assert!(start.elapsed() < std::time::Duration::from_millis(500));
    }

    #[test]
    fn navigation_stack_is_limited() {
        let mut app = App::new();
        for _ in 0..32 {
            app.switch_screen(ScreenId::CommandLine, None);
        }
        assert_eq!(app.nav_depth(), MAX_NAV_STACK);
    }
}
