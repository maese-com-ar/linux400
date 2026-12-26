mod prompt;
mod selection;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Text},
    widgets::Paragraph,
};
pub(super) use selection::selection_route;
use std::process::Command;

use crate::cl_parser::{extract_command_arg, tokenize_cl_command};
use crate::keyboard::{FieldAction, field_action};
use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::command_input::{EditMode, viewport};
use crate::widgets::help_bar::{HelpAction, HelpBar};

#[derive(Clone, Debug)]
struct PromptField {
    name: &'static str,
    value: String,
    required: bool,
    additional: bool,
}

fn parameter_choices(values: &str) -> Option<Vec<&str>> {
    if !values.contains(['|', ',']) {
        return None;
    }
    values
        .split(['|', ','])
        .map(|part| {
            let part = part.trim();
            let end = part.find(char::is_whitespace).unwrap_or(part.len());
            let (token, description) = part.split_at(end);
            if token.is_empty()
                || token.contains('/')
                || token.contains("..")
                || (!description.trim().is_empty() && !description.trim_start().starts_with('('))
            {
                None
            } else {
                Some(token)
            }
        })
        .collect()
}

pub struct CommandLine {
    mode: EditMode,
    command: String,
    history_index: usize,
    cursor_position: usize,
    output: Vec<String>,
    show_output: bool,
    session: SessionContext,
    prompt_command: Option<String>,
    prompt_fields: Vec<PromptField>,
    prompt_index: usize,
    prompt_cursor: usize,
    prompt_error: Option<String>,
    show_additional: bool,
    show_keywords: bool,
    prompt_page_size: usize,
    collect_parameters: bool,
    collected_parameters: Option<String>,
    protected_parameters: Vec<&'static str>,
    initial_command: bool,
    runtime_call: Option<Vec<String>>,
    standalone_prompt: bool,
    retention_query: Option<String>,
    pool_query: Option<String>,
    journal_query: Option<String>,
    output_scroll: usize,
    output_limit: usize,
    output_page_height: u16,
}

impl CommandLine {
    pub fn new() -> Self {
        Self::with_session(SessionContext::new(std::process::id() as u64))
    }

    pub fn with_session(session: SessionContext) -> Self {
        Self {
            mode: EditMode::default(),
            command: String::new(),
            history_index: 0,
            cursor_position: 0,
            output: Vec::new(),
            show_output: false,
            session,
            prompt_command: None,
            prompt_fields: Vec::new(),
            prompt_index: 0,
            prompt_cursor: 0,
            prompt_error: None,
            show_additional: false,
            show_keywords: false,
            prompt_page_size: 14,
            collect_parameters: false,
            collected_parameters: None,
            protected_parameters: Vec::new(),
            initial_command: false,
            runtime_call: None,
            standalone_prompt: false,
            retention_query: None,
            pool_query: None,
            journal_query: None,
            output_scroll: 0,
            output_limit: 0,
            output_page_height: 10,
        }
    }

    pub fn with_command(session: SessionContext, command: Option<&str>, prompt: bool) -> Self {
        let mut screen = Self::with_session(session);
        if let Some(command) = command {
            screen.command = command.into();
            screen.cursor_position = command.len();
            if prompt {
                screen.start_prompt();
                screen.standalone_prompt = true;
            } else {
                screen.initial_command = true;
            }
        }
        screen
    }

    /// Reopen a selected receiver with a protected source and fresh consent.
    pub fn journal_recovery(session: SessionContext, command: &str) -> Self {
        let mut screen = Self::with_command(session, Some(command), true);
        for field in &mut screen.prompt_fields {
            if matches!(field.name, "TOFILE" | "CONFIRM") {
                field.value.clear();
                field.required = true;
                field.additional = false;
            }
        }
        screen.protected_parameters = vec![
            "FILE", "LIB", "OP", "RCV", "RCVID", "ATUTC", "FROMID", "MAXENT",
        ];
        if let Some(index) = screen.prompt_fields.iter().position(|p| p.name == "TOFILE") {
            screen.focus_field(index);
        }
        screen
    }

    pub(super) fn parameter_collector(
        session: SessionContext,
        command: &str,
    ) -> Result<Self, String> {
        let mut screen = Self::with_command(session, Some(command), true);
        if screen.prompt_command.is_none() {
            return Err("Compiler parameter definition unavailable".into());
        }
        screen.collect_parameters = true;
        screen.protected_parameters = vec!["SRCFILE", "SRCMBR"];
        Ok(screen)
    }

    pub(super) fn take_parameters(&mut self) -> Option<String> {
        self.collected_parameters.take()
    }

    pub(super) fn parameter_error(&mut self, command: &str, error: String) {
        self.command = command.into();
        self.start_prompt();
        self.prompt_error = Some(error);
    }

    fn prompt_field_protected(&self) -> bool {
        self.prompt_fields
            .get(self.prompt_index)
            .is_some_and(|f| self.protected_parameters.contains(&f.name))
    }

    fn step_prompt_field(&mut self, previous: bool) {
        let count = self.prompt_fields.len();
        if count == 0 {
            return;
        }
        for _ in 0..count {
            self.prompt_index = if previous {
                (self.prompt_index + count - 1) % count
            } else {
                (self.prompt_index + 1) % count
            };
            if !self.prompt_field_protected()
                && (self.show_additional || !self.prompt_fields[self.prompt_index].additional)
            {
                break;
            }
        }
        self.prompt_cursor = self.prompt_fields[self.prompt_index].value.len();
    }

