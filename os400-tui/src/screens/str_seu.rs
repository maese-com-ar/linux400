use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::resolve_l400_root;
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
};
use std::path::PathBuf;
use std::process::Command;

use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::style::*;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
mod buffer;
mod line_commands;
mod record_view;
mod sql;
mod step;

pub struct StrSeu {
    read_only: bool,
    load_error: Option<String>,
    visible_rows: usize,
    horizontal_scroll: usize,
    runtime: Option<crate::session::SessionContext>,
    revision: Option<String>,
    source_type: Option<String>,
    path: PathBuf,
    title: String,
    lines: Vec<String>,
    cursor_row: usize,
    cursor_col: usize,
    scroll_offset: usize,
    modified: bool,
    status_msg: Option<String>,
    diagnostic_index: Option<usize>,
    undo_snapshot: Option<Vec<String>>,
    find_mode: bool,
    goto_mode: bool,
    column_mode: bool,
    line_command_mode: bool,
    compile_prompt: Option<super::source_compile::CompilePrompt>,
    sql: Option<sql::MemberSql>,
    references: Option<super::source_references::SourceReferences>,
    symbols: Option<l400_source_tools::RpgReferences>,
    local_debug_request: Option<l400_source_tools::debugger::dialog::Request>,
    step: Option<step::Debugger>,
    records: Option<record_view::RecordView>,
    overwrite: bool,
    cobol_fixed: bool,
    prompt_buffer: String,
    find_term: String,
    pending_discard: Option<DiscardAction>,
    return_to: ScreenId,
    return_data: Option<String>,
}

#[derive(Clone, Copy)]
enum DiscardAction {
    Reload,
    Exit,
}

impl StrSeu {
    pub fn new(
        path: PathBuf,
        title: String,
        return_to: ScreenId,
        return_data: Option<String>,
    ) -> Self {
        let (mut lines, load_error) = match buffer::read_local(&path) {
            Ok(content) => (content.split('\n').map(str::to_string).collect(), None),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(error) => (Vec::new(), Some(source_load_error(&error))),
        };
        if lines.is_empty() {
            lines.push(String::new());
        }

        Self {
            read_only: false,
            status_msg: load_error.clone(),
            load_error,
            visible_rows: 10,
            horizontal_scroll: 0,
            runtime: None,
            revision: None,
            source_type: None,
            path,
            title,
            lines,
            cursor_row: 0,
            cursor_col: 0,
            scroll_offset: 0,
            modified: false,
            diagnostic_index: None,
            undo_snapshot: None,
            find_mode: false,
            goto_mode: false,
            column_mode: false,
            line_command_mode: false,
            compile_prompt: None,
            sql: None,
            references: None,
            symbols: None,
            local_debug_request: None,
            step: None,
            records: None,
            overwrite: false,
            cobol_fixed: false,
            prompt_buffer: String::new(),
            find_term: String::new(),
            pending_discard: None,
            return_to,
            return_data,
        }
    }

    pub fn from_member_spec(
        library: &str,
        file: &str,
        member: &str,
        return_to: ScreenId,
        return_data: Option<String>,
    ) -> Self {
        let path = resolve_l400_root().join(library).join(file).join(member);
        let title = format!("{}/{}/{}", library, file, member);
        Self::new(path, title, return_to, return_data)
    }

    pub fn from_member_spec_with_session(
        library: &str,
        file: &str,
        member: &str,
        return_to: ScreenId,
        return_data: Option<String>,
        session: crate::session::SessionContext,
    ) -> Self {
        if !session.uses_runtime() {
            return Self::from_member_spec(library, file, member, return_to, return_data);
        }
        let mut editor = Self::new(
            PathBuf::new(),
            format!("{library}/{file}/{member}"),
            return_to,
            return_data,
        );
        editor.runtime = Some(session);
        editor.reload();
        editor
    }

    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    fn previous_column(&self) -> usize {
        self.lines[self.cursor_row][..self.cursor_col]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn next_column(&self) -> usize {
        self.cursor_col
            + self.lines[self.cursor_row][self.cursor_col..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn back_result(&self) -> ScreenResult {
        ScreenResult {
            next: Some(self.return_to),
            data: self.return_data.clone(),
        }
    }

    fn save(&mut self) -> bool {
        if self.refuse_failed_load() {
            return false;
        }
        if let Err(error) = buffer::validate_lines(&self.lines) {
            self.status_msg = Some(format!("CPF0006 {error}; source was not saved."));
            return false;
        }
        let content = self.lines.join("\n");
        let result = if let Some(session) = &self.runtime {
            (|| {
                let (library, file, member) = self.member_parts().ok_or("Invalid source member")?;
                let revision = self
                    .revision
                    .as_deref()
                    .ok_or("Load the source before saving")?;
                let document = session.source_document(
                    &format!("{library}/{file}"),
                    member,
                    Some((&content, revision)),
                )?;
                Ok(Some(document.revision))
            })()
        } else {
            std::fs::write(&self.path, content)
                .map(|_| None)
                .map_err(|e| e.to_string())
        };
        match result {
            Ok(revision) => {
                self.revision = revision;
                self.modified = false;
                self.undo_snapshot = None;
                self.status_msg = Some("Member saved.".into());
                true
            }
            Err(error) => {
                self.status_msg = Some(format!("Error saving member: {error}"));
                false
            }
        }
    }

    fn reload(&mut self) {
        self.diagnostic_index = None;
        if let Some(session) = &self.runtime {
            let result: Result<_, String> = (|| {
                let (library, file, member) = self.member_parts().ok_or("Invalid source member")?;
                let document =
                    session.source_document(&format!("{library}/{file}"), member, None)?;
                buffer::validate_text(&document.content).map_err(str::to_string)?;
                Ok(document)
            })();
            match result {
                Ok(document) => {
                    self.lines = document.content.split('\n').map(str::to_string).collect();
                    self.revision = Some(document.revision);
                    self.source_type = Some(document.source_type);
                    self.cursor_row = 0;
                    self.cursor_col = 0;
                    self.scroll_offset = 0;
                    self.modified = false;
                    self.undo_snapshot = None;
                    self.load_error = None;
                    self.status_msg = Some("Member reloaded.".into());
                }
                Err(error) => {
                    self.load_error = Some(source_load_error(&error));
                    self.status_msg = self.load_error.clone();
                }
            }
            return;
        }
        match buffer::read_local(&self.path) {
            Ok(content) => {
                self.lines = content.split('\n').map(str::to_string).collect();
                if self.lines.is_empty() {
                    self.lines.push(String::new());
                }
                self.cursor_row = 0;
                self.cursor_col = 0;
                self.scroll_offset = 0;
                self.modified = false;
                self.undo_snapshot = None;
                self.load_error = None;
                self.status_msg = Some("Member reloaded.".to_string());
            }
            Err(error) => {
                self.load_error = Some(source_load_error(&error));
                self.status_msg = self.load_error.clone();
            }
        }
    }

    fn refuse_failed_load(&mut self) -> bool {
        if let Some(error) = &self.load_error {
            self.status_msg = Some(error.clone());
            true
        } else {
            false
        }
    }

    fn member_parts(&self) -> Option<(&str, &str, &str)> {
        let mut parts = self.title.split('/');
        let library = parts.next()?;
        let file = parts.next()?;
        let member = parts.next()?;
        Some((library, file, member))
    }

    fn program_spec(&self) -> Option<String> {
        self.member_parts().map(|(library, _file, member)| {
            let stem = member.split('.').next().unwrap_or(member).to_uppercase();
            format!("{library}/{stem}")
        })
    }

    fn member_type(&self) -> String {
        if let Some(source_type) = &self.source_type {
            return source_type.clone();
        }
        self.member_parts()
            .and_then(|(_, _, member)| member.rsplit_once('.').map(|(_, ext)| ext.to_uppercase()))
            .unwrap_or_else(|| "CLP".to_string())
    }

    fn compile_command(&self) -> Option<String> {
        let (library, file, member) = self.member_parts()?;
        let command = super::source_compile::command(library, file, member, &self.member_type())?;
        Some(if self.is_cobol() {
            format!("{command} SRCFMT({})", self.cobol_format())
        } else {
            command
        })
    }

    fn is_cobol(&self) -> bool {
        matches!(
            self.member_type().to_ascii_uppercase().as_str(),
            "CBL" | "CBLLE" | "COB" | "COBOL"
        )
    }

    fn cobol_format(&self) -> &'static str {
        if self.cobol_fixed { "*FIXED" } else { "*FREE" }
    }

    fn fixed_columns_available(&mut self) -> bool {
        if ascii_columns(&self.lines[self.cursor_row]) {
            true
        } else {
            self.status_msg = Some(
                "CPF0006 Column editing requires ASCII without tabs or controls; use Insert mode."
                    .into(),
            );
            false
        }
    }

    fn run_toolchain_command(&mut self, command: String) {
        if self.refuse_failed_load() {
            return;
        }
        if self.modified && !self.save() {
            return;
        }
        if let Some(session) = &self.runtime {
            let tokens = crate::cl_parser::tokenize_cl_command(&command);
            let result = session.execute_runtime(&tokens[0], &tokens[1..]);
            let count = session.source_diagnostics().len();
            self.diagnostic_index = None;
            self.status_msg = Some(match result {
                Ok(response) if count > 0 => format!(
                    "{} {} ({count} source diagnostics; F15=Next)",
                    response.code,
                    response
                        .message
                        .lines()
                        .next()
                        .unwrap_or("Compilation completed")
                ),
                Ok(response) => format!("{} {}", response.code, response.message),
                Err(error) if count > 0 => format!(
                    "{} {count} source diagnostics; F15=Next F18=Previous",
                    error.split_whitespace().next().unwrap_or("CPF0001")
                ),
                Err(error) => error,
            });
            return;
        }
        match Command::new("l400cmd")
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
                self.status_msg = Some(format!(
                    "{} status={} {}",
                    command,
                    output.status.code().unwrap_or_default(),
                    summary
                ));
            }
            Err(error) => {
                self.status_msg = Some(format!("Error running {}: {}", command, error));
            }
        }
    }

