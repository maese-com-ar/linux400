use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::{SourceMemberInfo, create_source_member, list_members, resolve_l400_root};
use ratatui::{Frame, layout::Rect};
use std::collections::VecDeque;
use std::process::Command;

use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::style::*;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone)]
pub struct MemberInfo {
    revision: Option<String>,
    pub file_name: String,
    pub name: String,
    pub type_: String,
    pub text: String,
}

impl MemberInfo {
    fn is_sql(&self) -> bool {
        self.type_.eq_ignore_ascii_case("SQL")
    }

    fn is_file(&self) -> bool {
        matches!(
            self.type_.to_ascii_uppercase().as_str(),
            "PF" | "LF" | "DDS" | "DSPF" | "PRTF"
        )
    }
}

#[derive(Clone, Copy)]
enum MemberActionKind {
    Copy,
    Change,
    Delete,
}
#[derive(Clone)]
struct MemberAction {
    kind: MemberActionKind,
    member: String,
    revision: String,
}

pub struct WrkMbrPdm {
    session: crate::session::SessionContext,
    library: String,
    file: String,
    pattern: String,
    members: Vec<MemberInfo>,
    table: SubfileTable,
    queued_options: VecDeque<(MemberInfo, String)>,
    action: Option<MemberAction>,
    create_mode: bool,
    create_input: String,
    status_message: Option<String>,
    compile_prompt: Option<super::source_compile::CompilePrompt>,
    references: Option<super::source_references::SourceReferences>,
}

impl WrkMbrPdm {
    pub fn new(library: String, file: String) -> Self {
        Self::with_session(library, file, crate::session::SessionContext::new(0))
    }
    pub fn with_session(
        library: String,
        file: String,
        session: crate::session::SessionContext,
    ) -> Self {
        let mut screen = Self::with_selection(library, file, "*ALL".into(), session);
        screen.refresh();
        screen
    }
    pub(crate) fn with_selection(
        library: String,
        file: String,
        pattern: String,
        session: crate::session::SessionContext,
    ) -> Self {
        Self {
            session,
            library,
            file,
            pattern,
            members: Vec::new(),
            table: SubfileTable::new(vec!["Opt", "Member", "Type", "Text"], vec![3, 20, 12, 36]),
            queued_options: VecDeque::new(),
            action: None,
            create_mode: false,
            create_input: String::new(),
            status_message: None,
            compile_prompt: None,
            references: None,
        }
    }

    fn lib_path(&self) -> std::path::PathBuf {
        resolve_l400_root().join(&self.library)
    }