    fn execute_command(&mut self) -> ScreenResult {
        self.mode = EditMode::default();
        let cmd = self.command.trim().to_string();
        if cmd.is_empty() {
            return ScreenResult::none();
        }

        self.retention_query = None;
        self.pool_query = None;
        self.journal_query = None;
        self.output_scroll = 0;
        self.output_limit = 0;
        let tokens = match crate::cl_parser::checked_command(&cmd) {
            Ok(tokens) => tokens,
            Err(error) => {
                self.output = vec![error.to_string()];
                self.show_output = true;
                self.session.set_last_message(error.to_string());
                return ScreenResult::none();
            }
        };

        self.session.remember_command(&cmd);
        if let Some(route) = self.route_interactive_command(&cmd) {
            self.command.clear();
            self.cursor_position = 0;
            self.history_index = 0;
            return route;
        }

        self.output.clear();
        self.output.push(format!("CMD: {}", cmd));
        self.output.push("".to_string());

        if self.session.uses_runtime() {
            let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).ok();
            if tokens[0].eq_ignore_ascii_case("CALL")
                && fields.as_ref().is_some_and(|f| {
                    f.get("DSPMODE")
                        .is_some_and(|s| s.eq_ignore_ascii_case("*CHANNEL"))
                })
            {
                self.runtime_call = Some(tokens[1..].to_vec());
                self.output
                    .push("CALL pending on existing authenticated terminal channel".into());
                self.show_output = true;
                self.command.clear();
                self.cursor_position = 0;
                self.history_index = 0;
                return ScreenResult::none();
            }
            match self.session.execute_runtime(&tokens[0], &tokens[1..]) {
                Ok(response) => {
                    let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).ok();
                    let retention_plan = tokens[0].eq_ignore_ascii_case("L400RTNMSG")
                        && fields
                            .as_ref()
                            .and_then(|f| f.get("OP"))
                            .map(String::as_str)
                            == Some("*PLAN");
                    if tokens[0].eq_ignore_ascii_case("L400DSPJRN") {
                        self.receive_journal(&response, &cmd);
                    } else if tokens[0].eq_ignore_ascii_case("WRKPOOL") {
                        match super::pool_console::project(&response) {
                            Ok(lines) => {
                                self.output = lines;
                                self.pool_query = Some(cmd.clone());
                            }
                            Err(error) => self.output = vec![error],
                        }
                    } else if matches!(
                        tokens[0].to_ascii_uppercase().as_str(),
                        "SAVOBJ" | "SAVLIB" | "RSTOBJ" | "RSTLIB" | "DSPSAVF"
                    ) && response.succeeded()
                    {
                        self.receive_save(&response);
                    } else if retention_plan {
                        match super::retention_plan::project(&response, fields.as_ref().unwrap()) {
                            Ok(lines) => {
                                self.output = lines;
                                self.retention_query = Some(cmd.clone());
                            }
                            Err(error) => self.output = vec![error],
                        }
                    } else {
                        self.output
                            .push(format!("{} {}", response.code, response.message));
                        for table in response.tables {
                            self.output
                                .extend(table.display().lines().map(str::to_string));
                        }
                    }
                    if matches!(tokens[0].to_uppercase().as_str(), "DSPLIBL" | "SESSION") {
                        if tokens[0].eq_ignore_ascii_case("SESSION")
                            && let Some(info) = &response.session
                        {
                            self.output.push(format!(
                                "Profile: {}  UID: {}  Job: {}",
                                info.profile, info.uid, info.job_id
                            ));
                        }
                        let state = self.session.snapshot();
                        self.output
                            .push(format!("Current library: {}", state.current_library));
                        self.output.extend(state.library_list);
                    }
                }
                Err(error) => self.output.push(error),
            }
            self.show_output = true;
            self.command.clear();
            self.cursor_position = 0;
            self.history_index = 0;
            return ScreenResult::none();
        }

        if self.handle_session_command(&cmd) {
            self.show_output = true;
            self.command.clear();
            self.cursor_position = 0;
            self.history_index = 0;
            return ScreenResult::none();
        }

        match cmd.as_str() {
            "WRKACTJOB" => {
                return ScreenResult::goto(ScreenId::WorkManagement);
            }
            "WRKOBJ" => {
                return ScreenResult::goto(ScreenId::ObjectBrowser);
            }
            "DSPDTAQ" => return ScreenResult::goto(ScreenId::DataQueueViewer),
            "HELP" => {
                self.output.push("Available commands:".to_string());
                self.output
                    .push("  WRKACTJOB - Work with active jobs".to_string());
                self.output
                    .push("  WRKOBJ    - Work with objects".to_string());
                self.output
                    .push("  DSPDTAQ   - Display data queue".to_string());
                self.output
                    .push("  STRPDM    - Programming Development Manager".to_string());
                self.output
                    .push("  WRKMBRPDM - Work with source members".to_string());
                self.output
                    .push("  STRSEU    - Edit a source member".to_string());
                self.output
                    .push("  STRSQL    - Interactive SQL".to_string());
                self.output.push("  CALL PGM   - Call program".to_string());
                self.output
                    .push("  DSPSYSVAL - Display system value".to_string());
            }
            _ => {
                let state = self.session.snapshot();
                match Command::new("l400cmd")
                    .args(tokenize_cl_command(&cmd))
                    .env("L400_USER", &state.user_profile)
                    .env("L400_CURLIB", &state.current_library)
                    .env("L400_LIBLIST", state.library_list.join(":"))
                    .output()
                {
                    Ok(output) => {
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        for line in stdout.lines().chain(stderr.lines()) {
                            self.output.push(line.to_string());
                        }
                        if self.output.len() == 2 {
                            self.output.push(format!(
                                "Command '{}' completed with status {}",
                                cmd,
                                output.status.code().unwrap_or_default()
                            ));
                        }
                    }
                    Err(error) => {
                        self.output
                            .push(format!("Command '{}' could not run: {}", cmd, error));
                    }
                }
            }
        }

        self.show_output = true;
        self.command.clear();
        self.cursor_position = 0;
        self.history_index = 0;
        ScreenResult::none()
    }

    fn start_prompt(&mut self) {
        self.mode = EditMode::default();
        let parsed = crate::cl_parser::checked_command(&self.command)
            .map_err(|e| e.to_string())
            .and_then(|tokens| {
                let action = tokens
                    .first()
                    .map(|v| v.to_ascii_uppercase())
                    .unwrap_or_else(|| "WRKOBJ".into());
                let meta = self
                    .prompt_metadata(&action)
                    .ok_or_else(|| format!("CPF0001 Command {action} has no prompt definition."))?;
                let fields = prompt::fields(meta, tokens.get(1..).unwrap_or_default())?;
                Ok((action, fields))
            });
        let (action, fields) = match parsed {
            Ok(form) => form,
            Err(error) => {
                self.output = vec![error];
                self.output_scroll = 0;
                self.show_output = true;
                return;
            }
        };
        self.show_additional = false;
        self.show_keywords = false;
        if !self.collect_parameters {
            self.protected_parameters.clear();
        }
        self.prompt_command = Some(action);
        self.prompt_fields = fields;
        self.prompt_index = 0;
        self.prompt_cursor = self
            .prompt_fields
            .first()
            .map(|field| field.value.len())
            .unwrap_or_default();
        self.prompt_error = None;
    }

    fn finish_prompt(&mut self) -> bool {
        let command = self
            .prompt_command
            .clone()
            .unwrap_or_else(|| "WRKOBJ".to_string());
        let metadata = self.prompt_metadata(&command);

        for (index, field) in self.prompt_fields.iter().enumerate() {
            if field.required && field.value.trim().is_empty() {
                self.prompt_error =
                    Some(format!("CPF0001: A value is required for {}.", field.name));
                self.focus_field(index);
                return false;
            }
            if command == "STRSQL" && field.name == "STMT" {
                continue;
            }
            if !field.value.trim().is_empty() {
                let encoded = format!("{}({})", field.name, field.value.trim());
                if let Err(e) = l400::cl::named_argument(&encoded) {
                    self.prompt_error = Some(e.to_string());
                    self.focus_field(index);
                    return false;
                }
            }

            if let Some(meta) = metadata
                && let Some(param) = meta.parameters.iter().find(|p| p.name == field.name)
                && !field.value.trim().is_empty()
                && let Some(valid_values) = parameter_choices(param.values)
            {
                let value = field.value.trim();
                if !valid_values
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(value))
                {
                    self.prompt_error = Some(format!(
                        "CPF0002: Invalid value for {}. Choices: {}",
                        field.name, param.values
                    ));
                    self.focus_field(index);
                    return false;
                }
            }
        }

        let params = self
            .prompt_fields
            .iter()
            .filter(|field| !field.value.trim().is_empty())
            .map(|field| {
                if command == "STRSQL" && field.name == "STMT" {
                    field.value.trim().to_owned()
                } else {
                    format!("{}({})", field.name, field.value.trim())
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let rebuilt = format!("{command} {params}").trim().to_string();
        if let Err(error) = crate::cl_parser::checked_command(&rebuilt) {
            self.prompt_error = Some(error.to_string());
            return false;
        }
        self.command = rebuilt;
        self.cursor_position = self.command.len();
        self.prompt_command = None;
        self.prompt_fields.clear();
        self.prompt_error = None;
        true
    }

    fn handle_prompt_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some(action) = field_action(key) {
            if !self.prompt_field_protected()
                && let Some(field) = self.prompt_fields.get_mut(self.prompt_index)
            {
                self.mode
                    .apply(action, &mut field.value, &mut self.prompt_cursor);
                if action == FieldAction::Reset {
                    self.prompt_error = None;
                } else if action == FieldAction::Exit {
                    self.step_prompt_field(false);
                    self.prompt_cursor = 0;
                }
            }
            return ScreenResult::none();
        }
        if self.prompt_field_protected()
            && matches!(
                key.code,
                KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete
            )
        {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::F(12) | KeyCode::Esc => {
                self.mode = EditMode::default();
                self.prompt_command = None;
                self.prompt_fields.clear();
                self.prompt_error = None;
                if self.standalone_prompt {
                    return ScreenResult::back();
                }
            }
            KeyCode::F(3) => return ScreenResult::back(),
            KeyCode::F(10) => {
                self.show_additional = !self.show_additional;
                if !self.show_additional
                    && self
                        .prompt_fields
                        .get(self.prompt_index)
                        .is_some_and(|f| f.additional)
                {
                    self.step_prompt_field(false);
                }
            }
            KeyCode::F(11) => self.show_keywords = !self.show_keywords,
            KeyCode::PageUp | KeyCode::PageDown => self.page_fields(key.code == KeyCode::PageUp),
            KeyCode::Tab | KeyCode::Down if !self.prompt_fields.is_empty() => {
                self.step_prompt_field(false);
            }
            KeyCode::BackTab | KeyCode::Up if !self.prompt_fields.is_empty() => {
                self.step_prompt_field(true);
            }
            KeyCode::Enter if self.finish_prompt() => {
                if self.collect_parameters {
                    self.collected_parameters = Some(self.command.clone());
                    return ScreenResult::none();
                }
                return self.execute_command();
            }
            KeyCode::Backspace => {
                if let Some(field) = self.prompt_fields.get_mut(self.prompt_index)
                    && self.prompt_cursor > 0
                {
                    self.prompt_cursor = field.value[..self.prompt_cursor]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(index, _)| index);
                    field.value.remove(self.prompt_cursor);
                }
            }
            KeyCode::Delete => {
                if let Some(field) = self.prompt_fields.get_mut(self.prompt_index)
                    && self.prompt_cursor < field.value.len()
                {
                    field.value.remove(self.prompt_cursor);
                }
            }
            KeyCode::Left => {
                if let Some(field) = self.prompt_fields.get(self.prompt_index) {
                    self.prompt_cursor = field.value[..self.prompt_cursor]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(index, _)| index);
                }
            }
            KeyCode::Right => {
                if let Some(field) = self.prompt_fields.get(self.prompt_index) {
                    self.prompt_cursor += field.value[self.prompt_cursor..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8);
                }
            }
            KeyCode::Home => self.prompt_cursor = 0,
            KeyCode::End => {
                self.prompt_cursor = self
                    .prompt_fields
                    .get(self.prompt_index)
                    .map_or(0, |field| field.value.len())
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                let limit = if self.collect_parameters {
                    4096
                } else {
                    usize::MAX
                };
                if let Some(field) = self.prompt_fields.get_mut(self.prompt_index)
                    && !self
                        .mode
                        .write(&mut field.value, &mut self.prompt_cursor, c, limit)
                {
                    self.prompt_error =
                        Some("CPF0006 Use printable input within the parameter size limit.".into());
                }
            }
            _ => {}
        }
        ScreenResult::none()
    }

    fn route_interactive_command(&mut self, command: &str) -> Option<ScreenResult> {
        let tokens = tokenize_cl_command(command);
        let action = tokens.first()?.to_uppercase();

        match selection_route(command, &tokens, &self.session) {
            Ok(Some(route)) => return Some(route),
            Err(message) => {
                self.show_usage_error(&message);
                return Some(ScreenResult::none());
            }
            Ok(None) => {}
        }
        match action.as_str() {
            "GO" => {
                match crate::screens::main_menu::menu_route(
                    &tokens[1..],
                    self.session.uses_runtime(),
                ) {
                    Some(route) => Some(route),
                    None => {
                        self.show_usage_error(
                            "Usage: GO MAIN, GO MENU(*INL) or GO MENU(library/name)",
                        );
                        Some(ScreenResult::none())
                    }
                }
            }
            "SIGNOFF" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::SignOn)),
            "SIGNOFF" => {
                self.show_usage_error("SIGNOFF takes no parameters.");
                Some(ScreenResult::none())
            }
            "STRPDM" => Some(match l400::cl::pdm_library(&tokens[1..]) {
                Ok(library) if library == "*ALL" => ScreenResult::goto(ScreenId::PdmBrowser),
                Ok(library) => {
                    let name = if library == "*CURLIB" {
                        self.session.snapshot().current_library
                    } else {
                        library
                    };
                    ScreenResult::with_data(ScreenId::PdmBrowser, name)
                }
                Err(error) => {
                    self.show_usage_error(&error.to_string());
                    ScreenResult::none()
                }
            }),
            "STRSQL" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::StrSql)),
            "SBMJOB" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::SubmitJob)),
            "PWRDWNSYS" => {
                let (option, confirm) = match l400::cl::power_options(&tokens[1..]) {
                    Ok(values) => values,
                    Err(error) => {
                        self.show_usage_error(&error.to_string());
                        return Some(ScreenResult::none());
                    }
                };
                Some(ScreenResult::with_data(
                    ScreenId::PowerDown,
                    format!("OPTION({}) CONFIRM({})", option, confirm),
                ))
            }
            "WRKACTJOB" | "WRKUSRJOB" => {
                Some(ScreenResult::with_data(ScreenId::WorkManagement, command))
            }
            "WRKJOB" if self.session.uses_runtime() && (2..=3).contains(&tokens.len()) => {
                // Interactive requests were handled by selection_route. Keep
                // numbered batch details on their established command stack.
                let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).ok()?;
                if fields
                    .keys()
                    .any(|key| !matches!(key.as_str(), "JOB" | "TYPE"))
                    || fields
                        .get("TYPE")
                        .is_some_and(|value| !value.eq_ignore_ascii_case("*BATCH"))
                {
                    return None;
                }
                let selector = fields
                    .get("JOB")?
                    .parse::<l400::service::JobSelector>()
                    .ok()?;
                Some(ScreenResult::with_data(
                    ScreenId::WrkJob,
                    selector.to_string(),
                ))
            }
            "WRKSAVF" if tokens.len() == 1 && self.session.uses_runtime() => {
                Some(ScreenResult::goto(ScreenId::SaveFiles))
            }
            "L400JRNRCV"
                if self.session.uses_runtime() && super::journal_receivers::browsable(command) =>
            {
                Some(ScreenResult::with_data(ScreenId::JournalReceivers, command))
            }
            "WRKJOBQ" => Some(ScreenResult::with_data(ScreenId::WrkJobQueue, command)),
            "WRKOBJ" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::ObjectBrowser)),
            "WRKOBJ" if self.session.uses_runtime() => {
                super::object_browser::ObjectBrowser::query(command)?;
                Some(ScreenResult::with_data(ScreenId::ObjectBrowser, command))
            }
            "WRKUSRPRF" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::UserProfiles)),
            "DSPMSG" => Some(ScreenResult::with_data(ScreenId::MessageQueue, command)),
            "DSPDTAQ" => Some(ScreenResult::with_data(ScreenId::DataQueueViewer, command)),
            "DSPLOG" if tokens.len() == 1 => Some(ScreenResult::goto(ScreenId::DspLog)),
            "DSPPOLICY" => Some(ScreenResult::with_data(ScreenId::DspPolicy, command)),
            "DSPAUD" => Some(ScreenResult::with_data(ScreenId::PolicyAudit, command)),
            "DSPCMD" | "WRKCMD" => Some(ScreenResult::with_data(ScreenId::SystemPanel, command)),
            "L400WRKSBS" | "L400DSPSBS" | "WRKSBS" | "DSPSBS" => {
                Some(ScreenResult::with_data(ScreenId::BatchRegistry, command))
            }
            "WRKWTR" | "L400DSPWTR" => Some(ScreenResult::with_data(ScreenId::Writers, command)),
            "WRKOUTQ" if self.session.uses_runtime() => {
                Some(ScreenResult::with_data(ScreenId::OutputQueues, command))
            }
            "WRKSPLF" | "WRKOUTQ" => Some(ScreenResult::with_data(ScreenId::SpoolOutq, command)),
            "WRKSYSSTS" => Some(ScreenResult::with_data(ScreenId::SystemPanel, command)),
            "DSPOBJD" | "DSPOBJAUT" => {
                if tokens.len() > 1
                    && super::object_selector::Selection::from_command(command).is_none()
                {
                    self.show_usage_error("Use OBJ(library/name) and optional OBJTYPE(type).");
                    return Some(ScreenResult::none());
                }
                let screen = if action == "DSPOBJD" {
                    ScreenId::ObjectDetail
                } else {
                    ScreenId::ObjectAuthority
                };
                Some(ScreenResult::with_data(screen, command))
            }
            "STRSEU" => Some(match l400::cl::editor_target(&tokens[1..]) {
                Ok((file, member)) => ScreenResult::with_data(
                    ScreenId::StrSeu,
                    format!("{}/{member}", normalize_file_spec(&file, &self.session)),
                ),
                Err(error) => {
                    self.show_usage_error(&error.to_string());
                    ScreenResult::none()
                }
            }),
            _ => None,
        }
    }

    fn show_usage_error(&mut self, message: &str) {
        self.output.clear();
        self.output.push(message.to_string());
        self.show_output = true;
    }

    fn handle_session_command(&mut self, command: &str) -> bool {
        let tokens = tokenize_cl_command(command);
        let Some(action) = tokens.first().map(|value| value.to_uppercase()) else {
            return false;
        };
        match action.as_str() {
            "CHGCURLIB" => {
                if let Some(library) = extract_command_arg(&tokens[1..], "CURLIB")
                    .or_else(|| extract_command_arg(&tokens[1..], "LIB"))
                    .or_else(|| tokens.get(1).map(|value| value.to_string()))
                {
                    self.session.set_current_library(&library);
                    self.output.push(format!(
                        "Current library changed to {}",
                        library.to_uppercase()
                    ));
                } else {
                    self.output.push("Usage: CHGCURLIB LIB(QGPL)".to_string());
                }
                true
            }
            "ADDLIBLE" => {
                if let Some(library) = extract_command_arg(&tokens[1..], "LIB")
                    .or_else(|| tokens.get(1).map(|value| value.to_string()))
                {
                    self.session.add_library(&library);
                    self.output
                        .push(format!("{} added to library list", library.to_uppercase()));
                } else {
                    self.output.push("Usage: ADDLIBLE LIB(QGPL)".to_string());
                }
                true
            }
            "DSPLIBL" => {
                let state = self.session.snapshot();
                self.output
                    .push(format!("Current library: {}", state.current_library));
                self.output.push("Library list:".to_string());
                for library in state.library_list {
                    self.output.push(format!("  {library}"));
                }
                true
            }
            _ => false,
        }
    }

    /// Pure presentation of a completed response. Never starts an RPC or adopts
    /// a job/identity; stale data is discarded on malformed/error responses.
    fn receive_save(&mut self, response: &l400::service::Response) {
        // The ordinary table would clip most of the SHA-256 in 80 columns.
        // Only display a complete, unambiguous receipt tied to this reply.
        let receipt = (|| {
            let [table] = response.tables.as_slice() else {
                return None;
            };
            if table.columns != ["SAVF", "OBJECT", "TYPE", "DATA_TYPE", "SHA256"] {
                return None;
            }
            let [row] = table.rows.as_slice() else {
                return None;
            };
            let [
                Some(save),
                Some(object),
                Some(kind),
                Some(description),
                Some(hash),
            ] = row.as_slice()
            else {
                return None;
            };
            if hash.len() != 64
                || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                || !response.message.ends_with(&format!("\nSHA256 {hash}"))
            {
                return None;
            }
            Some([
                format!("{}  SAVF({save})  {object} {kind}", response.code),
                description.clone(),
                "SHA256".to_string(),
                hash.clone(),
            ])
        })();
        if let Some(lines) = receipt {
            self.output.extend(lines);
        } else {
            self.output
                .push("CPF9898 Incomplete receipt. Verify the save before retrying.".into());
        }
    }

    fn receive_journal(&mut self, response: &l400::service::Response, query: &str) {
        self.output_scroll = 0;
        self.output_limit = 0;
        self.journal_query = None;
        self.output = match l400::journal::project_response(response) {
            Ok(lines) => {
                self.journal_query = Some(query.into());
                lines
            }
            Err(error) => vec![error.to_string()],
        };
        self.show_output = true;
    }

    fn prompt_metadata(&self, command: &str) -> Option<l400::CommandMetadata> {
        if self.session.uses_runtime() {
            l400::cmd::runtime_command_metadata(command).or_else(|| {
                l400::cmd::application_command(command).map(|_| l400::cmd::APPLICATION_COMMAND)
            })
        } else {
            l400::command_metadata(command).copied()
        }
    }

    fn command_tokens(&self) -> Vec<String> {
        tokenize_cl_command(&self.command)
    }
}