    fn navigate_diagnostic(&mut self, previous: bool) {
        if self.modified {
            self.status_msg =
                Some("CPF0006 Save and compile before navigating diagnostics.".into());
            return;
        }
        let Some(session) = self.runtime.clone() else {
            self.status_msg =
                Some("CPF0006 Source diagnostics require authenticated compilation.".into());
            return;
        };
        let Some((library, file, member)) = self.member_parts() else {
            return;
        };
        let source = format!("{library}/{file}({member})").to_ascii_uppercase();
        let records = session.source_diagnostics();
        let matching: Vec<_> = records.iter().filter(|d| d.source == source).collect();
        if matching.is_empty() {
            self.status_msg = Some(match records.first() {
                Some(d) => format!(
                    "CPF0006 Diagnostic in {} line {}; open that member.",
                    d.source, d.line
                ),
                None => "CPF0000 No captured source diagnostics; compile the member first.".into(),
            });
            return;
        }
        let index = match self.diagnostic_index {
            None if previous => matching.len() - 1,
            None => 0,
            Some(i) if previous => (i + matching.len() - 1) % matching.len(),
            Some(i) => (i + 1) % matching.len(),
        };
        let diagnostic = matching[index];
        let fresh = session.source_document(&format!("{library}/{file}"), member, None);
        let fresh = match fresh {
            Ok(source) => source,
            Err(error) => {
                self.status_msg = Some(format!("CPF0001 Diagnostic source unavailable: {error}"));
                return;
            }
        };
        if l400::spool::digest(fresh.content.as_bytes()) != diagnostic.source_sha256
            || l400::spool::digest(self.lines.join("\n").as_bytes()) != diagnostic.source_sha256
            || diagnostic.line > self.lines.len()
        {
            self.status_msg =
                Some("CPF0006 Source changed; reload and compile before navigating.".into());
            return;
        }
        self.cursor_row = diagnostic.line - 1;
        let line = &self.lines[self.cursor_row];
        self.cursor_col = diagnostic_column(line, diagnostic.column);
        self.ensure_cursor_in_bounds();
        self.diagnostic_index = Some(index);
        self.status_msg = Some(format!(
            "{} {} {} line {}{}: {}",
            if diagnostic.level == "ERROR" {
                "CPF0001"
            } else {
                "CPF0000"
            },
            diagnostic.level,
            diagnostic.source,
            diagnostic.line,
            diagnostic
                .column
                .map(|c| format!(" column {c}"))
                .unwrap_or_default(),
            diagnostic.message
        ));
    }

    fn begin_edit(&mut self) {
        if self.undo_snapshot.is_none() {
            self.undo_snapshot = Some(self.lines.clone());
        }
        self.modified = true;
    }

    fn admit_growth(&mut self, added: usize) -> bool {
        match buffer::check_growth(&self.lines, added) {
            Ok(()) => true,
            Err(error) => {
                self.status_msg = Some(format!("CPF0006 {error}; source unchanged."));
                false
            }
        }
    }

    fn prompt_active(&self) -> bool {
        self.find_mode || self.goto_mode || self.column_mode || self.line_command_mode
    }

    fn apply_line_command(&mut self) {
        match line_commands::apply(&self.lines, self.cursor_row, &self.prompt_buffer) {
            Ok(Some(edit)) => {
                self.begin_edit();
                self.lines = edit.lines;
                self.cursor_row = edit.row;
                self.cursor_col = 0;
                self.ensure_cursor_in_bounds();
                self.status_msg =
                    Some("CPF0000 Line command applied to buffer; save when ready.".into());
            }
            Ok(None) => self.status_msg = Some("CPF0000 Line command makes no change.".into()),
            Err(error) => self.status_msg = Some(format!("CPF0006 Line command: {error}")),
        }
    }

    fn undo(&mut self) {
        if let Some(lines) = self.undo_snapshot.take() {
            self.lines = lines;
            self.ensure_cursor_in_bounds();
            self.modified = true;
            self.status_msg = Some("Undo complete.".to_string());
        } else {
            self.status_msg = Some("Nothing to undo.".to_string());
        }
    }

    fn find_next(&mut self) {
        let needle = self.prompt_buffer.trim().to_string();
        if needle.is_empty() {
            self.status_msg = Some("Find text is required.".to_string());
            return;
        }
        self.find_term = needle.clone();
        let start_row = self.cursor_row;
        for offset in 0..=self.lines.len() {
            let row = (start_row + offset) % self.lines.len();
            let start_col = if offset == 0 { self.next_column() } else { 0 };
            let end_col = if offset == self.lines.len() {
                self.next_column()
            } else {
                self.lines[row].len()
            };
            if let Some(col) = self.lines[row]
                .get(start_col..end_col)
                .and_then(|line| line.find(&needle))
                .map(|col| col + start_col)
            {
                self.cursor_row = row;
                self.cursor_col = col;
                self.status_msg = Some(format!("Found at line {} column {}.", row + 1, col + 1));
                return;
            }
        }
        self.status_msg = Some(format!("'{needle}' not found."));
    }

    fn go_to_line(&mut self) {
        match self.prompt_buffer.trim().parse::<usize>() {
            Ok(line) if line > 0 && line <= self.lines.len() => {
                self.cursor_row = line - 1;
                self.cursor_col = 0;
                self.status_msg = Some(format!("Line {line}."));
            }
            _ => {
                self.status_msg = Some("Line number out of range.".to_string());
            }
        }
    }

    fn go_to_column(&mut self) {
        if !self.fixed_columns_available() {
            return;
        }
        let value = self.prompt_buffer.trim();
        let column = value
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| value.parse::<usize>().ok())
            .flatten()
            .filter(|c| *c > 0 && *c <= 65537 && *c <= self.lines[self.cursor_row].len() + 1);
        match column {
            Some(column) => {
                self.cursor_col = column - 1;
                self.status_msg = Some(format!("Column {column}."));
            }
            None => {
                self.status_msg = Some(
                    "CPF0006 Column must be within the existing line or its end (1..65537).".into(),
                )
            }
        }
    }

    fn ensure_cursor_in_bounds(&mut self) {
        self.cursor_row = self.cursor_row.min(self.lines.len().saturating_sub(1));
        let line_len = self
            .lines
            .get(self.cursor_row)
            .map(|line| line.len())
            .unwrap_or_default();
        self.cursor_col = self.cursor_col.min(line_len);
        while !self.lines[self.cursor_row].is_char_boundary(self.cursor_col) {
            self.cursor_col -= 1;
        }
    }

    fn adjust_scroll(&mut self, visible_rows: usize) {
        if visible_rows == 0 {
            return;
        }

        if self.cursor_row < self.scroll_offset {
            self.scroll_offset = self.cursor_row;
        } else if self.cursor_row >= self.scroll_offset + visible_rows {
            self.scroll_offset = self.cursor_row.saturating_sub(visible_rows - 1);
        }
    }
}

fn diagnostic_column(line: &str, column: Option<usize>) -> usize {
    // Backend column units differ for tabs/Unicode; never guess a byte boundary.
    if !line.is_ascii() || line.contains('\t') {
        return 0;
    }
    column
        .and_then(|c| c.checked_sub(1))
        .filter(|c| *c <= line.len())
        .unwrap_or(0)
}

fn source_load_error(error: &impl std::fmt::Display) -> String {
    format!("CPF0006 Source not loaded: {error}. F5=Reload F12=Return; saving is disabled.")
}

fn ascii_columns(line: &str) -> bool {
    line.is_ascii() && !line.chars().any(char::is_control)
}

impl Default for StrSeu {
    fn default() -> Self {
        Self::from_member_spec(
            "QSYS",
            "QCLSRC",
            "NEWMBR.CLP",
            ScreenId::WrkMbrPdm,
            Some("QSYS/QCLSRC".to_string()),
        )
    }
}

impl Screen for StrSeu {
    fn displayed_status(&self) -> Option<&str> {
        self.status_msg.as_deref().or(self.load_error.as_deref())
    }