    fn load_members(&self) -> Result<Vec<MemberInfo>, String> {
        if self.session.uses_runtime() {
            let query = l400::cl::MemberSelection {
                file: format!("{}/{}", self.library, self.file),
                pattern: self.pattern.clone(),
            };
            let response = self
                .session
                .execute_runtime("WRKMBRPDM", &query.arguments())?;
            let table = response.tables.first().ok_or("Runtime omitted members")?;
            return table
                .rows
                .iter()
                .map(|row| {
                    let file_name = row
                        .first()
                        .and_then(Option::as_ref)
                        .ok_or("Missing member name")?
                        .clone();
                    Ok(MemberInfo {
                        revision: row.get(4).and_then(Option::as_ref).cloned(),
                        name: file_name
                            .split('.')
                            .next()
                            .unwrap_or(&file_name)
                            .to_string(),
                        file_name,
                        type_: row
                            .get(1)
                            .and_then(Option::as_ref)
                            .ok_or("Missing source type")?
                            .clone(),
                        text: row
                            .get(2)
                            .and_then(Option::as_ref)
                            .cloned()
                            .unwrap_or_default(),
                    })
                })
                .collect();
        }
        list_members(&self.lib_path(), &self.file)
            .map(|members| {
                members
                    .into_iter()
                    .filter(|member| l400::cl::selection_matches(&self.pattern, &member.file_name))
                    .map(Self::map_member)
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    fn map_member(member: SourceMemberInfo) -> MemberInfo {
        MemberInfo {
            revision: None,
            file_name: member.file_name,
            name: member.name,
            type_: member.type_,
            text: member.text,
        }
    }

    fn refresh(&mut self) {
        let selected = self
            .table
            .selected()
            .and_then(|index| self.members.get(index))
            .map(|member| member.file_name.clone());
        match self.load_members() {
            Ok(members) => {
                self.members = members;
                self.status_message = None;
            }
            Err(error) => {
                self.members.clear();
                self.status_message = Some(error);
            }
        }

        self.table.set_rows(
            self.members
                .iter()
                .map(|member| {
                    vec![
                        String::new(),
                        member.name.clone(),
                        member.type_.clone(),
                        member.text.clone(),
                    ]
                })
                .collect(),
        );
        if let Some(name) = selected {
            self.select_member_by_file_name(&name);
        }
    }

    fn select_member_by_file_name(&mut self, file_name: &str) {
        if let Some(index) = self
            .members
            .iter()
            .position(|member| member.file_name.eq_ignore_ascii_case(file_name))
        {
            self.table.select(index);
        }
    }

    fn selected_member_spec(&self) -> Option<String> {
        self.table
            .selected()
            .and_then(|index| self.members.get(index))
            .map(|member| format!("{}/{}/{}", self.library, self.file, member.file_name))
    }

    fn selected_program_spec(&self) -> Option<String> {
        self.table
            .selected()
            .and_then(|index| self.members.get(index))
            .filter(|member| !member.is_sql() && !member.is_file())
            .map(|member| {
                let stem = member.file_name.split('.').next().unwrap_or(&member.name);
                format!("{}/{}", self.library, stem.to_uppercase())
            })
    }

    fn selected_compile_command(&self) -> Option<String> {
        let member = self
            .table
            .selected()
            .and_then(|index| self.members.get(index))?;
        super::source_compile::command(&self.library, &self.file, &member.file_name, &member.type_)
    }

    fn selected_sql_module_command(&self) -> Option<String> {
        let m = self.table.selected().and_then(|i| self.members.get(i))?;
        super::source_compile::sql_module_command(&self.library, &self.file, &m.file_name, &m.type_)
    }
    fn run_toolchain_command(&mut self, command: String) -> bool {
        if self.session.uses_runtime() {
            let tokens = crate::cl_parser::tokenize_cl_command(&command);
            let result = self.session.execute_runtime(&tokens[0], &tokens[1..]);
            let diagnostics = if tokens[0] == "CALL" {
                0
            } else {
                self.session.source_diagnostics().len()
            };
            self.refresh();
            let success = result.is_ok();
            self.status_message = Some(match result {
                Err(error) if diagnostics > 0 => format!(
                    "{} {diagnostics} source diagnostics; edit member, F15=Next",
                    error.split_whitespace().next().unwrap_or("CPF0001")
                ),
                Ok(response) => format!("{} {}", response.code, response.message),
                Err(error) => error,
            });
            return success;
        }
        let success = match Command::new("l400cmd")
            .args(crate::cl_parser::tokenize_cl_command(&command))
            .output()
        {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let summary = stdout
                    .lines()
                    .chain(stderr.lines())
                    .last()
                    .unwrap_or("No compiler output.")
                    .to_string();
                self.status_message = Some(format!(
                    "{} status={} {}",
                    command,
                    output.status.code().unwrap_or_default(),
                    summary
                ));
                output.status.success()
            }
            Err(error) => {
                self.status_message = Some(format!("Error running {}: {}", command, error));
                false
            }
        };
        let message = self.status_message.clone();
        self.refresh();
        self.status_message = message;
        success
    }

    fn submit_options(&mut self) -> ScreenResult {
        let options = self.table.take_options();
        if options.is_empty() {
            return self.process_options();
        }
        if let Some((index, value)) = options
            .iter()
            .find(|(_, value)| !matches!(value.as_str(), "2" | "3" | "4" | "5" | "7" | "14" | "16"))
        {
            self.table.select(*index);
            self.status_message = Some(format!("Error: option {value} is not supported."));
            return ScreenResult::none();
        }
        self.queued_options
            .extend(options.into_iter().filter_map(|(index, value)| {
                self.members
                    .get(index)
                    .cloned()
                    .map(|member| (member, value))
            }));
        self.process_options()
    }

    fn process_options(&mut self) -> ScreenResult {
        while let Some((member, option)) = self.queued_options.pop_front() {
            if !self
                .members
                .iter()
                .any(|current| current.file_name.eq_ignore_ascii_case(&member.file_name))
            {
                self.status_message = Some(format!(
                    "Error: member {} is no longer available; remaining options cancelled.",
                    member.file_name
                ));
                self.queued_options.clear();
                return ScreenResult::none();
            }
            self.select_member_by_file_name(&member.file_name);
            match option.as_str() {
                "14" | "16" if member.is_sql() => {
                    // Always present the text for confirmation. Never infer a
                    // CALL target for a same-named program from a SQL member.
                    self.queued_options.clear();
                    return ScreenResult::with_data(
                        ScreenId::StrSeu,
                        format!("{}/{}/{}", self.library, self.file, member.file_name),
                    );
                }
                "16" if member.is_file() => {
                    self.status_message =
                        Some("File source cannot be called. Use 14 to compile.".into());
                    self.queued_options.clear();
                    return ScreenResult::none();
                }
                "2" | "5" => {
                    return ScreenResult::with_data(
                        if option == "5" {
                            ScreenId::DisplaySource
                        } else {
                            ScreenId::StrSeu
                        },
                        format!("{}/{}/{}", self.library, self.file, member.file_name),
                    );
                }
                "3" | "4" | "7" => {
                    let kind = match option.as_str() {
                        "3" => MemberActionKind::Copy,
                        "4" => MemberActionKind::Delete,
                        _ => MemberActionKind::Change,
                    };
                    self.begin_action(kind);
                    if let Some(action) = self.action.as_mut() {
                        action.revision = member.revision.unwrap_or_default();
                        action.member = member.file_name;
                        return ScreenResult::none();
                    }
                    self.queued_options.clear();
                    return ScreenResult::none();
                }
                "14" => {
                    if let Some(command) = super::source_compile::command(
                        &self.library,
                        &self.file,
                        &member.file_name,
                        &member.type_,
                    ) {
                        if !self.run_toolchain_command(command) {
                            self.queued_options.clear();
                            return ScreenResult::none();
                        }
                    } else {
                        self.status_message = Some(format!(
                            "Error: source type {} cannot be compiled.",
                            member.type_
                        ));
                        self.queued_options.clear();
                        return ScreenResult::none();
                    }
                }
                "16" => {
                    let stem = member.file_name.split('.').next().unwrap_or(&member.name);
                    if !self.run_toolchain_command(format!(
                        "CALL PGM({}/{})",
                        self.library,
                        stem.to_uppercase()
                    )) {
                        self.queued_options.clear();
                        return ScreenResult::none();
                    }
                }
                _ => unreachable!("validated PDM option"),
            }
        }
        ScreenResult::none()
    }

    fn begin_action(&mut self, kind: MemberActionKind) {
        if !self.session.uses_runtime() {
            self.status_message =
                Some("Error: member administration requires the runtime service".into());
            return;
        }
        let Some(member) = self.table.selected().and_then(|i| self.members.get(i)) else {
            return;
        };
        let Some(revision) = &member.revision else {
            self.status_message = Some("Error: refresh the member list".into());
            return;
        };
        self.create_input = if matches!(kind, MemberActionKind::Change) {
            format!("{} {}", member.type_, member.text)
        } else {
            String::new()
        };
        self.action = Some(MemberAction {
            kind,
            member: member.file_name.clone(),
            revision: revision.clone(),
        });
    }
    fn handle_action_key(&mut self, key: KeyEvent) -> ScreenResult {
        let Some(action) = self.action.clone() else {
            return ScreenResult::none();
        };
        match key.code {
            KeyCode::Esc | KeyCode::F(12) => {
                self.action = None;
                self.queued_options.clear();
                self.create_input.clear();
                self.status_message = Some("Member operation cancelled.".into());
            }
            KeyCode::Enter => {
                let quote = l400::cl::quote_value;
                let source = format!("{}/{}", self.library, self.file);
                let result = (|| {
                    let mut args = vec![
                        format!("FILE({})", quote(&source)),
                        format!("MBR({})", quote(&action.member)),
                        format!("REVISION({})", quote(&action.revision)),
                    ];
                    let command = match action.kind {
                        MemberActionKind::Delete => "RMVM",
                        MemberActionKind::Change => {
                            let (kind, text) = self
                                .create_input
                                .trim()
                                .split_once(' ')
                                .unwrap_or((self.create_input.trim(), ""));
                            if kind.is_empty() {
                                return Err("Error: enter a source type".into());
                            }
                            args.push(format!("SRCTYPE({})", quote(kind)));
                            args.push(format!("TEXT({})", quote(text)));
                            "CHGPFM"
                        }
                        MemberActionKind::Copy => {
                            let target = self.create_input.trim();
                            let (tofile, tomember) =
                                if let Some((file, member)) = target.rsplit_once('/') {
                                    (file, member)
                                } else {
                                    (source.as_str(), target)
                                };
                            if tomember.is_empty() {
                                return Err("Error: enter a target member".into());
                            }
                            args = vec![
                                format!("FROMFILE({})", quote(&source)),
                                format!("FROMMBR({})", quote(&action.member)),
                                format!("REVISION({})", quote(&action.revision)),
                                format!("TOFILE({})", quote(tofile)),
                                format!("TOMBR({})", quote(tomember)),
                                "TOREVISION(*NEW)".into(),
                            ];
                            "CPYSRCF"
                        }
                    };
                    self.session.execute_runtime(command, &args)
                })();
                match result {
                    Ok(response) => {
                        self.action = None;
                        self.create_input.clear();
                        self.refresh();
                        self.status_message =
                            Some(format!("{} {}", response.code, response.message));
                        return self.process_options();
                    }
                    Err(error) => {
                        self.action = None;
                        self.queued_options.clear();
                        self.status_message = Some(error);
                    }
                }
            }
            KeyCode::Backspace => {
                self.create_input.pop();
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && self.create_input.len() < 512 =>
            {
                self.create_input.push(c);
            }
            _ => {}
        }
        ScreenResult::none()
    }

    fn normalized_new_member_name(&self) -> String {
        let trimmed = self.create_input.trim().to_uppercase();
        if trimmed.contains('.') {
            trimmed
        } else {
            format!("{trimmed}.CLP")
        }
    }

    fn handle_create_mode_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::Esc | KeyCode::F(12) => {
                self.create_mode = false;
                self.create_input.clear();
                self.status_message = Some("Create member cancelled.".to_string());
                ScreenResult::none()
            }
            KeyCode::Enter => {
                let member_name = self.normalized_new_member_name();
                if member_name == ".CLP" {
                    self.status_message = Some("Enter a member name.".to_string());
                    return ScreenResult::none();
                }

                let result = if self.session.uses_runtime() {
                    self.session
                        .execute_runtime(
                            "ADDPFM",
                            &[
                                format!(
                                    "FILE({})",
                                    l400::cl::quote_value(&format!(
                                        "{}/{}",
                                        self.library, self.file
                                    ))
                                ),
                                format!("MBR({})", l400::cl::quote_value(&member_name)),
                            ],
                        )
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                } else {
                    create_source_member(&self.lib_path(), &self.file, &member_name)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                };
                match result {
                    Ok(_) => {
                        self.create_mode = false;
                        self.create_input.clear();
                        self.refresh();
                        self.select_member_by_file_name(&member_name);
                        self.status_message = Some(format!("Member {} created.", member_name));
                    }
                    Err(error) => {
                        self.status_message = Some(format!("Error creating member: {}", error));
                    }
                }
                ScreenResult::none()
            }
            KeyCode::Backspace => {
                self.create_input.pop();
                ScreenResult::none()
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.create_input.push(c);
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl Default for WrkMbrPdm {
    fn default() -> Self {
        Self::new("QSYS".to_string(), "QCLSRC".to_string())
    }
}

impl Screen for WrkMbrPdm {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (self.references.is_none()
            && self.compile_prompt.is_none()
            && !self.create_mode
            && self.action.is_none())
        .then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        self.status_message.as_deref()
    }

    fn activate(&mut self) -> ScreenResult {
        self.refresh();
        self.process_options()
    }

    fn contextual_help(&self) -> Vec<String> {
        if let Some(view) = &self.references {
            return view.help();
        }
        if let Some(prompt) = &self.compile_prompt {
            return prompt.help();
        }
        if self.create_mode {
            return vec![
                "Create source member".into(),
                "Enter a name and optional extension, then press Enter.".into(),
                "Without an extension the source type defaults to CLP.".into(),
                "F12 or Esc cancels creation.".into(),
            ];
        }
        if let Some(action) = &self.action {
            let instruction = match action.kind {
                MemberActionKind::Copy => {
                    "Enter the target member or LIB/FILE/MBR; existing members are not replaced."
                }
                MemberActionKind::Change => "Enter the source type, a space, and the description.",
                MemberActionKind::Delete => "Enter removes the displayed member.",
            };
            return vec![
                format!("Source member {}", action.member),
                instruction.into(),
                "F12 or Esc cancels this operation and all remaining submitted options.".into(),
            ];
        }
        [
            "WRKMBRPDM - Work with source members",
            "Enter options in Opt fields, then press Enter to submit all rows.",
            "2=Edit  3=Copy  4=Remove  5=Display  7=Change  14=Compile  16=Run",
            "Options run in list order; each removal requires confirmation.",
            "F12 cancels the current operation and remaining submitted options.",
            "Up/Down or Tab moves between rows; Page Up/Down changes page.",
            "F6 creates a member. F14 compiles the selected member.",
            "F4 opens compiler options. Ctrl+F4 opens an explicit COBSQL2 module build (CBL only), not a program.",
            "F7 shows direct captured program inputs referring to the selected source member.",
            "COBSQL2 modules need a caller-supplied ABI1 SQL context; installed SQL program integration is pending.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn render(&mut self, frame: &mut Frame) {
        if let Some(view) = &mut self.references {
            view.render(frame);
            return;
        }
        if let Some(prompt) = &mut self.compile_prompt {
            prompt.render(frame);
            return;
        }
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, "WRKMBRPDM", "Work with Members Using PDM");
        classic::line(
            frame,
            area,
            2,
            2,
            format!(
                "File: {}    Library: {}    Member: {}",
                self.file, self.library, self.pattern
            ),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            4,
            2,
            "Type options, press Enter.",
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            5,
            2,
            "2=Edit  3=Copy  4=Remove  5=Display  7=Change  14=Compile  16=Run",
            STYLE_NORMAL,
        );
        self.table.render(
            frame,
            Rect::new(
                area.x + 1,
                area.y + 7,
                area.width.saturating_sub(2),
                area.height.saturating_sub(12),
            ),
        );
        self.render_status(
            frame,
            Rect::new(
                area.x + 2,
                area.bottom().saturating_sub(4),
                area.width.saturating_sub(4),
                2,
            ),
        );
        self.render_help(
            frame,
            Rect::new(
                area.x + 2,
                area.bottom().saturating_sub(2),
                area.width.saturating_sub(4),
                2,
            ),
        );
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some(view) = &mut self.references {
            if view.handle(key) {
                self.references = None;
            }
            return ScreenResult::none();
        }
        if let Some(prompt) = &mut self.compile_prompt {
            match prompt.handle(key) {
                super::source_compile::PromptResult::Pending => {}
                super::source_compile::PromptResult::Cancelled => self.compile_prompt = None,
                super::source_compile::PromptResult::Compile(command) => {
                    self.compile_prompt = None;
                    self.run_toolchain_command(command);
                }
            }
            return ScreenResult::none();
        }
        if self.action.is_some() {
            return self.handle_action_key(key);
        }
        if self.create_mode {
            return self.handle_create_mode_key(key);
        }

        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) => {
                self.queued_options.clear();
                ScreenResult::goto(ScreenId::PdmBrowser)
            }
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(6) => {
                self.create_mode = true;
                self.create_input.clear();
                self.status_message = Some("New member: type a name and press Enter.".to_string());
                ScreenResult::none()
            }
            KeyCode::F(14) | KeyCode::F(16)
                if self
                    .table
                    .selected()
                    .and_then(|index| self.members.get(index))
                    .is_some_and(MemberInfo::is_sql) =>
            {
                self.queued_options.clear();
                ScreenResult::with_data(ScreenId::StrSeu, self.selected_member_spec().unwrap())
            }
            KeyCode::F(16) => {
                if let Some(pgm) = self.selected_program_spec() {
                    self.run_toolchain_command(format!("CALL PGM({pgm})"));
                } else {
                    self.status_message = Some("No program selected.".to_string());
                }
                ScreenResult::none()
            }
            KeyCode::F(14) => {
                if let Some(command) = self.selected_compile_command() {
                    self.run_toolchain_command(command);
                } else {
                    self.status_message = Some("No source member selected.".to_string());
                }
                ScreenResult::none()
            }
            KeyCode::F(4) => {
                let prompt = (if super::source_compile::sql_module_key(key) {
                    self.selected_sql_module_command()
                } else {
                    self.selected_compile_command()
                })
                .ok_or("No source member selected".to_string())
                .and_then(|command| {
                    let revision = self
                        .table
                        .selected()
                        .and_then(|i| self.members.get(i))
                        .and_then(|m| m.revision.clone())
                        .ok_or("Refresh the source members before compiling")?;
                    super::source_compile::CompilePrompt::new(
                        self.session.clone(),
                        command,
                        revision,
                    )
                });
                match prompt {
                    Ok(prompt) => self.compile_prompt = Some(prompt),
                    Err(error) => self.status_message = Some(format!("CPF0001 {error}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(7) => {
                let view = self
                    .table
                    .selected()
                    .and_then(|i| self.members.get(i))
                    .ok_or("Select a source member".to_string())
                    .and_then(|member| {
                        let revision = member
                            .revision
                            .clone()
                            .ok_or("Refresh members before references")?;
                        super::source_references::SourceReferences::new(
                            self.session.clone(),
                            format!("{}/{}", self.library, self.file),
                            member.file_name.clone(),
                            revision,
                        )
                    });
                match view {
                    Ok(view) => self.references = Some(view),
                    Err(e) => self.status_message = Some(format!("CPF0006 {e}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(17) => {
                if let Some(pgm) = self.selected_program_spec() {
                    self.run_toolchain_command(format!("CRTPGM PGM({pgm})"));
                } else {
                    self.status_message = Some("No source member selected.".to_string());
                }
                ScreenResult::none()
            }
            KeyCode::Up | KeyCode::BackTab => {
                self.table.select_prev();
                ScreenResult::none()
            }
            KeyCode::Down | KeyCode::Tab => {
                self.table.select_next();
                ScreenResult::none()
            }
            KeyCode::PageUp => {
                self.table.page_up();
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.table.page_down();
                ScreenResult::none()
            }
            KeyCode::Enter => self.submit_options(),
            KeyCode::F(15) => self
                .selected_member_spec()
                .map(|member| ScreenResult::with_data(ScreenId::StrSeu, member))
                .unwrap_or_else(ScreenResult::none),
            _ => ScreenResult::none(),
        }
    }
}

impl WrkMbrPdm {
    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let message = if let Some(action) = &self.action {
            match action.kind {
                MemberActionKind::Copy => format!(
                    "Copy {} to member or LIB/FILE/MBR> {}",
                    action.member, self.create_input
                ),
                MemberActionKind::Change => format!("Type and text> {}", self.create_input),
                MemberActionKind::Delete => {
                    format!("Remove member {}? Enter=Confirm F12=Cancel", action.member)
                }
            }
        } else if self.create_mode {
            format!("Create member> {}", self.create_input)
        } else {
            self.status_message.clone().unwrap_or_default()
        };
        let cpf = CpfMessage::from_status(message);
        cpf.render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if self.create_mode || self.action.is_some() {
            HelpBar::new()
                .command("WRKMBRPDM")
                .actions(vec![
                    HelpAction::new("Enter", "Confirm"),
                    HelpAction::new("F12", "Cancel"),
                    HelpAction::new("Esc", "Cancel"),
                ])
                .render(frame, area);
        } else {
            HelpBar::new()
                .command("WRKMBRPDM")
                .actions(vec![
                    HelpAction::new("F3", "Exit"),
                    HelpAction::new("F5", "Refresh"),
                    HelpAction::new("F6", "Create"),
                    HelpAction::new("F4", "Options"),
                    HelpAction::new("F7", "Refs"),
                    HelpAction::new("F14", "Compile"),
                ])
                .render(frame, area);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f14_command_uses_member_type() {
        let mut screen = WrkMbrPdm::new("QGPL".to_string(), "QCSRC".to_string());
        screen.members = vec![MemberInfo {
            revision: None,
            file_name: "HELLO.C".to_string(),
            name: "HELLO".to_string(),
            type_: "C".to_string(),
            text: String::new(),
        }];
        screen.table.set_rows(vec![vec![
            String::new(),
            "HELLO".into(),
            "C".into(),
            String::new(),
        ]]);
        screen.table.select(0);

        assert!(
            screen
                .selected_compile_command()
                .expect("compile command")
                .starts_with("CRTPGM")
        );
    }

    fn member_screen() -> WrkMbrPdm {
        let mut screen = WrkMbrPdm::new("QGPL".into(), "QCLSRC".into());
        screen.members = ["FIRST.CLP", "SECOND.CLP", "THIRD.CLP"]
            .into_iter()
            .map(|name| MemberInfo {
                revision: None,
                file_name: name.into(),
                name: name.into(),
                type_: "CLP".into(),
                text: String::new(),
            })
            .collect();
        screen.table.set_rows(
            screen
                .members
                .iter()
                .map(|m| {
                    vec![
                        String::new(),
                        m.name.clone(),
                        m.type_.clone(),
                        m.text.clone(),
                    ]
                })
                .collect(),
        );
        screen
    }

    #[test]
    fn sql_options_open_the_source_and_never_call_an_unrelated_program() {
        for action in ["14", "16"] {
            let mut screen = member_screen();
            screen.members[0].file_name = "FIRST.SQL".into();
            screen.members[0].type_ = "SQL".into();
            screen
                .queued_options
                .push_back((screen.members[0].clone(), action.into()));
            screen
                .queued_options
                .push_back((screen.members[1].clone(), "16".into()));
            let r = screen.process_options();
            assert_eq!(r.next, Some(ScreenId::StrSeu));
            assert_eq!(r.data.as_deref(), Some("QGPL/QCLSRC/FIRST.SQL"));
            assert!(screen.queued_options.is_empty());
            assert!(screen.selected_program_spec().is_none());
            for kind in ["PF", "LF", "DSPF", "PRTF", "DDS"] {
                screen.members[0].type_ = kind.into();
                assert!(screen.selected_program_spec().is_none());
            }
        }
    }

    #[test]
    fn submitted_options_resume_in_row_order_and_display_is_read_only() {
        let mut screen = member_screen();
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::Char('2'))).next,
            None
        );
        screen.handle_key(KeyEvent::from(KeyCode::Down));
        screen.handle_key(KeyEvent::from(KeyCode::Char('5')));
        let first = screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(first.next, Some(ScreenId::StrSeu));
        assert_eq!(first.data.as_deref(), Some("QGPL/QCLSRC/FIRST.CLP"));
        // Simulate removal/reordering while the child display is open.
        screen.members.reverse();
        let second = screen.process_options();
        assert_eq!(second.next, Some(ScreenId::DisplaySource));
        assert_eq!(second.data.as_deref(), Some("QGPL/QCLSRC/SECOND.CLP"));
        assert!(screen.queued_options.is_empty());
    }

    #[test]
    fn invalid_option_rejects_the_whole_submission() {
        let mut screen = member_screen();
        screen.handle_key(KeyEvent::from(KeyCode::Char('2')));
        screen.handle_key(KeyEvent::from(KeyCode::Down));
        screen.handle_key(KeyEvent::from(KeyCode::Char('9')));
        assert_eq!(screen.handle_key(KeyEvent::from(KeyCode::Enter)).next, None);
        assert!(screen.queued_options.is_empty());
        assert!(
            screen
                .status_message
                .as_deref()
                .unwrap()
                .contains("not supported")
        );
    }

    #[test]
    fn two_digit_options_do_not_execute_on_entry() {
        let mut screen = member_screen();
        screen.handle_key(KeyEvent::from(KeyCode::Char('1')));
        screen.handle_key(KeyEvent::from(KeyCode::Char('4')));
        assert_eq!(screen.table.take_options(), vec![(0, "14".into())]);
        assert!(screen.queued_options.is_empty());
    }

    #[test]
    fn removing_a_queued_member_stops_the_batch_without_opening_another_member() {
        let mut screen = member_screen();
        screen.handle_key(KeyEvent::from(KeyCode::Char('5')));
        screen.handle_key(KeyEvent::from(KeyCode::Down));
        screen.handle_key(KeyEvent::from(KeyCode::Char('2')));
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::Enter)).next,
            Some(ScreenId::DisplaySource)
        );
        screen.members.remove(1);
        assert_eq!(screen.process_options().next, None);
        assert!(screen.queued_options.is_empty());
        assert!(
            screen
                .status_message
                .as_deref()
                .unwrap()
                .contains("SECOND.CLP is no longer available")
        );
    }
}