impl Screen for CommandLine {
    fn prompt_open(&self) -> bool {
        self.standalone_prompt && self.prompt_command.is_some()
    }

    #[cfg(feature = "terminal-5250")]
    fn device_fields(&mut self, area: Rect) -> Vec<crate::app::block::Input> {
        use crate::app::block::Input;
        if self.prompt_command.is_none() {
            return vec![Input::command(area, &self.command, self.cursor_position)];
        }
        self.prompt_page()
            .into_iter()
            .enumerate()
            .filter_map(|(offset, id)| {
                let field = &self.prompt_fields[id];
                (!self.protected_parameters.contains(&field.name)).then(|| Input {
                    numeric: false,
                    id,
                    row: area.y + 6 + offset as u16,
                    col: area.x + 39,
                    width: area.width.saturating_sub(39).min(36),
                    cursor: (id == self.prompt_index).then_some(self.prompt_cursor),
                    value: field.value.clone(),
                })
            })
            .collect()
    }

    #[cfg(feature = "terminal-5250")]
    fn device_edit(&mut self, id: usize, value: Option<&str>, focus: bool) {
        if self.prompt_command.is_none() {
            if let Some(value) = value {
                self.command = value.into();
                self.cursor_position = value.len();
            }
            return;
        }
        if let Some(value) = value {
            self.prompt_fields[id].value = value.into();
            if self.prompt_index == id {
                self.prompt_cursor = value.len();
            }
        }
        if focus {
            self.focus_field(id);
        }
    }