    fn take_local_debug_request(&mut self) -> Option<l400_source_tools::debugger::dialog::Request> {
        self.local_debug_request.take()
    }
    fn finish_local_debug(
        &mut self,
        result: Result<l400_source_tools::debugger::dialog::Outcome, String>,
    ) {
        self.status_msg = Some(match result {
            Ok(outcome) => outcome.message(),
            Err(error) => error,
        });
    }
    fn contextual_help(&self) -> Vec<String> {
        if self.step.is_some() {
            return [
                "F22 steps through local CL, C and free COBOL scalar statements.",
                "Up/Down selects a line. F9 toggles a breakpoint before it executes.",
                "F5 runs to a breakpoint or the end. F6 executes one statement.",
                "Tab shows current variables. Use Page Up/Down to see more values.",
                "Output is a local preview. There is no compiler, job or external I/O.",
                "F12 returns without changing the source. Use F14 to compile separately.",
            ]
            .into_iter()
            .map(String::from)
            .collect();
        }
        if self.sql.is_some() || self.member_type() == "SQL" && !self.read_only {
            return sql::help();
        }
        if let Some(view) = &self.symbols {
            return view.help();
        }
        if let Some(view) = &self.records {
            return view.help();
        }
        if let Some(view) = &self.references {
            return view.help();
        }
        if let Some(prompt) = &self.compile_prompt {
            return prompt.help();
        }
        if let Some(error) = &self.load_error {
            return vec![
                "STRSEU - Source unavailable".into(),
                error.clone(),
                "F5 retries loading; F3/F12 return. Existing buffer and undo data are preserved on a failed reload.".into(),
                "Editing, saving and compilation stay disabled until a successful load.".into(),
            ];
        }
        let mut help = vec![
            format!(
                "STRSEU - {}",
                if self.read_only {
                    "Display source (read only)"
                } else {
                    "Edit source"
                }
            ),
            "Arrows move the cursor; Page Up/Down scrolls the source.".into(),
            "F13 goes to a line; F16 finds text and wraps to the beginning.".into(),
            "F19 positions within an ASCII line (including its end); it never pads source.".into(),
            "F7 shows direct recorded program references to the saved source member.".into(),
            "F21 (Shift+F9) browses local RPGLE symbols in the current buffer; no save or execution. Select free/column format explicitly.".into(),
            "F22 (Shift+F10) opens local debugging for RPG, CL, C and COBOL. F5 runs, F9 sets a breakpoint. No external effects.".into(),
            "F20 displays UTC record dates and ordinal sequences for the saved source revision."
                .into(),
        ];
        if !self.read_only {
            help.extend(
                [
                    "Enter splits a line; Backspace/Delete joins or removes text.",
                    "F3 saves and returns. A failed save keeps the editor open.",
                    "F14 saves and compiles; Ctrl+Z restores the edit snapshot.",
                    "F4 opens compiler options; Enter saves/compiles once. F12 returns without saving.",
                    "Insert toggles INS/OVR. OVR replaces or blanks ASCII cells without shifting the suffix.",
                    "OVR rejects Unicode/tabs/controls; Enter still splits a line. INS preserves normal text editing.",
                    "F8 selects COBOL *FREE/*FIXED for F14; Ctrl+F4 explicitly builds a free COBSQL2 module with a borrowed ABI1 context.",
                    "F6: I[n] insert blanks; D[n] delete rows; R[n] repeat current row.",
                    "C[n]/M[n] Aline/Bline: copy/move n rows after/before that row.",
                    "n=1..999; destinations use current buffer rows. F12 cancels entry.",
                    "F5 reloads; F12 returns without saving, after confirming changes.",
                    "On the discard prompt, Enter confirms and F12 keeps editing.",
                ]
                .into_iter()
                .map(str::to_string),
            );
        } else {
            help.push("F3 or F12 returns; source changes and compilation are disabled.".into());
        }
        help
    }