    fn take_runtime_call(&mut self) -> Option<Vec<String>> {
        self.runtime_call.take()
    }
    fn finish_runtime_call(&mut self, result: Result<l400::service::Response, String>) {
        match result {
            Ok(response) => {
                self.output
                    .push(format!("{} {}", response.code, response.message));
                for table in response.tables {
                    self.output
                        .extend(table.display().lines().map(str::to_owned));
                }
            }
            Err(e) => self.output.push(e),
        }
        self.show_output = true;
    }
    fn contextual_help(&self) -> Vec<String> {
        let name = self.prompt_command.as_deref().unwrap_or_else(|| {
            if self.journal_query.is_some() {
                "L400DSPJRN"
            } else if self.pool_query.is_some() {
                "WRKPOOL"
            } else if self.retention_query.is_some() {
                "L400RTNMSG"
            } else {
                self.command.split_whitespace().next().unwrap_or("")
            }
        });
        let mut help = self.message_help();
        if let Some(metadata) = self.prompt_metadata(name) {
            help.push(format!("{} - {}", metadata.name, metadata.text));
            if self.prompt_command.is_some()
                && let Some(field) = self.prompt_fields.get(self.prompt_index)
                && let Some(parameter) = metadata.parameters.iter().find(|p| p.name == field.name)
            {
                help.push(format!(
                    "{} ({}){}",
                    parameter.name,
                    parameter.type_,
                    if field.required { " - Required" } else { "" }
                ));
                help.push(format!("Values: {}", parameter.values));
                if !self.protected_parameters.is_empty() && field.required && !parameter.required {
                    help.push("Enter a new value for this request.".into());
                } else {
                    help.push(format!("Default: {}", parameter.default));
                }
            }
            let examples = if self.session.uses_runtime() {
                l400::cmd::runtime_command_examples(metadata.name)
            } else {
                metadata.examples()
            };
            help.extend(examples.iter().map(|example| format!("Example: {example}")));
        }
        help.extend(
            [
                if self.collect_parameters {
                    "Enter validates choices for the owning source screen."
                } else {
                    "Enter executes the command. F4 opens parameter prompting."
                },
                "F9=Retrieve previous command. F12=Cancel / return.",
                "In prompting, Tab / Shift+Tab selects the parameter to edit.",
                "F10 toggles additional fields. F11 toggles keyword labels. PgUp/PgDn pages.",
                "Insert toggles overwrite (OVR). Ctrl+R restores insert mode.",
                "Ctrl+E erases to the end. Ctrl+K also leaves the current field.",
            ]
            .into_iter()
            .map(str::to_string),
        );
        if self.collect_parameters {
            help.push("Enter validates compiler choices; the owner then saves/compiles once. Source fields are protected. F12 cancels without saving.".into());
        }
        if self.journal_query.is_some() {
            help.push("Page Up/Down reviews the complete committed metadata page. F4 reopens this query. NEXT_FROMSEQ is an inspection aid, never a commit watermark; reauthorize and reinspect older ranges for late commits.".into());
        }
        if self.pool_query.is_some() {
            help.push("Page Up/Down reviews all logical pool fields. F4 edits parameters; use the latest REVIEW and explicit CONFIRM(*YES). Physical dispatch remains unavailable.".into());
        }
        if self.retention_query.is_some() {
            help.push("Page Up/Down reviews every plan field and selected number. F4 reopens the exact reviewed query. Applying requires the explicit service hash/key/confirmation.".into());
        }
        help
    }

    fn activate(&mut self) -> ScreenResult {
        if self.initial_command {
            self.initial_command = false;
            self.execute_command()
        } else {
            ScreenResult::none()
        }
    }
    fn render(&mut self, frame: &mut Frame) {
        if self.prompt_command.is_some() {
            self.render_prompt(frame);
            return;
        }
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, "", "Command Entry");
        self.render_output(
            frame,
            Rect::new(
                area.x + 1,
                area.y + 4,
                area.width.saturating_sub(2),
                area.height.saturating_sub(9),
            ),
        );
        let mut prompt = String::from("Type command, press Enter.");
        if self.output_limit > 0 {
            let page = usize::from(self.output_page_height);
            prompt.push_str(&format!(
                "   PgUp/PgDn output {}-{}/{}",
                self.output_scroll + 1,
                self.output_scroll + page,
                self.output_limit + page
            ));
        }
        classic::line(
            frame,
            area,
            area.height.saturating_sub(5),
            1,
            &prompt,
            STYLE_NORMAL,
        );
        self.render_command_line(
            frame,
            classic::field_area(area, area.height.saturating_sub(4), 1),
        );
        self.render_help(
            frame,
            classic::field_area(area, area.height.saturating_sub(2), 1),
        );
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.prompt_command.is_some() {
            return self.handle_prompt_key(key);
        }
        if self.collect_parameters {
            return ScreenResult::none();
        }
        if let Some(action) = field_action(key) {
            self.mode
                .apply(action, &mut self.command, &mut self.cursor_position);
            return ScreenResult::none();
        }