    fn render(&mut self, frame: &mut Frame) {
        if let Some(view) = &mut self.step {
            view.render(frame, &self.lines);
            return;
        }
        if let Some(sql::MemberSql::Results(view)) = &mut self.sql {
            view.render(frame);
            return;
        }
        if let Some(view) = &mut self.symbols {
            let area = crate::screens::screen_area(frame);
            frame.render_widget(view, area);
            return;
        }
        if let Some(view) = &mut self.records {
            view.render(frame);
            return;
        }
        if let Some(view) = &mut self.references {
            view.render(frame);
            return;
        }
        if let Some(prompt) = &mut self.compile_prompt {
            prompt.render(frame);
            return;
        }
        let area = crate::screens::screen_area(frame);
        classic::title(
            frame,
            area,
            "STRSEU",
            if self.load_error.is_some() {
                "Source unavailable"
            } else if self.read_only {
                "Display Source"
            } else {
                "Edit Source"
            },
        );
        classic::line(frame, area, 2, 2, &self.title, STYLE_NORMAL);
        classic::line(
            frame,
            area,
            3,
            2,
            format!(
                "Line {:04}.00   Column {:03}   {}{}   {}",
                self.cursor_row + 1,
                self.lines[self.cursor_row][..self.cursor_col].width() + 1,
                if self.overwrite { "OVR" } else { "INS" },
                if self.is_cobol() {
                    format!(" {}", self.cobol_format())
                } else {
                    String::new()
                },
                if self.modified { "Modified" } else { "" }
            ),
            STYLE_NORMAL,
        );
        if self.prompt_active() {
            let mut visible = String::new();
            let mut width = 0;
            let limit = usize::from(area.width.saturating_sub(16));
            for character in self.prompt_buffer.chars().rev() {
                let character_width = character.width().unwrap_or(0);
                if width + character_width > limit {
                    break;
                }
                visible.insert(0, character);
                width += character_width;
            }
            let label = if self.find_mode {
                "Find"
            } else if self.goto_mode {
                "Go to line"
            } else if self.column_mode {
                "Column"
            } else {
                "Line cmd"
            };
            classic::line(
                frame,
                area,
                4,
                2,
                format!("{label}> {visible}"),
                STYLE_INPUT_ACTIVE,
            );
            frame.set_cursor_position((
                area.x + 2 + label.len() as u16 + 2 + width as u16,
                area.y + 4,
            ));
        }
        let editor = Rect::new(
            area.x + 1,
            area.y + 6,
            area.width.saturating_sub(2),
            area.height.saturating_sub(11),
        );
        self.visible_rows = usize::from(editor.height).max(1);
        self.adjust_scroll(self.visible_rows);
        let width = usize::from(editor.width.saturating_sub(8)).max(1);
        let column = self.lines[self.cursor_row][..self.cursor_col].width();
        if column < self.horizontal_scroll {
            self.horizontal_scroll = column;
        } else if column >= self.horizontal_scroll + width {
            self.horizontal_scroll = column + 1 - width;
        }
        let ruler: String = (self.horizontal_scroll..self.horizontal_scroll + width)
            .map(|column| char::from(b'0' + ((column + 1) % 10) as u8))
            .collect();
        classic::line(frame, area, 5, 9, ruler, STYLE_NORMAL);
        self.render_editor(frame, editor);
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
        if let Some(view) = &mut self.step {
            if view.key(key, self.lines.len()) {
                self.step = None;
                self.status_msg = Some("Local debugger closed. Source unchanged.".into());
            }
            return ScreenResult::none();
        }
        if self.sql.is_some() {
            self.sql_key(key);
            return ScreenResult::none();
        }
        if self.local_debug_request.is_some() {
            return ScreenResult::none();
        }
        if let Some(view) = &mut self.symbols {
            match view.handle(key, &self.lines) {
                l400_source_tools::Action::Continue => {}
                l400_source_tools::Action::Cancel => self.symbols = None,
                l400_source_tools::Action::Locate { row, column } => {
                    self.symbols = None;
                    self.cursor_row = row;
                    self.cursor_col = column;
                    self.adjust_scroll(self.visible_rows);
                    self.status_msg = Some("Located RPG source position in current buffer.".into());
                }
            }
            return ScreenResult::none();
        }
        if let Some(view) = &mut self.records {
            match view.handle(key) {
                record_view::RecordAction::Continue => {}
                record_view::RecordAction::Cancel => {
                    self.records = None;
                }
                record_view::RecordAction::Locate(row) => {
                    self.records = None;
                    self.cursor_row = row;
                    self.cursor_col = 0;
                    self.adjust_scroll(self.visible_rows);
                    self.status_msg = Some("Located observed source record.".into());
                }
            }
            return ScreenResult::none();
        }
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
        if let Some(action) = self.pending_discard {
            match key.code {
                KeyCode::Enter => {
                    self.pending_discard = None;
                    match action {
                        DiscardAction::Reload => self.reload(),
                        DiscardAction::Exit => return self.back_result(),
                    }
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.pending_discard = None;
                    self.status_msg = Some("Continue editing.".into());
                }
                _ => {}
            }
            return ScreenResult::none();
        }
        self.status_msg = None;

        if self.load_error.is_some()
            && !matches!(
                key.code,
                KeyCode::F(3)
                    | KeyCode::F(5)
                    | KeyCode::F(12)
                    | KeyCode::Esc
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::PageUp
                    | KeyCode::PageDown
                    | KeyCode::Home
                    | KeyCode::End
            )
        {
            self.refuse_failed_load();
            return ScreenResult::none();
        }

        if self.prompt_active() {
            return match key.code {
                KeyCode::Enter => {
                    if self.find_mode {
                        self.find_next();
                    } else if self.goto_mode {
                        self.go_to_line();
                    } else if self.column_mode {
                        self.go_to_column();
                    } else {
                        self.apply_line_command();
                    }
                    self.find_mode = false;
                    self.goto_mode = false;
                    self.column_mode = false;
                    self.line_command_mode = false;
                    self.prompt_buffer.clear();
                    ScreenResult::none()
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.find_mode = false;
                    self.goto_mode = false;
                    self.column_mode = false;
                    self.line_command_mode = false;
                    self.prompt_buffer.clear();
                    ScreenResult::none()
                }
                KeyCode::Backspace => {
                    self.prompt_buffer.pop();
                    ScreenResult::none()
                }
                KeyCode::Char(c)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && self.prompt_buffer.len() < 512 =>
                {
                    self.prompt_buffer.push(c);
                    ScreenResult::none()
                }
                _ => ScreenResult::none(),
            };
        }

        if self.read_only
            && matches!(
                key.code,
                KeyCode::Enter
                    | KeyCode::Backspace
                    | KeyCode::Delete
                    | KeyCode::Insert
                    | KeyCode::Char(_)
                    | KeyCode::F(8)
                    | KeyCode::F(6)
                    | KeyCode::F(4)
                    | KeyCode::F(14)
                    | KeyCode::F(17)
            )
        {
            self.status_msg = Some("Source is read only.".into());
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::F(3) => {
                if self.modified && !self.save() {
                    return ScreenResult::none();
                }
                self.back_result()
            }
            KeyCode::F(5) => {
                if self.modified {
                    self.pending_discard = Some(DiscardAction::Reload);
                    self.status_msg =
                        Some("Discard changes and reload? Enter=Confirm F12=Keep editing".into());
                } else {
                    self.reload();
                }
                ScreenResult::none()
            }
            KeyCode::F(14) if self.member_type() == "SQL" => {
                self.confirm_sql();
                ScreenResult::none()
            }
            KeyCode::F(14) => {
                if let Some(command) = self.compile_command() {
                    self.run_toolchain_command(command);
                } else {
                    self.status_msg = Some("Cannot derive member spec for compile.".to_string());
                }
                ScreenResult::none()
            }
            KeyCode::F(4) => {
                let prompt = self
                    .runtime
                    .clone()
                    .ok_or("Compiler options require an authenticated runtime".to_string())
                    .and_then(|session| {
                        let command = if super::source_compile::sql_module_key(key) {
                            let (l, f, m) =
                                self.member_parts().ok_or("No catalog source member")?;
                            super::source_compile::sql_module_command(l, f, m, &self.member_type())
                        } else {
                            self.compile_command()
                        }
                        .ok_or("No supported compiler for this member")?;
                        let revision = self
                            .revision
                            .clone()
                            .ok_or("Reload the source before compiling")?;
                        super::source_compile::CompilePrompt::new(session, command, revision)
                    });
                match prompt {
                    Ok(prompt) => self.compile_prompt = Some(prompt),
                    Err(error) => self.status_msg = Some(format!("CPF0001 {error}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(20) => {
                let view = if self.modified {
                    Err("Save/reload source before viewing record dates".into())
                } else {
                    self.runtime
                        .clone()
                        .ok_or("Source record dates require authenticated runtime".to_string())
                        .and_then(|session| {
                            let (library, file, member) =
                                self.member_parts().ok_or("Invalid source member")?;
                            record_view::RecordView::new(
                                session,
                                format!("{library}/{file}"),
                                member.into(),
                                self.revision
                                    .clone()
                                    .ok_or("Reload source before viewing record dates")?,
                                self.cursor_row,
                            )
                        })
                };
                match view {
                    Ok(view) => self.records = Some(view),
                    Err(error) => self.status_msg = Some(format!("CPF0006 {error}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(22)
                if key.kind != crossterm::event::KeyEventKind::Release
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if step::Debugger::accepts(&self.member_type()) {
                    match step::Debugger::new(&self.lines, &self.member_type()) {
                        Ok(view) => self.step = Some(view),
                        Err(message) => self.status_msg = Some(format!("CPF0006 {message}")),
                    }
                    return ScreenResult::none();
                }
                match l400_source_tools::debugger::dialog::Request::new(
                    &self.lines,
                    &self.member_type(),
                ) {
                    Ok(request) => {
                        self.local_debug_request = Some(request);
                        self.status_msg =
                            Some("Local RPG debugger requested. Source unchanged.".into());
                    }
                    Err(error) => self.status_msg = Some(format!("CPF0006 {error}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(21) => {
                match l400_source_tools::RpgReferences::new(&self.lines, &self.member_type()) {
                    Ok(view) => self.symbols = Some(view),
                    Err(error) => self.status_msg = Some(format!("CPF0006 {error}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(7) => {
                let view = if self.modified {
                    Err("Save/reload source before viewing build references".into())
                } else {
                    self.runtime
                        .clone()
                        .ok_or("Source references require authenticated runtime".to_string())
                        .and_then(|session| {
                            let (library, file, member) =
                                self.member_parts().ok_or("Invalid source member")?;
                            let revision = self
                                .revision
                                .clone()
                                .ok_or("Reload source before references")?;
                            super::source_references::SourceReferences::new(
                                session,
                                format!("{library}/{file}"),
                                member.into(),
                                revision,
                            )
                        })
                };
                match view {
                    Ok(view) => self.references = Some(view),
                    Err(e) => self.status_msg = Some(format!("CPF0006 {e}")),
                }
                ScreenResult::none()
            }
            KeyCode::F(15) | KeyCode::F(18) => {
                self.navigate_diagnostic(key.code == KeyCode::F(18));
                ScreenResult::none()
            }
            KeyCode::F(17) => {
                if let Some(pgm) = self.program_spec() {
                    self.run_toolchain_command(format!("CRTPGM PGM({pgm})"));
                } else {
                    self.status_msg = Some("Cannot derive program spec for CRTPGM.".to_string());
                }
                ScreenResult::none()
            }
            KeyCode::F(12) | KeyCode::Esc => {
                if self.modified {
                    self.pending_discard = Some(DiscardAction::Exit);
                    self.status_msg =
                        Some("Discard changes and return? Enter=Confirm F12=Keep editing".into());
                    ScreenResult::none()
                } else {
                    self.back_result()
                }
            }
            KeyCode::F(13) => {
                self.goto_mode = true;
                self.prompt_buffer.clear();
                self.status_msg = Some("Go to line:".to_string());
                ScreenResult::none()
            }
            KeyCode::F(6) => {
                self.line_command_mode = true;
                self.prompt_buffer.clear();
                self.status_msg =
                    Some("I[n] D[n] R[n] | C[n]/M[n] Aline/Bline. Enter=Apply F12=Cancel".into());
                ScreenResult::none()
            }
            KeyCode::F(19) => {
                self.column_mode = true;
                self.prompt_buffer.clear();
                self.status_msg = Some("Column:".into());
                ScreenResult::none()
            }
            KeyCode::Insert => {
                self.overwrite = !self.overwrite;
                self.status_msg = Some(
                    if self.overwrite {
                        "OVR: ASCII cells; Delete/Backspace blank without shifting."
                    } else {
                        "INS: typed text inserts and shifts the suffix."
                    }
                    .into(),
                );
                ScreenResult::none()
            }
            KeyCode::F(8) => {
                self.status_msg = Some(if self.is_cobol() {
                    self.cobol_fixed = !self.cobol_fixed;
                    format!(
                        "COBOL source format {}; F14 uses this choice.",
                        self.cobol_format()
                    )
                } else {
                    "Source format selection applies only to COBOL.".into()
                });
                ScreenResult::none()
            }
            KeyCode::F(16) => {
                self.find_mode = true;
                self.prompt_buffer = self.find_term.clone();
                self.status_msg = Some("Find:".to_string());
                ScreenResult::none()
            }
            KeyCode::Up => {
                if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                }
                self.ensure_cursor_in_bounds();
                ScreenResult::none()
            }
            KeyCode::Down => {
                if self.cursor_row + 1 < self.lines.len() {
                    self.cursor_row += 1;
                }
                self.ensure_cursor_in_bounds();
                ScreenResult::none()
            }
            KeyCode::Left => {
                if self.cursor_col > 0 {
                    self.cursor_col = self.previous_column();
                } else if self.cursor_row > 0 {
                    self.cursor_row -= 1;
                    self.cursor_col = self.lines[self.cursor_row].len();
                }
                ScreenResult::none()
            }
            KeyCode::Right => {
                let line_len = self.lines[self.cursor_row].len();
                if self.cursor_col < line_len {
                    self.cursor_col = self.next_column();
                } else if self.cursor_row + 1 < self.lines.len() {
                    self.cursor_row += 1;
                    self.cursor_col = 0;
                }
                ScreenResult::none()
            }
            KeyCode::PageUp | KeyCode::PageDown => {
                self.cursor_row = if key.code == KeyCode::PageUp {
                    self.cursor_row.saturating_sub(self.visible_rows)
                } else {
                    (self.cursor_row + self.visible_rows).min(self.lines.len() - 1)
                };
                self.ensure_cursor_in_bounds();
                ScreenResult::none()
            }
            KeyCode::Home => {
                self.cursor_col = 0;
                ScreenResult::none()
            }
            KeyCode::End => {
                self.cursor_col = self.lines[self.cursor_row].len();
                ScreenResult::none()
            }
            KeyCode::Enter => {
                if !self.admit_growth(1) {
                    return ScreenResult::none();
                }
                self.begin_edit();
                let remainder = self.lines[self.cursor_row].split_off(self.cursor_col);
                self.cursor_row += 1;
                self.cursor_col = 0;
                self.lines.insert(self.cursor_row, remainder);
                ScreenResult::none()
            }
            KeyCode::Backspace => {
                if self.overwrite {
                    if self.fixed_columns_available() && self.cursor_col > 0 {
                        self.begin_edit();
                        self.cursor_col -= 1;
                        self.lines[self.cursor_row]
                            .replace_range(self.cursor_col..self.cursor_col + 1, " ");
                    }
                    return ScreenResult::none();
                }
                self.begin_edit();
                if self.cursor_col > 0 {
                    self.cursor_col = self.previous_column();
                    self.lines[self.cursor_row].remove(self.cursor_col);
                } else if self.cursor_row > 0 {
                    let current = self.lines.remove(self.cursor_row);
                    self.cursor_row -= 1;
                    self.cursor_col = self.lines[self.cursor_row].len();
                    self.lines[self.cursor_row].push_str(&current);
                }
                ScreenResult::none()
            }
            KeyCode::Delete => {
                if self.overwrite {
                    if self.fixed_columns_available()
                        && self.cursor_col < self.lines[self.cursor_row].len()
                    {
                        self.begin_edit();
                        self.lines[self.cursor_row]
                            .replace_range(self.cursor_col..self.cursor_col + 1, " ");
                    }
                    return ScreenResult::none();
                }
                self.begin_edit();
                if self.cursor_col < self.lines[self.cursor_row].len() {
                    self.lines[self.cursor_row].remove(self.cursor_col);
                } else if self.cursor_row + 1 < self.lines.len() {
                    let next = self.lines.remove(self.cursor_row + 1);
                    self.lines[self.cursor_row].push_str(&next);
                }
                ScreenResult::none()
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if c == '\0' {
                    self.status_msg = Some("CPF0006 Source contains NUL; source unchanged.".into());
                    return ScreenResult::none();
                }
                if self.overwrite {
                    if !self.fixed_columns_available() {
                        return ScreenResult::none();
                    }
                    if !c.is_ascii() || c.is_control() {
                        self.status_msg = Some(
                            "CPF0006 Overwrite requires printable ASCII input; use Insert mode."
                                .into(),
                        );
                        return ScreenResult::none();
                    }
                }
                if (!self.overwrite || self.cursor_col == self.lines[self.cursor_row].len())
                    && !self.admit_growth(c.len_utf8())
                {
                    return ScreenResult::none();
                }
                self.begin_edit();
                let ch = if self.member_type() == "CLP" {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                if self.overwrite && self.cursor_col < self.lines[self.cursor_row].len() {
                    self.lines[self.cursor_row]
                        .replace_range(self.cursor_col..self.cursor_col + 1, &ch.to_string());
                } else {
                    self.lines[self.cursor_row].insert(self.cursor_col, ch);
                }
                self.cursor_col += ch.len_utf8();
                ScreenResult::none()
            }
            KeyCode::Char('z') | KeyCode::Char('Z')
                if key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                self.undo();
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl StrSeu {
    fn render_editor(&self, frame: &mut Frame, area: Rect) {
        let lines = self
            .lines
            .iter()
            .enumerate()
            .skip(self.scroll_offset)
            .take(area.height as usize)
            .map(|(row, content)| {
                let mut column = 0;
                let visible = content
                    .chars()
                    .filter(|c| {
                        let start = column;
                        column += c.width().unwrap_or(0);
                        start >= self.horizontal_scroll
                            && column
                                <= self.horizontal_scroll
                                    + usize::from(area.width.saturating_sub(8))
                    })
                    .collect::<String>();
                Line::from(vec![
                    Span::styled(format!("{:04}.00 ", row + 1), STYLE_NORMAL),
                    Span::styled(
                        visible,
                        if self.read_only || self.load_error.is_some() {
                            STYLE_NORMAL
                        } else {
                            STYLE_INPUT_ACTIVE
                        },
                    ),
                ])
            })
            .collect::<Vec<_>>();
        frame.render_widget(Paragraph::new(lines).style(STYLE_NORMAL), area);
        if !self.prompt_active() {
            let cursor_x = area.x
                + 8
                + (self.lines[self.cursor_row][..self.cursor_col]
                    .width()
                    .saturating_sub(self.horizontal_scroll)) as u16;
            let cursor_y = area.y + self.cursor_row.saturating_sub(self.scroll_offset) as u16;
            if cursor_x < area.right() && cursor_y < area.bottom() {
                frame.set_cursor_position((cursor_x, cursor_y));
            }
        }
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let message = self
            .status_msg
            .clone()
            .or_else(|| self.load_error.clone())
            .unwrap_or_default();
        let cpf = CpfMessage::from_status(message);
        cpf.render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if matches!(self.sql, Some(sql::MemberSql::Confirm)) {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("F10", "Save and run SQL"),
                    HelpAction::new("F12", "Keep editing"),
                ])
                .render(frame, area);
            return;
        }
        if self.pending_discard.is_some() {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("Enter", "Discard changes"),
                    HelpAction::new("F12", "Keep editing"),
                ])
                .render(frame, area);
            return;
        }
        if self.prompt_active() {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("Enter", "Confirm"),
                    HelpAction::new("F12", "Cancel"),
                ])
                .render(frame, area);
            return;
        }
        if self.load_error.is_some() {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("F5", "Reload"),
                    HelpAction::new("F3", "Exit"),
                    HelpAction::new("F12", "Return"),
                ])
                .render(frame, area);
            return;
        }
        if self.read_only {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("F3", "Exit"),
                    HelpAction::new("F13", "Line"),
                    HelpAction::new("F19", "Column"),
                    HelpAction::new("F7", "Refs"),
                    HelpAction::new("F21", "Symbols"),
                    HelpAction::new("F22", "Debug"),
                    HelpAction::new("F20", "Dates"),
                    HelpAction::new("F16", "Find"),
                    HelpAction::new("F12", "Cancel"),
                ])
                .render(frame, area);
            return;
        }
        if self.member_type() == "SQL" {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("F3", "Save"),
                    HelpAction::new("F5", "Reload"),
                    HelpAction::new("F6", "Lines"),
                    HelpAction::new("F14", "Run SQL"),
                    HelpAction::new("F12", "Cancel"),
                ])
                .render(frame, area);
            return;
        }
        HelpBar::new()
            .command("STRSEU")
            .actions(vec![
                HelpAction::new("F3", "Save"),
                HelpAction::new("F5", "Reload"),
                HelpAction::new("F6", "Lines"),
                HelpAction::new("F13", "Line"),
                HelpAction::new("F14", "Compile"),
                HelpAction::new("F15/F18", "Errors"),
                HelpAction::new("F20", "Dates"),
                HelpAction::new("F16", "Find"),
                HelpAction::new("F7", "Refs"),
                HelpAction::new("F21", "Symbols"),
                HelpAction::new("F22", "Debug"),
                HelpAction::new("F19", "Col"),
                HelpAction::new("F8", "Fmt"),
                HelpAction::new("F4", "Options"),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(frame, area);
    }
}

#[cfg(test)]
mod tests {
    fn local_debug_editor() -> (tempfile::TempDir, super::StrSeu) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.rpgle");
        std::fs::write(&path, "**free\ndcl-s N int(5) inz(1);\nN += 1;\n").unwrap();
        let mut editor = super::StrSeu::new(
            path,
            "QGPL/QRPGLESRC/DEMO".into(),
            super::ScreenId::MainMenu,
            None,
        );
        editor.source_type = Some("RPGLE".into());
        (dir, editor)
    }

    #[test]
    fn local_debug_allows_read_only_source_and_preserves_editor_state_on_ui_error() {
        use super::*;
        let (_dir, mut editor) = local_debug_editor();
        editor.read_only = true;
        editor.cursor_row = 2;
        editor.cursor_col = 3;
        editor.undo_snapshot = Some(editor.lines.clone());
        let before = editor.lines.clone();
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(editor.take_local_debug_request().is_some());
        editor.finish_local_debug(Err(
            "Local RPG debugger stopped after UI error: input".into()
        ));
        assert_eq!(editor.lines, before);
        assert_eq!(editor.undo_snapshot.as_ref(), Some(&before));
        assert_eq!((editor.cursor_row, editor.cursor_col), (2, 3));
        assert!(!editor.modified);
        assert!(editor.read_only);
        assert!(editor.runtime.is_none());
        assert!(editor.status_msg.as_deref().unwrap().contains("UI error"));
    }

    #[test]
    fn local_debug_rejects_other_types_failed_load_and_invalid_event_without_runtime() {
        use super::*;
        let (_dir, mut editor) = local_debug_editor();
        for kind in ["CLP", "CBL", "SQLRPGLE"] {
            editor.source_type = Some(kind.into());
            editor.handle_key(KeyEvent::from(KeyCode::F(22)));
            assert!(editor.take_local_debug_request().is_none());
        }
        editor.source_type = Some("RPGLE".into());
        editor.load_error = Some("Source unavailable".into());
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(editor.take_local_debug_request().is_none());
        editor.load_error = None;
        let mut release = KeyEvent::from(KeyCode::F(22));
        release.kind = crossterm::event::KeyEventKind::Release;
        for key in [
            release,
            KeyEvent::new(KeyCode::F(22), KeyModifiers::CONTROL),
            KeyEvent::new(KeyCode::F(22), KeyModifiers::ALT),
        ] {
            editor.handle_key(key);
            assert!(editor.take_local_debug_request().is_none());
        }
        editor.lines[1].push('\0');
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(editor.take_local_debug_request().is_none());
        assert!(editor.runtime.is_none());
    }

    #[test]
    fn local_debug_does_not_steal_editor_prompt_or_reference_modal_keys() {
        use super::*;
        let (_dir, mut editor) = local_debug_editor();
        editor.find_mode = true;
        editor.prompt_buffer = "kept".into();
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(editor.take_local_debug_request().is_none());
        assert_eq!(editor.prompt_buffer, "kept");
        editor.find_mode = false;
        editor.handle_key(KeyEvent::from(KeyCode::F(21)));
        assert!(editor.symbols.is_some());
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(editor.take_local_debug_request().is_none());
        assert!(editor.symbols.is_some());
    }

    #[test]
    fn f22_requests_local_debugger_without_saving_the_buffer() {
        use super::*;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.rpgle");
        std::fs::write(&path, "**free\ndcl-s N int(5) inz(1);\nN += 1;\n").unwrap();
        let mut editor = StrSeu::new(
            path.clone(),
            "QGPL/QRPGLESRC/DEMO".into(),
            ScreenId::MainMenu,
            None,
        );
        editor.source_type = Some("RPGLE".into());
        editor.lines[2] = "N += 2;".into();
        editor.modified = true;
        let old = std::fs::read(&path).unwrap();
        editor.handle_key(KeyEvent::from(KeyCode::F(22)));
        assert!(
            editor
                .status_msg
                .as_deref()
                .is_some_and(|m| m.contains("Local RPG debugger"))
        );
        assert_eq!(std::fs::read(path).unwrap(), old);
        assert_eq!(editor.lines[2], "N += 2;");
        assert!(editor.modified);
        let before = editor.lines.clone();
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert_eq!(
            editor.lines, before,
            "queued dialog must capture one stable buffer"
        );
        let request = editor.take_local_debug_request().unwrap();
        assert_eq!(request.lines(), before);
        assert!(editor.take_local_debug_request().is_none());
        editor.finish_local_debug(Ok(l400_source_tools::debugger::dialog::Outcome::Stopped));
        assert!(editor.status_msg.as_deref().unwrap().contains("stopped"));
        assert_eq!(editor.lines, before);
        assert!(editor.modified);
    }

    #[test]
    fn source_byte_limit_rejects_insert_before_changing_buffer_cursor_or_undo() {
        let directory = tempfile::tempdir().unwrap();
        let mut editor = StrSeu::new(
            directory.path().join("NEW.C"),
            "SYNTHETIC".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.source_type = Some("C".into());
        editor.lines = vec!["A".repeat(65536)];
        let before = editor.lines.clone();
        editor.handle_key(KeyEvent::from(KeyCode::Char('z')));
        assert_eq!(
            editor.lines, before,
            "An oversized insertion must leave the source unchanged"
        );
        assert_eq!(editor.cursor_col, 0);
        assert!(!editor.modified);
        assert!(editor.undo_snapshot.is_none());
    }

    #[test]
    fn source_byte_budget_counts_utf8_and_enter_without_partial_changes() {
        let directory = tempfile::tempdir().unwrap();
        let mut editor = StrSeu::new(
            directory.path().join("NEW.C"),
            "SYNTHETIC".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.source_type = Some("C".into());
        editor.lines = vec!["é".repeat(32766), "x".into()];
        let before = editor.lines.clone();
        editor.handle_key(KeyEvent::from(KeyCode::Char('界')));
        assert_eq!(editor.lines, before);
        assert!(!editor.modified);
        assert!(editor.undo_snapshot.is_none());
        editor.handle_key(KeyEvent::from(KeyCode::Char('é')));
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65536));
        let accepted = editor.lines.clone();
        let undo = editor.undo_snapshot.clone();
        let cursor = (editor.cursor_row, editor.cursor_col);
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(editor.lines, accepted);
        assert_eq!(editor.undo_snapshot, undo);
        assert_eq!((editor.cursor_row, editor.cursor_col), cursor);
        editor.handle_key(KeyEvent::from(KeyCode::Backspace));
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65534));
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65536));
        let before = editor.lines.clone();
        editor.handle_key(KeyEvent::from(KeyCode::Char('\0')));
        assert_eq!(editor.lines, before);
        assert!(editor.status_msg.as_deref().unwrap().contains("NUL"));
        editor.undo();
        assert_eq!(editor.lines, vec!["é".repeat(32766), "x".into()]);
    }