        let page = usize::from(self.output_page_height.max(1));
        match key.code {
            KeyCode::PageDown => {
                self.output_scroll = self
                    .output_scroll
                    .saturating_add(page)
                    .min(self.output_limit);
                return ScreenResult::none();
            }
            KeyCode::PageUp => {
                self.output_scroll = self.output_scroll.saturating_sub(page);
                return ScreenResult::none();
            }
            KeyCode::F(4) if self.command.is_empty() => {
                if let Some(query) = self
                    .pool_query
                    .as_ref()
                    .or(self.retention_query.as_ref())
                    .or(self.journal_query.as_ref())
                {
                    self.command.clone_from(query);
                    self.cursor_position = self.command.len();
                }
            }
            _ => (),
        }
        match key.code {
            KeyCode::F(3) => ScreenResult::goto(ScreenId::MainMenu),
            KeyCode::F(4) => {
                self.start_prompt();
                ScreenResult::none()
            }
            KeyCode::F(12) | KeyCode::Esc => ScreenResult::back(),
            KeyCode::Enter => self.execute_command(),
            KeyCode::Backspace => {
                if self.cursor_position > 0 {
                    let previous = self.command[..self.cursor_position]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(index, _)| index);
                    self.command.drain(previous..self.cursor_position);
                    self.cursor_position = previous;
                }
                ScreenResult::none()
            }
            KeyCode::Delete => {
                if self.cursor_position < self.command.len() {
                    self.command.remove(self.cursor_position);
                }
                ScreenResult::none()
            }
            KeyCode::Left => {
                if self.cursor_position > 0 {
                    self.cursor_position = self.command[..self.cursor_position]
                        .char_indices()
                        .next_back()
                        .map_or(0, |(index, _)| index);
                }
                ScreenResult::none()
            }
            KeyCode::Right => {
                if self.cursor_position < self.command.len() {
                    self.cursor_position += self.command[self.cursor_position..]
                        .chars()
                        .next()
                        .map_or(0, char::len_utf8);
                }
                ScreenResult::none()
            }
            KeyCode::Home => {
                self.cursor_position = 0;
                ScreenResult::none()
            }
            KeyCode::End => {
                self.cursor_position = self.command.len();
                ScreenResult::none()
            }
            KeyCode::F(9) | KeyCode::Up => {
                if let Some(command) =
                    self.session
                        .retrieve_command(self.history_index)
                        .or_else(|| {
                            self.history_index = 0;
                            self.session.retrieve_command(0)
                        })
                {
                    self.history_index += 1;
                    self.cursor_position = command.len();
                    self.command = command;
                }
                ScreenResult::none()
            }
            KeyCode::Down => {
                self.history_index = self.history_index.saturating_sub(1);
                self.command = self
                    .session
                    .retrieve_command(self.history_index.saturating_sub(1))
                    .unwrap_or_default();
                self.cursor_position = self.command.len();
                ScreenResult::none()
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.mode
                    .write(&mut self.command, &mut self.cursor_position, c, usize::MAX);
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

// tokenize_cl_command and extract_command_arg are now in crate::cl_parser

fn normalize_file_spec(spec: &str, session: &SessionContext) -> String {
    let spec = spec.trim();
    if let Some((library, file)) = spec.split_once('/') {
        format!(
            "{}/{}",
            library.trim().to_uppercase(),
            file.trim().to_uppercase()
        )
    } else if session.uses_runtime() {
        format!("*LIBL/{}", spec.to_uppercase())
    } else {
        format!(
            "{}/{}",
            session.snapshot().current_library,
            spec.to_uppercase()
        )
    }
}

impl CommandLine {
    fn prompt_page(&self) -> Vec<usize> {
        let visible = self.visible_fields();
        let count = self.prompt_page_size.max(1);
        let first = visible
            .iter()
            .position(|&i| i == self.prompt_index)
            .unwrap_or(0)
            / count
            * count;
        visible.into_iter().skip(first).take(count).collect()
    }

    fn render_prompt(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        let command = self.prompt_command.as_deref().unwrap_or_default();
        let metadata = self.prompt_metadata(command);
        let title = crate::widgets::ellipsize(
            metadata.map_or(command, |meta| meta.text),
            usize::from(area.width).saturating_sub(command.len() + 5),
        );
        classic::title(frame, area, "", &format!("{title} ({command})"));
        classic::line(
            frame,
            area,
            3,
            1,
            if self.mode.overwrite {
                "Type choices, press Enter.   OVR"
            } else {
                "Type choices, press Enter."
            },
            STYLE_NORMAL,
        );
        let page_size = usize::from(area.height.saturating_sub(9)).max(1);
        self.prompt_page_size = page_size;
        let page = self.prompt_page();
        let last_page = page.last() == self.visible_fields().last();
        for (offset, &index) in page.iter().enumerate() {
            let field = &self.prompt_fields[index];
            let row = 5 + offset as u16;
            let name = if self.show_keywords {
                field.name
            } else {
                prompt::label(field.name)
            };
            let label = format!("{:<24} . . . . . :", name);
            classic::line(frame, area, row, 1, label, STYLE_NORMAL);
            let style =
                if index == self.prompt_index && !self.protected_parameters.contains(&field.name) {
                    STYLE_INPUT_ACTIVE
                } else {
                    STYLE_INPUT_PROTECTED
                };
            let field_width = usize::from(area.width.saturating_sub(39)).min(36);
            let cursor = if index == self.prompt_index {
                self.prompt_cursor
            } else {
                field.value.len()
            };
            let (display, column) = viewport(&field.value, cursor, field_width);
            classic::line(frame, area, row, 38, display, style);
            if index == self.prompt_index && area.width > 38 {
                frame.set_cursor_position((area.x + 38 + column as u16, area.y + row));
            }
        }
        classic::line(
            frame,
            area,
            area.height.saturating_sub(3),
            area.width.saturating_sub(8),
            if last_page { "Bottom" } else { "More..." },
            STYLE_NORMAL,
        );
        if let Some(error) = &self.prompt_error {
            classic::line(
                frame,
                area,
                area.height.saturating_sub(4),
                1,
                error,
                STYLE_ERROR,
            );
        }
        HelpBar::new()
            .actions(vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Exit"),
                HelpAction::new(
                    "F10",
                    if self.show_additional {
                        "Basic"
                    } else {
                        "Additional"
                    },
                ),
                HelpAction::new(
                    "F11",
                    if self.show_keywords {
                        "Labels"
                    } else {
                        "Keywords"
                    },
                ),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(
                frame,
                classic::field_area(area, area.height.saturating_sub(2), 1),
            );
    }
    fn render_command_line(&self, frame: &mut Frame, area: Rect) {
        let mut input = crate::widgets::command_input::CommandInput::new();
        input.mode = self.mode;
        input.value = self.command.clone();
        input.cursor = self.cursor_position;
        input.active = true;
        input.render(frame, area);
    }
    fn render_output(&mut self, frame: &mut Frame, area: Rect) {
        let rows = crate::widgets::text::wrapped_rows(
            self.output.iter().map(String::as_str),
            area.width.into(),
        );
        self.output_page_height = area.height.max(1);
        let page = usize::from(self.output_page_height);
        self.output_limit = rows.len().saturating_sub(page);
        self.output_scroll = self.output_scroll.min(self.output_limit);
        let text: Text = rows
            .into_iter()
            .skip(self.output_scroll)
            .take(page)
            .map(Line::from)
            .collect();
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if self.pool_query.is_some()
            || self.retention_query.is_some()
            || self.journal_query.is_some()
        {
            HelpBar::new()
                .command(if self.journal_query.is_some() {
                    "L400DSPJRN"
                } else if self.pool_query.is_some() {
                    "WRKPOOL"
                } else {
                    "L400RTNMSG"
                })
                .actions(vec![
                    HelpAction::new("F1", "Help"),
                    HelpAction::new("PgUp/Dn", "Review"),
                    HelpAction::new("F4", "Parameters"),
                    HelpAction::new("F12", "Back"),
                ])
                .render(frame, area);
            return;
        }
        HelpBar::new()
            .command(
                self.command_tokens()
                    .first()
                    .map(|value| value.to_uppercase())
                    .unwrap_or_else(|| "CALL".to_string()),
            )
            .actions(vec![
                HelpAction::new("F3", "Exit"),
                HelpAction::new("F4", "Prompt"),
                HelpAction::new("F12", "Cancel"),
                HelpAction::new("Enter", "Execute"),
                HelpAction::new("F9", "Retrieve"),
            ])
            .render(frame, area);
    }
}

impl Default for CommandLine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn complete_output_pages_multiline_runtime_text_without_touching_the_command() {
        use super::*;
        use crate::screens::job_test_support::{server, status};
        use ratatui::{Terminal, backend::TestBackend};
        for (width, height) in [(80, 24), (132, 27)] {
            let text = format!(
                "START-LOG\n{}\n{} END-LOG",
                "record\n".repeat(33),
                "x".repeat(220)
            );
            let (_root, session, worker) = server(vec![status("CPF0000", &text)]);
            let mut screen = CommandLine::with_session(session);
            screen.command = "DSPJOBLOG JOB(77)".into();
            screen.execute_command();
            screen.command = "WRKUSRJOB".into();
            screen.cursor_position = 4;
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut draw = |s: &mut CommandLine| {
                terminal.draw(|frame| s.render(frame)).unwrap();
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
            };
            let first = draw(&mut screen);
            assert!(first.contains("START-LOG"));
            assert!(!first.contains("END-LOG"));
            for _ in 0..5 {
                screen.handle_key(KeyEvent::from(KeyCode::PageDown));
            }
            assert!(draw(&mut screen).contains("END-LOG"), "width {width}");
            for _ in 0..5 {
                screen.handle_key(KeyEvent::from(KeyCode::PageUp));
            }
            assert_eq!(draw(&mut screen), first);
            assert_eq!(screen.command, "WRKUSRJOB");
            assert_eq!(screen.cursor_position, 4);
            let requests = worker.join().unwrap();
            assert_eq!(requests.len(), 1);
            assert_eq!(requests[0].command, "DSPJOBLOG");
            assert_eq!(requests[0].arguments, ["JOB(77)"]);
        }
    }

    #[test]
    fn cobol_module_description_with_comma_is_not_a_value_enumeration() {
        use super::*;
        let mut form = CommandLine::parameter_collector(
            SessionContext::new(0),
            "CRTCBLPGM PGM(QGPL/P) SRCFILE(QGPL/S) SRCMBR(M) MODULE(QGPL/HELP)",
        )
        .unwrap();
        let valid = form.finish_prompt();
        assert!(valid, "valid module rejected: {:?}", form.prompt_error);
    }

    #[test]
    fn receiver_prompt_keeps_the_command_title_and_exits_fields_without_running() {
        use super::*;
        use ratatui::{Terminal, backend::TestBackend};
        let mut screen = CommandLine::with_command(
            SessionContext::new(1),
            Some("L400JRNRCV FILE(QGPL/ORDERSX) OP(LIST)"),
            true,
        );
        screen.handle_key(KeyCode::Left.into());
        screen.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(screen.prompt_fields[0].value, "QGPL/ORDERS");
        assert_eq!(screen.prompt_fields[screen.prompt_index].name, "LIB");
        assert_eq!(screen.prompt_cursor, 0);
        screen.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert!(screen.prompt_fields[1].value.is_empty());
        screen.handle_key(KeyCode::Insert.into());
        for (width, height) in [(80, 24), (132, 27)] {
            let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
            term.draw(|frame| screen.render(frame)).unwrap();
            let text = term
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(text.contains("(L400JRNRCV)") && text.contains("OVR"));
        }
        assert!(screen.session.retrieve_command(0).is_none());
        assert!(screen.finish_prompt());
        assert!(crate::screens::journal_receivers::browsable(
            &screen.command
        ));
    }

    #[test]
    fn selected_recovery_protects_the_receiver_and_requires_a_fresh_destination_and_confirmation() {
        use super::*;
        let request = "L400JRNRCV FILE(QGPL/ORDERS) OP(RECOVER) RCV(CLOSE) RCVID(17) ATUTC(2026-12-25T17:45:46.123456Z)";
        let mut form = CommandLine::journal_recovery(SessionContext::new(0), request);
        assert_eq!(form.prompt_fields[form.prompt_index].name, "TOFILE");
        for c in "QTEMP/REVIEW".chars() {
            form.handle_key(KeyCode::Char(c).into());
        }
        assert!(!form.finish_prompt());
        assert_eq!(form.prompt_fields[form.prompt_index].name, "CONFIRM");
        form.handle_key(KeyCode::F(10).into());
        form.handle_key(KeyCode::F(11).into());
        form.handle_key(KeyCode::Tab.into());
        assert_eq!(form.prompt_fields[form.prompt_index].name, "TOFILE");
        form.handle_key(KeyCode::BackTab.into());
        for c in "*YES".chars() {
            form.handle_key(KeyCode::Char(c).into());
        }
        assert!(form.finish_prompt(), "{:?}", form.prompt_error);
        assert!(form.command.contains("TOFILE(QTEMP/REVIEW)"));
        assert!(form.command.contains("CONFIRM(*YES)"));
        assert!(form.command.contains("RCVID(17)"));
        assert!(form.command.contains("ATUTC(2026-12-25T17:45:46.123456Z)"));
    }

    #[test]
    fn collecting_compiler_parameters_returns_choices_without_executing() {
        use super::*;
        let mut form = CommandLine::parameter_collector(
            SessionContext::new(0),
            "CRTPGM PGM(QGPL/P) SRCFILE(QGPL/S) SRCMBR(M) REPLACE(*YES)",
        )
        .unwrap();
        form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(form.take_parameters().unwrap().contains("SRCMBR(M)"));
        assert!(form.output.is_empty());
        assert!(form.session.retrieve_command(0).is_none());
        form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(form.output.is_empty());
    }

    #[test]
    fn collector_protects_source_skips_fields_and_rejects_oversized_utf8_input() {
        use super::*;
        let mut form = CommandLine::parameter_collector(
            SessionContext::new(0),
            "CRTPGM PGM(QGPL/P) SRCFILE(QGPL/S) SRCMBR(M)",
        )
        .unwrap();
        form.prompt_index = 1;
        let original = form.prompt_fields[1].value.clone();
        form.handle_key(KeyEvent::from(KeyCode::Char('X')));
        assert_eq!(form.prompt_fields[1].value, original);
        form.prompt_index = 0;
        form.handle_key(KeyEvent::from(KeyCode::Tab));
        assert_eq!(form.prompt_fields[form.prompt_index].name, "REPLACE");
        form.prompt_index = 0;
        form.prompt_fields[0].value = "X".repeat(4095);
        form.prompt_cursor = 4095;
        form.handle_key(KeyEvent::from(KeyCode::Char('é')));
        assert_eq!(form.prompt_fields[0].value.len(), 4095);
        assert!(form.prompt_error.is_some());
    }

    #[test]
    fn shared_prompt_accepts_described_print_enum_and_keeps_invalid_enum_refusal() {
        use super::*;
        let mut form = CommandLine::with_command(
            SessionContext::new(0),
            Some(
                "CRTPGM PGM(QGPL/P) SRCFILE(QGPL/S) SRCMBR(M) OUTPUT(*PRINT) OUTQ(QUSRSYS/QPRINT)",
            ),
            true,
        );
        assert!(form.finish_prompt());
        form.start_prompt();
        form.prompt_fields
            .iter_mut()
            .find(|p| p.name == "OUTPUT")
            .unwrap()
            .value = "*UNKNOWN".into();
        assert!(!form.finish_prompt());
        assert!(form.prompt_error.as_ref().unwrap().contains("CPF0002"));
    }

    use super::*;
    #[test]
    fn logical_pool_output_pages_all_fields_and_f4_never_executes() {
        use ratatui::{Terminal, backend::TestBackend};
        let temporary = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(92, temporary.path().join("not-connected.sock"));
        let mut screen = CommandLine::with_session(session);
        screen.output =
            super::super::pool_console::project(&super::super::pool_console::tests::fixture())
                .unwrap();
        screen.pool_query = Some("WRKPOOL".into());
        screen.show_output = true;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let mut pages = String::new();
        for _ in 0..16 {
            terminal.draw(|frame| screen.render(frame)).unwrap();
            pages.push_str(
                &terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>(),
            );
            screen.handle_key(KeyEvent::from(KeyCode::PageDown));
        }
        assert!(pages.contains(&"a".repeat(64)));
        assert!(pages.contains("UNALLOC_MEM_BYTES"));
        assert!(pages.contains("RETAIN_EXECUTOR_OR_UNCERTAINTY"));
        for _ in 0..16 {
            screen.handle_key(KeyEvent::from(KeyCode::PageUp));
        }
        assert_eq!(screen.output_scroll, 0);
        screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(screen.prompt_command.as_deref(), Some("WRKPOOL"));
        assert_eq!(
            screen
                .prompt_fields
                .iter()
                .find(|p| p.name == "ACTION")
                .unwrap()
                .value,
            "*DSP"
        );
        screen.handle_key(KeyEvent::from(KeyCode::F(12)));
    }
    #[test]
    fn retention_plan_pages_all_numbers_and_reopens_exact_reviewed_parameters() {
        use ratatui::{Terminal, backend::TestBackend};
        let temporary = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(91, temporary.path().join("not-connected.sock"));
        let mut screen = CommandLine::with_session(session);
        let (response, request) = super::super::retention_plan::tests::fixture();
        screen.output = super::super::retention_plan::project(&response, &request).unwrap();
        let query = "L400RTNMSG MSGQ(QSYS/FIXMSG) OP(*PLAN) KEEP(0) OBJID(queue-id)";
        screen.retention_query = Some(query.into());
        screen.show_output = true;
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| screen.render(frame)).unwrap();
        let mut pages = Vec::new();
        for _ in 0..12 {
            terminal.draw(|frame| screen.render(frame)).unwrap();
            pages.push(
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>(),
            );
            screen.handle_key(KeyEvent::from(KeyCode::PageDown));
        }
        assert!(pages[0].contains("Retired available: 0"));
        assert!(pages.iter().any(|p| p.contains(&"a".repeat(64))));
        assert!(pages.iter().any(|p| p.contains("  64")));
        for _ in 0..12 {
            screen.handle_key(KeyEvent::from(KeyCode::PageUp));
        }
        assert_eq!(screen.output_scroll, 0);
        screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(screen.prompt_command.as_deref(), Some("L400RTNMSG"));
        assert_eq!(
            screen
                .prompt_fields
                .iter()
                .find(|f| f.name == "KEEP")
                .unwrap()
                .value,
            "0"
        );
        assert_eq!(
            screen
                .prompt_fields
                .iter()
                .find(|f| f.name == "OBJID")
                .unwrap()
                .value,
            "queue-id"
        );
        assert!(
            screen
                .prompt_fields
                .iter()
                .filter(|f| matches!(f.name, "PLAN" | "KEY" | "CONFIRM"))
                .all(|f| f.value.is_empty())
        );
    }

    #[test]
    fn routed_screens_never_discard_explicit_selection_parameters() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700100, root.path().join("never-connected.sock"));
        let mut screen = CommandLine::with_session(session);
        for (cmd, next, data) in [
            ("WRKLIB LIB('sales*')", ScreenId::WrkLib, "SALES*"),
            ("WRKLIB *CURLIB", ScreenId::WrkLib, "*CURLIB"),
            (
                "WRKMBRPDM FILE('app/qsrc') MBR(ord*)",
                ScreenId::WrkMbrPdm,
                "APP/QSRC/ORD*",
            ),
            ("WRKMBRPDM FILE(qsrc)", ScreenId::WrkMbrPdm, "*LIBL/QSRC"),
            ("WRKMBRPDM", ScreenId::CommandPrompt, "WRKMBRPDM"),
            ("DSPPFM", ScreenId::CommandPrompt, "DSPPFM"),
            (
                "DSPPFM FILE(F) LIB(APP) LOCK(*UPDATE)",
                ScreenId::DspPfm,
                "DSPPFM FILE(F) LIB(APP) LOCK(*UPDATE)",
            ),
        ] {
            screen.command = cmd.into();
            let route = screen.execute_command();
            assert_eq!(route.next, Some(next), "{cmd}");
            assert_eq!(route.data.as_deref(), Some(data), "{cmd}");
        }
        for cmd in [
            "WRKLIB Q LIB(APP)",
            "WRKLIB NAME(ARCHIVE)",
            "WRKSYSVAL ABC",
            "WRKMBRPDM FILE(QGPL/SRC) EXTRA(TRUE)",
            "WRKMBRPDM FILE(QGPL/SRC) MBR(*STA*)",
            "DSPPFM FILE(APP/F) LIB(OTHER)",
            "DSPPFM FILE(F) LOCK(*XYZ)",
            "DSPPFM VAL FILE(APP/F)",
        ] {
            screen.command = cmd.into();
            assert_eq!(screen.execute_command().next, None, "{cmd}");
            assert!(
                screen.show_output && screen.output[0].starts_with("CPF0006"),
                "{cmd}"
            );
        }
    }

    #[test]
    fn malformed_command_cannot_route_or_change_session() {
        let mut cmd = CommandLine::new();
        let before = cmd.session.snapshot();
        cmd.command = "CHGCURLIB LIB(OTHER))".into();
        let result = cmd.execute_command();
        assert!(result.next.is_none());
        assert_eq!(
            cmd.session.snapshot().current_library,
            before.current_library
        );
        assert!(cmd.output.iter().any(|line| line.contains("CPF0006")));
    }

    #[test]
    fn signoff_returns_to_signon_screen() {
        let mut cmd = CommandLine::new();
        cmd.command = "SIGNOFF".to_string();

        let result = cmd.execute_command();

        assert_eq!(result.next, Some(ScreenId::SignOn));
    }

    #[test]
    fn go_prompt_round_trips_a_positional_menu_through_the_keyword() {
        let mut cmd = CommandLine::new();
        cmd.command = "GO CMDOBJ".into();
        cmd.start_prompt();
        assert!(cmd.finish_prompt());
        assert_eq!(cmd.command, "GO MENU(CMDOBJ)");
        let result = cmd.execute_command();
        assert_eq!(result.next, Some(ScreenId::CommandMenu));
        assert_eq!(result.data.as_deref(), Some("CMDOBJ"));
        cmd.command = "GO MAIN EXTRA".into();
        assert!(cmd.execute_command().next.is_none());
    }

    #[test]
    fn go_cmdobj_routes_to_command_menu() {
        let mut cmd = CommandLine::new();
        cmd.command = "GO CMDOBJ".to_string();

        let result = cmd.execute_command();

        assert_eq!(result.next, Some(ScreenId::CommandMenu));
        assert_eq!(result.data.as_deref(), Some("CMDOBJ"));
    }

    #[test]
    fn f4_prompt_builds_field_based_command() {
        let mut cmd = CommandLine::new();
        cmd.command = "CALL".to_string();
        cmd.start_prompt();

        assert_eq!(cmd.prompt_command.as_deref(), Some("CALL"));
        assert_eq!(cmd.prompt_fields[0].name, "PGM");

        cmd.prompt_fields[0].value = "QGPL/HELLO".to_string();
        assert!(cmd.finish_prompt());
        assert_eq!(cmd.command, "CALL PGM(QGPL/HELLO) DSPMODE(*NONE)");
    }

    #[test]
    fn tokenizer_preserves_keyword_values_with_spaces() {
        let tokens = tokenize_cl_command("CHGOBJD OBJ(QGPL/DEMO) TEXT('Demo object')");

        assert_eq!(
            tokens,
            vec![
                "CHGOBJD".to_string(),
                "OBJ(QGPL/DEMO)".to_string(),
                "TEXT('Demo object')".to_string()
            ]
        );
        assert_eq!(
            extract_command_arg(&tokens[1..], "TEXT").as_deref(),
            Some("'Demo object'")
        );
    }

    #[test]
    fn f4_prompt_shows_parameter_info() {
        let mut cmd = CommandLine::new();
        cmd.command = "WRKOBJ".to_string();
        cmd.start_prompt();

        assert_eq!(cmd.prompt_command.as_deref(), Some("WRKOBJ"));
        assert!(!cmd.prompt_fields.is_empty());

        let metadata = l400::command_metadata("WRKOBJ").unwrap();
        for field in &cmd.prompt_fields {
            let param = metadata.parameters.iter().find(|p| p.name == field.name);
            assert!(
                param.is_some(),
                "Parameter {} not found in metadata",
                field.name
            );
        }
    }

    #[test]
    fn job_queries_keep_batch_and_interactive_details_separate() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700100, root.path().join("never-connected.sock"));
        let mut screen = CommandLine::with_session(session);
        for command in [
            "WRKJOB JOB(77)",
            "wrkjob job(77)",
            "WRKJOB TYPE(*BATCH) JOB(77)",
        ] {
            screen.command = command.into();
            let route = screen.execute_command();
            assert_eq!(route.next, Some(ScreenId::WrkJob));
            assert_eq!(route.data.as_deref(), Some("77"));
        }
        for command in [
            "WRKJOB",
            "WRKJOB JOB(*)",
            "WRKJOB TYPE(*INTERACT) JOB(77)",
            "DSPJOBLOG JOB(*)",
            "WRKACTJOB TYPE(*INTERACT)",
        ] {
            let route = screen.route_interactive_command(command).unwrap();
            assert_eq!(route.next, Some(ScreenId::InteractiveJobs));
            assert_eq!(route.data.as_deref(), Some(command));
        }
        for command in [
            "WRKJOB JOB(0)",
            "WRKJOB 77",
            "WRKJOB TYPE(*BATCH) JOB(*)",
            "WRKJOB JOB(1) SESSION(bad)",
            "WRKJOB JOB(*ALL)",
            "WRKJOB JOB(18446744073709551616)",
            "WRKJOB JOB(7) JOB(77)",
            "WRKJOB JOB(77) USER(*ALL)",
        ] {
            assert!(
                screen
                    .route_interactive_command(command)
                    .is_none_or(|route| route.next.is_none()),
                "{command}"
            );
        }
        let mut offline = CommandLine::with_session(SessionContext::new(700100));
        assert!(
            offline
                .route_interactive_command("WRKJOB JOB(77)")
                .is_none()
        );
        assert!(!root.path().join("never-connected.sock").exists());
    }

    #[test]
    fn job_queue_command_has_an_interactive_operator_route() {
        let root = tempfile::tempdir().unwrap();
        let session =
            SessionContext::with_runtime(700100, root.path().join("never-connected.sock"));
        let mut screen = CommandLine::with_session(session);
        let route = screen
            .route_interactive_command("WRKJOBQ JOBQ(QBATCH)")
            .unwrap();
        assert_eq!(route.next, Some(ScreenId::WrkJobQueue));
        assert_eq!(route.data.as_deref(), Some("WRKJOBQ JOBQ(QBATCH)"));
    }

    #[test]
    fn user_job_prompt_accepts_named_profile_and_keeps_current_default() {
        let mut command = CommandLine::new();
        command.command = "WRKUSRJOB".into();
        command.start_prompt();
        assert_eq!(command.prompt_command.as_deref(), Some("WRKUSRJOB"));
        assert_eq!(command.prompt_fields.len(), 1);
        assert_eq!(command.prompt_fields[0].value, "*CURRENT");
        command.prompt_fields[0].value = "AGENT".into();
        assert!(command.finish_prompt());
        assert_eq!(command.command, "WRKUSRJOB USER(AGENT)");
    }

    #[test]
    fn authenticated_job_prompts_and_examples_keep_numbers_distinct_from_legacy_pids() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700100, root.path().join("not-connected.sock"));
        let mut command = CommandLine::with_session(session);
        command.command = "ENDJOB".into();
        command.start_prompt();
        assert_eq!(
            command
                .prompt_fields
                .iter()
                .map(|f| f.name)
                .collect::<Vec<_>>(),
            ["JOB", "OPTION"]
        );
        assert!(!command.finish_prompt());
        command.prompt_fields[0].value = "123".into();
        assert!(command.finish_prompt());
        assert_eq!(command.command, "ENDJOB JOB(123) OPTION(*CNTRLD)");
        let help = command.contextual_help().join("\n");
        assert!(help.contains("ENDJOB JOB(1)"));
        assert!(!help.contains("PID("));
        command.command = "WRKACTJOB".into();
        command.start_prompt();
        assert_eq!(
            command
                .prompt_fields
                .iter()
                .map(|p| p.name)
                .collect::<Vec<_>>(),
            ["SBS", "USER", "JOB", "SEQ", "OBJID", "TYPE"]
        );
        assert!(command.finish_prompt());
        assert_eq!(
            command.command,
            "WRKACTJOB SBS(*ALL) USER(*ALL) JOB(*ALL) SEQ(*JOBNBR)"
        );
        let mut legacy = CommandLine::with_session(SessionContext::new(700100));
        legacy.command = "ENDJOB".into();
        legacy.start_prompt();
        assert!(legacy.prompt_fields.iter().any(|f| f.name == "PID"));
        assert!(legacy.prompt_fields.iter().any(|f| f.name == "CONFIRM"));
    }

    #[test]
    fn authenticated_submit_prompt_preserves_jobd_queue_and_priority_inheritance() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700100, root.path().join("not-connected.sock"));
        let mut command = CommandLine::with_session(session);
        command.command = "SBMJOB CMD(CALL PGM(QGPL/QUICK)) JOBD(QGPL/MYDEF)".into();
        command.start_prompt();
        for name in ["JOBQ", "JOBPTY"] {
            assert_eq!(
                command
                    .prompt_fields
                    .iter()
                    .find(|f| f.name == name)
                    .unwrap()
                    .value,
                ""
            );
        }
        assert!(command.finish_prompt());
        assert!(command.command.contains("JOBD(QGPL/MYDEF)"));
        assert!(!command.command.contains("JOBQ("));
        assert!(!command.command.contains("JOBPTY("));
    }

    #[test]
    fn msgf_escape_prompt_preserves_call_local_fields_without_queue_defaults() {
        let root = tempfile::tempdir().unwrap();
        let session = SessionContext::with_runtime(700100, root.path().join("not-connected.sock"));
        let mut command = CommandLine::with_session(session);
        command.command =
            "SNDPGMMSG MSGF(QGPL/DEFS) MSGID(CPF1234) MSGTYPE(*ESCAPE) ARG1(text)".into();
        command.start_prompt();
        for name in ["TOMSGQ", "KEY"] {
            let field = command
                .prompt_fields
                .iter()
                .find(|f| f.name == name)
                .unwrap();
            assert!(!field.required);
            assert!(field.value.is_empty());
        }
        assert!(command.finish_prompt(), "{:?}", command.prompt_error);
        for field in [
            "MSGF(QGPL/DEFS)",
            "MSGID(CPF1234)",
            "MSGTYPE(*ESCAPE)",
            "ARG1(text)",
        ] {
            assert!(command.command.contains(field), "{}", command.command);
        }
        assert!(!command.command.contains("TOMSGQ("));
        assert!(!command.command.contains("KEY("));
    }
    #[test]
    fn f4_prompt_validation_cpf_error_for_required_field() {
        let mut cmd = CommandLine::new();
        cmd.command = "CALL".to_string();
        cmd.start_prompt();

        assert!(cmd.prompt_fields[0].required);

        cmd.prompt_fields[0].value = "".to_string();

        assert!(!cmd.finish_prompt());
        assert!(cmd.prompt_error.is_some());
        assert!(cmd.prompt_error.unwrap().contains("CPF0001"));
    }

    #[test]
    fn f4_prompt_validates_against_allowed_values() {
        let mut cmd = CommandLine::new();
        cmd.command = "PWRDWNSYS".to_string();
        cmd.start_prompt();

        for field in &mut cmd.prompt_fields {
            if field.name == "OPTION" {
                field.value = "INVALID".to_string();
                break;
            }
        }

        assert!(!cmd.finish_prompt());
        assert!(cmd.prompt_error.is_some());
        let error = cmd.prompt_error.unwrap();
        assert!(
            error.contains("CPF0002"),
            "Expected CPF0002 in error: {}",
            error
        );
    }
    #[test]
    fn batch_registry_commands_route_to_authenticated_read_only_view() {
        let mut screen = CommandLine::with_session(SessionContext::new(721));
        for command in [
            "L400WRKSBS",
            "L400DSPSBS SBS(QSYS/QBATCHSBS) OBJID(reviewed)",
        ] {
            let result = screen.route_interactive_command(command).unwrap();
            assert_eq!(result.next, Some(ScreenId::BatchRegistry));
            assert_eq!(result.data.as_deref(), Some(command));
        }
    }
}