    #[test]
    fn overwrite_and_shrinking_remain_usable_at_the_source_byte_limit() {
        let directory = tempfile::tempdir().unwrap();
        let mut editor = StrSeu::new(
            directory.path().join("NEW.C"),
            "SYNTHETIC".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.source_type = Some("C".into());
        editor.lines = vec!["A".repeat(65536)];
        editor.overwrite = true;
        editor.handle_key(KeyEvent::from(KeyCode::Char('Z')));
        assert!(editor.lines[0].starts_with('Z'));
        assert_eq!(editor.lines[0].len(), 65536);
        editor.cursor_col = 65536;
        let before = editor.lines.clone();
        let undo = editor.undo_snapshot.clone();
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert_eq!(editor.lines, before);
        assert_eq!(editor.cursor_col, 65536);
        assert_eq!(editor.undo_snapshot, undo);
        editor.cursor_col = 0;
        editor.handle_key(KeyEvent::from(KeyCode::Delete));
        assert_eq!(editor.lines[0].len(), 65536);
        assert!(editor.lines[0].starts_with(' '));
        editor.handle_key(KeyEvent::from(KeyCode::Insert));
        editor.handle_key(KeyEvent::from(KeyCode::Delete));
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65535));
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65536));
    }

    #[test]
    fn local_load_and_save_reject_oversize_or_nul_source_without_replacing_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        for bytes in [vec![b'x'; 65537], b"a\0b".to_vec()] {
            std::fs::write(&path, &bytes).unwrap();
            let mut editor =
                StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None);
            assert!(editor.load_error.is_some());
            assert!(!editor.save());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        std::fs::write(&path, vec![b'x'; 65536]).unwrap();
        let mut editor = StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None);
        assert!(editor.load_error.is_none());
        assert_eq!(buffer::validate_lines(&editor.lines), Ok(65536));
        let original = std::fs::read(&path).unwrap();
        for invalid in ["x".repeat(65537), "a\0b".into()] {
            editor.lines = vec![invalid];
            editor.modified = true;
            assert!(!editor.save());
            assert!(editor.modified);
            assert!(editor.load_error.is_none());
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
        editor.lines = vec!["fixed".into(), "".into()];
        assert!(editor.save());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "fixed\n");
    }

    #[test]
    fn nul_key_is_rejected_before_first_change_in_insert_and_overwrite_modes() {
        let directory = tempfile::tempdir().unwrap();
        for overwrite in [false, true] {
            let mut editor = StrSeu::new(
                directory.path().join("NEW.C"),
                "SYNTHETIC".into(),
                ScreenId::WrkMbrPdm,
                None,
            );
            editor.lines = vec!["abc".into()];
            editor.cursor_col = 1;
            editor.overwrite = overwrite;
            editor.handle_key(KeyEvent::from(KeyCode::Char('\0')));
            assert_eq!(editor.lines, ["abc"]);
            assert_eq!(editor.cursor_col, 1);
            assert!(!editor.modified);
            assert!(editor.undo_snapshot.is_none());
        }
    }

    #[test]
    fn failed_text_load_does_not_become_an_empty_editable_member() {
        use super::*;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        let original = b"\xfforiginal\n";
        std::fs::write(&path, original).unwrap();
        let mut editor = StrSeu::new(
            path.clone(),
            "QGPL/QSRC/SOURCE.C".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert!(
            !editor.modified,
            "Failed text input must not become editable empty source"
        );
        assert_eq!(std::fs::read(path).unwrap(), original);
        assert!(
            editor
                .status_msg
                .as_deref()
                .is_some_and(|s| s.contains("not loaded"))
        );
    }

    #[test]
    fn failed_load_blocks_all_edit_entries_and_save_without_changing_file_or_role() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        let original = b"\xffsource\n";
        std::fs::write(&path, original).unwrap();
        // No derivable compile target: even a broken guard cannot invoke a tool.
        let mut editor = StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None);
        for code in [
            KeyCode::Char('x'),
            KeyCode::Enter,
            KeyCode::Backspace,
            KeyCode::Delete,
            KeyCode::Insert,
            KeyCode::F(6),
            KeyCode::F(4),
            KeyCode::F(14),
            KeyCode::F(17),
        ] {
            editor.handle_key(KeyEvent::from(code));
            assert!(!editor.modified);
            assert!(editor.load_error.is_some());
            assert!(
                editor
                    .status_msg
                    .as_deref()
                    .is_some_and(|s| s.contains("not loaded"))
            );
        }
        assert!(!editor.read_only);
        assert!(!editor.save());
        assert!(!editor.prompt_active() && editor.compile_prompt.is_none());
        assert!(editor.undo_snapshot.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(
            editor.handle_key(KeyEvent::from(KeyCode::F(3))).next,
            Some(ScreenId::WrkMbrPdm)
        );
        assert_eq!(std::fs::read(path).unwrap(), original);
    }

    #[test]
    fn failed_reload_keeps_working_buffer_and_undo_until_valid_source_is_loaded() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        std::fs::write(&path, "original\n").unwrap();
        let mut editor = StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None);
        editor.source_type = Some("C".into());
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        let before = editor.lines.clone();
        let undo = editor.undo_snapshot.clone();
        let cursor = (editor.cursor_row, editor.cursor_col);
        std::fs::write(&path, b"\xffdifferent").unwrap();
        editor.reload();
        assert_eq!(editor.lines, before);
        assert_eq!(editor.undo_snapshot, undo);
        assert_eq!((editor.cursor_row, editor.cursor_col), cursor);
        assert!(editor.modified);
        assert!(!editor.save());
        assert_eq!(std::fs::read(&path).unwrap(), b"\xffdifferent");
        editor.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(editor.pending_discard.is_some());
        editor.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(editor.pending_discard.is_none());
        assert_eq!(editor.lines, before);
        std::fs::write(&path, "replacement\n").unwrap();
        editor.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(editor.pending_discard.is_some());
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(editor.load_error.is_none());
        assert_eq!(editor.lines, ["replacement", ""]);
        assert!(!editor.modified);
        assert!(editor.undo_snapshot.is_none());
        editor.handle_key(KeyEvent::from(KeyCode::Char('z')));
        assert!(editor.save());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "zreplacement\n");
    }

    #[test]
    fn genuinely_new_source_stays_editable_but_missing_reload_cannot_recreate_it() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("NEW.C");
        let mut editor = StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None);
        editor.source_type = Some("C".into());
        assert!(editor.load_error.is_none());
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert!(editor.save());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "x");
        std::fs::remove_file(&path).unwrap();
        editor.reload();
        assert!(editor.load_error.is_some());
        assert_eq!(editor.lines, ["x"]);
        assert!(!editor.save());
        assert!(!path.exists());
    }

    #[test]
    fn unavailable_source_has_persistent_rendered_error_and_retry_preserves_readonly_mode() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        std::fs::write(&path, b"\xff").unwrap();
        let mut editor = StrSeu::new(path.clone(), "SYNTHETIC".into(), ScreenId::WrkMbrPdm, None)
            .with_read_only(true);
        editor.handle_key(KeyEvent::from(KeyCode::Right));
        assert!(editor.status_msg.is_none());
        assert!(editor.load_error.is_some());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| editor.render(frame)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("Source unavailable"));
        assert!(text.contains("Source not loaded"));
        assert!(
            editor
                .contextual_help()
                .iter()
                .any(|s| s.contains("saving and compilation stay disabled"))
        );
        std::fs::write(&path, "read only\n").unwrap();
        editor.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(editor.load_error.is_none());
        assert!(editor.read_only);
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert_eq!(editor.lines, ["read only", ""]);
        assert!(!editor.modified);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "read only\n");
    }

    #[test]
    fn modal_line_commands_preserve_invalid_cancelled_readonly_state_and_support_undo() {
        use super::*;
        let mut editor =
            StrSeu::from_member_spec("QGPL", "SRC", "M.TXT", ScreenId::WrkMbrPdm, None);
        editor.lines = vec!["A".into(), "B".into(), "C".into()];
        editor.cursor_col = 1;
        editor.handle_key(KeyEvent::from(KeyCode::F(6)));
        for c in "BAD".chars() {
            editor.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!((editor.cursor_row, editor.cursor_col), (0, 1));
        assert!(!editor.modified);
        assert!(editor.undo_snapshot.is_none());
        editor.handle_key(KeyEvent::from(KeyCode::F(6)));
        editor.handle_key(KeyEvent::from(KeyCode::Char('D')));
        editor.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(!editor.modified);
        assert_eq!(editor.lines, ["A", "B", "C"]);
        editor.handle_key(KeyEvent::from(KeyCode::F(6)));
        editor.handle_key(KeyEvent::from(KeyCode::Char('R')));
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(editor.lines, ["A", "A", "B", "C"]);
        assert_eq!((editor.cursor_row, editor.cursor_col), (1, 0));
        assert!(editor.modified);
        editor.handle_key(KeyEvent::from(KeyCode::F(15)));
        assert!(
            editor
                .status_msg
                .as_ref()
                .unwrap()
                .contains("Save and compile")
        );
        editor.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(editor.lines, ["A", "B", "C"]);
        editor.read_only = true;
        editor.handle_key(KeyEvent::from(KeyCode::F(6)));
        assert!(!editor.line_command_mode);
        assert!(editor.status_msg.as_ref().unwrap().contains("read only"));
    }

    #[test]
    fn overwrite_blanks_without_shifting_and_undo_restores_source() {
        use super::*;
        let mut editor =
            StrSeu::from_member_spec("QGPL", "SRC", "M.CBL", ScreenId::WrkMbrPdm, None);
        editor.lines = vec!["123456 ABCD".into(), "NEXT".into()];
        editor.cursor_col = 7;
        for code in [
            KeyCode::Insert,
            KeyCode::Char('Z'),
            KeyCode::Delete,
            KeyCode::Backspace,
        ] {
            editor.handle_key(KeyEvent::from(code));
        }
        assert_eq!(editor.lines, ["123456   CD", "NEXT"]);
        assert_eq!(editor.cursor_col, 7);
        editor.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(editor.lines, ["123456 ABCD", "NEXT"]);
        editor.cursor_row = 1;
        editor.cursor_col = 0;
        editor.handle_key(KeyEvent::from(KeyCode::Backspace));
        assert_eq!(editor.lines, ["123456 ABCD", "NEXT"]);
        editor.cursor_col = 4;
        editor.handle_key(KeyEvent::from(KeyCode::Delete));
        assert_eq!(editor.lines.len(), 2);
    }

    #[test]
    fn ambiguous_columns_and_input_fail_before_edit_but_unicode_insert_still_works() {
        use super::*;
        for source in ["éTAIL", "A\tTAIL", "ABC"] {
            let mut editor =
                StrSeu::from_member_spec("QGPL", "SRC", "M.CBL", ScreenId::WrkMbrPdm, None);
            editor.lines = vec![source.into()];
            editor.handle_key(KeyEvent::from(KeyCode::Insert));
            editor.handle_key(KeyEvent::from(KeyCode::Char('界')));
            assert_eq!(editor.lines[0], source);
            assert!(!editor.modified);
            if source != "ABC" {
                editor.handle_key(KeyEvent::from(KeyCode::Delete));
                assert_eq!(editor.lines[0], source);
                assert!(!editor.modified);
            }
            editor.handle_key(KeyEvent::from(KeyCode::Insert));
            editor.handle_key(KeyEvent::from(KeyCode::Char('界')));
            assert!(editor.lines[0].starts_with('界'));
        }
    }

    #[test]
    fn column_prompt_preserves_source_and_aligns_scrolled_ruler_at80columns() {
        use super::*;
        use ratatui::{
            Terminal,
            backend::{Backend, TestBackend},
        };
        let mut editor =
            StrSeu::from_member_spec("QGPL", "SRC", "M.CBL", ScreenId::WrkMbrPdm, None);
        editor.lines = vec!["X".repeat(150)];
        for input in ["0", "151x", "152", "65538", "999999999999999999999999"] {
            editor.handle_key(KeyEvent::from(KeyCode::F(19)));
            for c in input.chars() {
                editor.handle_key(KeyEvent::from(KeyCode::Char(c)));
            }
            editor.handle_key(KeyEvent::from(KeyCode::Enter));
            assert_eq!(editor.cursor_col, 0);
            assert!(!editor.modified);
        }
        editor.handle_key(KeyEvent::from(KeyCode::F(19)));
        for c in "111".chars() {
            editor.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(editor.cursor_col, 110);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| editor.render(f)).unwrap();
        assert_eq!(terminal.backend().buffer()[(9, 5)].symbol(), "2");
        assert_eq!(terminal.backend_mut().get_cursor_position().unwrap().x, 78);
        assert_eq!(editor.lines[0], "X".repeat(150));
        assert!(!editor.modified);
    }

    #[test]
    fn explicit_cobol_compile_format_is_editor_local_and_other_types_are_unchanged() {
        use super::*;
        let mut editor =
            StrSeu::from_member_spec("QGPL", "SRC", "M.CBL", ScreenId::WrkMbrPdm, None);
        assert!(editor.compile_command().unwrap().ends_with("SRCFMT(*FREE)"));
        editor.handle_key(KeyEvent::from(KeyCode::F(8)));
        assert!(
            editor
                .compile_command()
                .unwrap()
                .ends_with("SRCFMT(*FIXED)")
        );
        assert!(!editor.modified);
        editor.source_type = Some("C".into());
        editor.handle_key(KeyEvent::from(KeyCode::F(8)));
        assert!(!editor.compile_command().unwrap().contains("SRCFMT"));
        editor.read_only = true;
        for code in [
            KeyCode::Insert,
            KeyCode::F(8),
            KeyCode::F(14),
            KeyCode::Char('X'),
        ] {
            editor.handle_key(KeyEvent::from(code));
        }
        assert!(!editor.overwrite);
        assert!(!editor.modified);
    }

    #[test]
    fn diagnostic_columns_do_not_guess_unicode_tabs_or_invalid_byte_offsets() {
        assert_eq!(super::diagnostic_column(" return bad;", Some(9)), 8);
        for (line, column) in [
            ("ñabc", Some(2)),
            ("\tbad", Some(9)),
            ("abc", Some(99)),
            ("abc", Some(0)),
            ("abc", None),
        ] {
            assert_eq!(super::diagnostic_column(line, column), 0);
        }
    }
    use super::*;

    #[test]
    fn goto_find_and_undo_are_local_editor_actions() {
        let mut seu = StrSeu::from_member_spec(
            "QGPL",
            "QCLSRC",
            "HELLO.CLP",
            ScreenId::WrkMbrPdm,
            Some("QGPL/QCLSRC".to_string()),
        );
        seu.lines = vec![
            "PGM".to_string(),
            "SNDPGMMSG".to_string(),
            "ENDPGM".to_string(),
        ];

        seu.goto_mode = true;
        seu.prompt_buffer = "3".to_string();
        assert_eq!(seu.handle_key(KeyEvent::from(KeyCode::Enter)).next, None);
        assert_eq!(seu.cursor_row, 2);

        seu.find_mode = true;
        seu.prompt_buffer = "SNDPGMMSG".to_string();
        assert_eq!(seu.handle_key(KeyEvent::from(KeyCode::Enter)).next, None);
        assert_eq!(seu.cursor_row, 1);

        assert_eq!(
            seu.handle_key(KeyEvent::from(KeyCode::Char('X'))).next,
            None
        );
        assert!(seu.lines[1].contains('X'));
        assert_eq!(
            seu.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL))
                .next,
            None
        );
        assert_eq!(seu.lines[1], "SNDPGMMSG");
    }

    #[test]
    fn compile_command_uses_member_type() {
        let seu = StrSeu::from_member_spec(
            "QGPL",
            "QCSRC",
            "HELLO.C",
            ScreenId::WrkMbrPdm,
            Some("QGPL/QCSRC".to_string()),
        );
        assert!(
            seu.compile_command()
                .expect("compile command")
                .starts_with("CRTPGM")
        );
    }

    #[test]
    fn cl_content_auto_uppercases() {
        let mut seu = StrSeu::from_member_spec(
            "QGPL",
            "QCLSRC",
            "TEST.CLP",
            ScreenId::WrkMbrPdm,
            Some("QGPL/QCLSRC".to_string()),
        );
        seu.lines = vec!["".to_string()];
        seu.cursor_row = 0;
        seu.cursor_col = 0;

        // Simulate typing lowercase in CL program
        seu.handle_key(KeyEvent::from(KeyCode::Char('p')));
        seu.handle_key(KeyEvent::from(KeyCode::Char('g')));
        seu.handle_key(KeyEvent::from(KeyCode::Char('m')));

        assert_eq!(seu.lines[0], "PGM");
    }

    #[test]
    fn c_content_does_not_auto_uppercase() {
        let mut seu = StrSeu::from_member_spec(
            "QGPL",
            "QCSRC",
            "TEST.C",
            ScreenId::WrkMbrPdm,
            Some("QGPL/QCSRC".to_string()),
        );
        seu.lines = vec!["".to_string()];
        seu.cursor_row = 0;
        seu.cursor_col = 0;

        // Simulate typing in C source - should remain lowercase
        seu.handle_key(KeyEvent::from(KeyCode::Char('i')));
        seu.handle_key(KeyEvent::from(KeyCode::Char('n')));
        seu.handle_key(KeyEvent::from(KeyCode::Char('t')));

        assert_eq!(seu.lines[0], "int");
    }
    #[test]
    fn unicode_cursor_edit_and_vertical_movement_keep_utf8_boundaries() {
        let mut seu =
            StrSeu::from_member_spec("QGPL", "QSRC", "TEST.TXT", ScreenId::WrkMbrPdm, None);
        for c in "ñ界x".chars() {
            seu.handle_key(KeyEvent::from(KeyCode::Char(c)));
        }
        assert_eq!(seu.cursor_col, "ñ界x".len());
        seu.handle_key(KeyEvent::from(KeyCode::Left));
        seu.handle_key(KeyEvent::from(KeyCode::Backspace));
        assert_eq!(seu.lines[0], "ñx");
        seu.handle_key(KeyEvent::from(KeyCode::Home));
        seu.handle_key(KeyEvent::from(KeyCode::Delete));
        assert_eq!(seu.lines[0], "x");
        seu.lines = vec!["xx".into(), "界".into()];
        seu.cursor_col = 2;
        seu.handle_key(KeyEvent::from(KeyCode::Down));
        assert_eq!(seu.cursor_col, 0);
        seu.handle_key(KeyEvent::from(KeyCode::Right));
        assert_eq!(seu.cursor_col, 3);
        seu.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(seu.lines, vec!["xx", "界", ""]);
    }

    #[test]
    fn find_wraps_to_prefix_on_the_current_line() {
        let mut seu = StrSeu {
            lines: vec!["PGM END".into()],
            cursor_col: 4,
            prompt_buffer: "PGM".into(),
            ..StrSeu::default()
        };
        seu.find_next();
        assert_eq!(seu.cursor_col, 0);
    }

    #[test]
    fn display_mode_blocks_editing_and_compiling() {
        let mut seu = StrSeu::default().with_read_only(true);
        let before = seu.lines.clone();
        for code in [
            KeyCode::Char('x'),
            KeyCode::Enter,
            KeyCode::Delete,
            KeyCode::Backspace,
            KeyCode::F(14),
            KeyCode::F(17),
        ] {
            seu.handle_key(KeyEvent::from(code));
        }
        assert_eq!(seu.lines, before);
        assert!(!seu.modified);
        assert!(seu.status_msg.as_deref().unwrap().contains("read only"));
    }

    #[test]
    fn paging_and_horizontal_scroll_keep_the_cursor_visible() {
        let mut seu = StrSeu {
            lines: vec!["x".repeat(150); 40],
            ..StrSeu::default()
        };
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| seu.render(frame)).unwrap();
        seu.handle_key(KeyEvent::from(KeyCode::PageDown));
        assert_eq!(seu.cursor_row, seu.visible_rows);
        seu.handle_key(KeyEvent::from(KeyCode::End));
        terminal.draw(|frame| seu.render(frame)).unwrap();
        let ratatui::layout::Position { x, y } =
            ratatui::backend::Backend::get_cursor_position(terminal.backend_mut()).unwrap();
        assert!(x < 80 && y < 20);
        assert!(seu.horizontal_scroll > 0);
        assert_eq!(terminal.backend().buffer()[(1, 6)].symbol(), "0");
    }

    #[test]
    fn reload_and_exit_require_confirmation_and_cancel_preserves_edits() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        std::fs::write(&path, "original\n").unwrap();
        let mut editor = StrSeu::new(
            path.clone(),
            "QGPL/QSRC/SOURCE.C".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        editor.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert_eq!(editor.lines[0], "xoriginal");
        assert!(editor.pending_discard.is_some());
        editor.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(editor.modified);
        assert!(editor.pending_discard.is_none());
        editor.handle_key(KeyEvent::from(KeyCode::F(5)));
        editor.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(editor.lines, vec!["original", ""]);
        assert!(!editor.modified);
        editor.handle_key(KeyEvent::from(KeyCode::Char('y')));
        assert_eq!(editor.handle_key(KeyEvent::from(KeyCode::F(12))).next, None);
        editor.handle_key(KeyEvent::from(KeyCode::Esc));
        assert_eq!(editor.lines[0], "yoriginal");
        assert_eq!(editor.handle_key(KeyEvent::from(KeyCode::F(12))).next, None);
        assert_eq!(
            editor.handle_key(KeyEvent::from(KeyCode::Enter)).next,
            Some(ScreenId::WrkMbrPdm)
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "original\n");
    }

    #[test]
    fn saving_and_reloading_reset_undo_and_preserve_final_newline() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("SOURCE.C");
        std::fs::write(&path, "original\n").unwrap();
        let mut editor = StrSeu::new(
            path.clone(),
            "QGPL/QSRC/SOURCE.C".into(),
            ScreenId::WrkMbrPdm,
            None,
        );
        editor.handle_key(KeyEvent::from(KeyCode::Char('x')));
        assert!(editor.save());
        editor.undo();
        assert_eq!(editor.lines, vec!["xoriginal", ""]);
        assert!(!editor.modified);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xoriginal\n");
        editor.handle_key(KeyEvent::from(KeyCode::Char('y')));
        editor.reload();
        editor.undo();
        assert_eq!(editor.lines, vec!["xoriginal", ""]);
        assert!(!editor.modified);
    }
}