#[cfg(test)]
mod journal_view_tests {
    use super::*;
    fn fixture() -> l400::service::Response {
        serde_json::from_str(include_str!(
            "../../../libl400/tests/fixtures/journal-committed-page.json"
        ))
        .unwrap()
    }
    fn screen(root: &std::path::Path) -> CommandLine {
        // Local UI state only. The client is never connected or executed;
        // no SignOn, caller identity, grants or authority are claimed by a fixture.
        CommandLine::with_session(SessionContext::with_runtime(
            std::process::id() as u64,
            root.join("never-connected.sock"),
        ))
    }
    fn draw(s: &mut CommandLine, w: u16) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, 24)).unwrap();
        t.draw(|f| s.render(f)).unwrap();
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    #[test]
    fn save_receipt_and_restore_prompt_preserve_every_digest_digit() {
        let root = tempfile::tempdir().unwrap();
        let hash = "0123456789abcdef".repeat(4);
        let mut response = fixture();
        response.message = format!("Saved DATA *LIB\nSHA256 {hash}");
        response.tables.truncate(1);
        response.tables[0].columns = ["SAVF", "OBJECT", "TYPE", "DATA_TYPE", "SHA256"]
            .map(String::from)
            .into();
        response.tables[0].rows = vec![
            ["WEEK1", "DATA", "*LIB", "3 files, 4 rows", &hash]
                .map(|s| Some(s.to_string()))
                .into(),
        ];
        for width in [80, 132] {
            let mut s = screen(root.path());
            s.show_output = true;
            s.receive_save(&response);
            let text = draw(&mut s, width);
            assert!(text.contains(&hash) && text.contains("SAVF(WEEK1)"));
            s.command = format!("RSTLIB LIB(DATA) SAVF(WEEK1) SHA256({hash}) CONFIRM(*YES)");
            s.start_prompt();
            assert!(s.finish_prompt());
            assert!(s.command.contains(&format!("SHA256({hash})")));
            assert!(s.command.contains("IDENTITY(*SAMEBOOT)"));
        }
        response.tables[0].rows[0][4] = Some("f".repeat(64));
        let mut s = screen(root.path());
        s.receive_save(&response);
        assert!(s.output.last().unwrap().contains("CPF9898"));
    }

    #[test]
    fn journal_page_presentation_scrolls_complete_validated_data_and_keeps_query() {
        let root = tempfile::tempdir().unwrap();
        let mut s = screen(root.path());
        let response = fixture();
        let query = "L400DSPJRN FILE(LIB/PF) FROMSEQ(1) MAXENT(2)";
        s.receive_journal(&response, query);
        assert_eq!(s.journal_query.as_deref(), Some(query));
        assert!(
            s.contextual_help()
                .iter()
                .any(|l| l.contains("never a commit watermark"))
        );
        for width in [80, 132] {
            s.output_scroll = 0;
            let mut observed = draw(&mut s, width);
            assert!(observed.contains("NOT a commit watermark"));
            for _ in 0..4 {
                s.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
                observed.push_str(&draw(&mut s, width));
            }
            assert!(s.output_scroll > 0);
            assert!(observed.contains("NEXT_FROMSEQ 21"));
            assert!(observed.contains("old_sql_role_not_a_person"));
            s.handle_key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE));
            assert!(s.output_scroll < s.output_limit);
        }
        assert!(!root.path().join("never-connected.sock").exists());
    }
    #[test]
    fn journal_error_or_changed_envelope_discards_previous_page_without_fallback() {
        let root = tempfile::tempdir().unwrap();
        let mut s = screen(root.path());
        let mut response = fixture();
        s.receive_journal(&response, "L400DSPJRN FILE(LIB/PF)");
        response.tables[1].rows[0][6] = Some("COMMIT_WATERMARK".into());
        s.receive_journal(&response, "L400DSPJRN FILE(LIB/PF)");
        assert!(s.journal_query.is_none());
        assert_eq!(s.output.len(), 1);
        assert!(!s.output[0].contains("old_sql_role"));
        response = fixture();
        s.receive_journal(&response, "L400DSPJRN FILE(LIB/PF)");
        response.code = "CPF2204".into();
        s.receive_journal(&response, "L400DSPJRN FILE(LIB/PF)");
        assert!(s.journal_query.is_none());
        assert_eq!(s.output.len(), 1);
        assert!(!s.output[0].contains("old_sql_role"));
    }
    #[test]
    fn journal_parameters_reopen_original_query_without_sending_a_command() {
        let root = tempfile::tempdir().unwrap();
        let mut s = screen(root.path());
        let query = "L400DSPJRN FILE(LIB/PF) FROMSEQ(1) MAXENT(2)";
        s.receive_journal(&fixture(), query);
        s.handle_key(KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE));
        assert_eq!(s.prompt_command.as_deref(), Some("L400DSPJRN"));
        assert!(
            s.prompt_fields
                .iter()
                .any(|f| f.name == "FROMSEQ" && f.value == "1")
        );
        assert!(!root.path().join("never-connected.sock").exists());
    }
}
