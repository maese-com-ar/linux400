//! Direct captured PGM inputs, observed through existing authorized read commands.
use super::classic;
use crate::{
    session::SessionContext,
    style::*,
    widgets::{
        help_bar::{CpfMessage, HelpAction, HelpBar},
        sanitize_runtime_message,
        subfile_table::SubfileTable,
    },
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::service::{Response, ResultTable};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Wrap},
};
use std::collections::BTreeMap;
const MAX_PROGRAMS: usize = 32;
const MAX_OBSERVED_BYTES: u64 = 128 * 1024 * 1024;
#[derive(Debug, PartialEq)]
struct Reference {
    program: String,
    index: String,
    state: &'static str,
    captured_id: String,
    captured_sha: String,
    program_id: String,
    program_sha: String,
    toolchain: String,
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn pattern(s: &str) -> Result<String, String> {
    let s = s.trim().to_ascii_uppercase();
    let (lib, name) = s
        .split_once('/')
        .ok_or("Use explicit LIB/PGM or LIB/PREFIX*")?;
    l400::object::validate_object_name(lib).map_err(|e| e.to_string())?;
    if name != "*" {
        l400::object::validate_object_name(name.strip_suffix('*').unwrap_or(name))
            .map_err(|e| e.to_string())?;
    }
    Ok(s)
}
fn maps(table: &ResultTable) -> Result<Vec<BTreeMap<String, String>>, String> {
    table
        .rows
        .iter()
        .map(|row| {
            if row.len() != table.columns.len() || row.iter().any(Option::is_none) {
                return Err("Incomplete build reference result".into());
            }
            Ok(table
                .columns
                .iter()
                .cloned()
                .zip(row.iter().map(|v| v.clone().unwrap()))
                .collect())
        })
        .collect()
}
fn interpret(
    response: &Response,
    program: &str,
    id: &str,
    size: u64,
    source: &str,
    file_id: &str,
    current_sha: &str,
) -> Result<(Vec<Reference>, bool), String> {
    let header = maps(response.tables.first().ok_or("Program header omitted")?)?;
    if header.len() != 1 {
        return Err("Ambiguous program header".into());
    }
    let h = &header[0];
    let get = |name: &str| {
        h.get(name)
            .map(String::as_str)
            .ok_or("Program field omitted")
    };
    if format!("{}/{}", get("LIBRARY")?, get("PROGRAM")?) != program
        || get("OBJECT_ID")? != id
        || get("BYTES")?.parse::<u64>().ok() != Some(size)
        || get("RECORD_SCOPE")? != "STATIC_CAPTURED_NOT_RESOLVED"
        || !digest(get("CURRENT_SHA256")?)
    {
        return Err("Program changed or build schema differs".into());
    }
    let inputs = response.tables.get(1).ok_or("Captured inputs omitted")?;
    if inputs.columns != ["INDEX", "SOURCE", "FILE_ID", "SOURCE_SHA256"]
        || inputs.rows.len() > 9
        || get("INPUT_COUNT")?.parse::<usize>().ok() != Some(inputs.rows.len())
    {
        return Err("Unsupported captured input schema".into());
    }
    let mut result = Vec::new();
    for (i, row) in maps(inputs)?.iter().enumerate() {
        let get = |key: &str| {
            row.get(key)
                .map(String::as_str)
                .ok_or("Input field omitted")
        };
        if get("INDEX")?.parse::<usize>().ok() != Some(i)
            || !digest(get("SOURCE_SHA256")?)
            || get("FILE_ID")?.is_empty()
        {
            return Err("Malformed input snapshot".into());
        }
        if get("SOURCE")?.to_ascii_uppercase() == source {
            let captured = get("FILE_ID")?;
            let sha = get("SOURCE_SHA256")?;
            result.push(Reference {
                program: program.into(),
                index: i.to_string(),
                state: if captured != file_id {
                    "PRIOR_FILE"
                } else if sha != current_sha {
                    "CHANGED"
                } else {
                    "MATCH"
                },
                captured_id: captured.into(),
                captured_sha: sha.into(),
                program_id: id.into(),
                program_sha: h["CURRENT_SHA256"].clone(),
                toolchain: format!(
                    "{} {}",
                    h.get("TOOLCHAIN").ok_or("Toolchain omitted")?,
                    h.get("TOOLCHAIN_VERSION").ok_or("Version omitted")?
                ),
            });
        }
    }
    Ok((result, inputs.rows.is_empty()))
}
pub(super) struct SourceReferences {
    session: SessionContext,
    file: String,
    member: String,
    revision: String,
    source: String,
    pattern: String,
    rows: Vec<Reference>,
    table: SubfileTable,
    status: String,
    sha: String,
    filter: Option<String>,
    details: bool,
}
impl SourceReferences {
    pub(super) fn new(
        session: SessionContext,
        file: String,
        member: String,
        revision: String,
    ) -> Result<Self, String> {
        if !session.uses_runtime() {
            return Err("Source references require an authenticated runtime".into());
        }
        let (lib, name) = file
            .split_once('/')
            .ok_or("Explicit source LIB/FILE required")?;
        for value in [lib, name, member.as_str()] {
            l400::object::validate_object_name(value).map_err(|e| e.to_string())?;
        }
        let default = format!("{lib}/*");
        let source = format!("{file}({member})").to_ascii_uppercase();
        let mut s = Self {
            session,
            file,
            member,
            revision,
            source,
            pattern: default,
            rows: vec![],
            table: SubfileTable::new(vec!["Program", "Input", "Source state"], vec![30, 7, 20]),
            status: String::new(),
            sha: String::new(),
            filter: None,
            details: false,
        };
        s.refresh();
        Ok(s)
    }
    fn identity(&self) -> Result<(String, String), String> {
        let document = self
            .session
            .source_document(&self.file, &self.member, None)?;
        if document.revision != self.revision {
            return Err("Source changed; close, reload/refresh and open references again".into());
        }
        let rows = self.session.catalog_objects(
            "DSPOBJD",
            &[format!("OBJ({})", l400::cl::quote_value(&self.file))],
        )?;
        if rows.len() != 1
            || rows[0].get("TYPE").map(String::as_str) != Some("*FILE")
            || rows[0].get("ATTRIBUTE").map(String::as_str) != Some("SRC")
        {
            return Err("Source file unavailable".into());
        }
        let id = rows[0]
            .get("ID")
            .filter(|v| !v.is_empty())
            .ok_or("Source identity omitted")?
            .clone();
        let fresh = self
            .session
            .source_document(&self.file, &self.member, None)?;
        if fresh.revision != self.revision {
            return Err("Source changed during reference query".into());
        }
        Ok((id, l400::spool::digest(document.content.as_bytes())))
    }
    fn query(&self) -> Result<(Vec<Reference>, String, String), String> {
        self.session
            .execute_runtime("DSPCMD", &["CMD(DSPPGM)".into()])?;
        let (id, sha) = self.identity()?;
        let programs = self.session.catalog_objects(
            "WRKOBJ",
            &[
                format!("OBJ({})", l400::cl::quote_value(&self.pattern)),
                "OBJTYPE(*PGM)".into(),
            ],
        )?;
        if programs.len() > MAX_PROGRAMS {
            return Err("More than 32 visible programs; F8 narrows the program pattern".into());
        }
        let mut total = 0u64;
        let mut admitted = Vec::new();
        for p in &programs {
            let size = p
                .get("SIZE")
                .and_then(|v| v.parse::<u64>().ok())
                .ok_or("Program size unavailable")?;
            total = total.checked_add(size).ok_or("Size budget overflow")?;
            if total > MAX_OBSERVED_BYTES {
                return Err("Observed program bytes exceed 128 MiB; F8 narrows the pattern".into());
            }
            admitted.push(size);
        }
        let mut rows = Vec::new();
        let (mut unavailable, mut no_inputs) = (0, 0);
        for (p, size) in programs.iter().zip(admitted) {
            let program = format!(
                "{}/{}",
                p.get("LIBRARY").ok_or("Program library omitted")?,
                p.get("NAME").ok_or("Program name omitted")?
            );
            let pgmid = p.get("ID").ok_or("Program identity omitted")?;
            let result = self
                .session
                .execute_runtime(
                    "DSPPGM",
                    &[format!("PGM({})", l400::cl::quote_value(&program))],
                )
                .and_then(|response| {
                    interpret(&response, &program, pgmid, size, &self.source, &id, &sha)
                });
            match result {
                Ok((mut found, empty)) => {
                    rows.append(&mut found);
                    no_inputs += usize::from(empty);
                }
                Err(_) => unavailable += 1,
            }
        }
        self.session
            .execute_runtime("DSPCMD", &["CMD(DSPPGM)".into()])?;
        if self.identity()? != (id, sha.clone()) {
            return Err("Source changed during reference query".into());
        }
        rows.sort_by(|a, b| (&a.program, &a.index).cmp(&(&b.program, &b.index)));
        let status = format!(
            "{} direct refs; {} visible PGM; {} unavailable; {} without snapshots. {}",
            rows.len(),
            programs.len(),
            unavailable,
            no_inputs,
            if unavailable + no_inputs > 0 {
                "PARTIAL"
            } else {
                "Visible recorded scope"
            }
        );
        Ok((rows, status, sha))
    }
    fn refresh(&mut self) {
        self.rows.clear();
        self.table.set_rows(vec![]);
        self.details = false;
        self.sha.clear();
        match self.query() {
            Ok((rows, status, sha)) => {
                self.table.set_rows(
                    rows.iter()
                        .map(|r| vec![r.program.clone(), r.index.clone(), r.state.into()])
                        .collect(),
                );
                self.rows = rows;
                self.status = status;
                self.sha = sha;
            }
            Err(e) => self.status = format!("CPF0001 {e}"),
        }
    }
    pub(super) fn help(&self) -> Vec<String> {
        vec![
            "Build References - direct captured program inputs only.".into(),
            "MATCH=current ID/hash; CHANGED=content differs; PRIOR_FILE=older source identity."
                .into(),
            "F8 chooses explicit program LIB/NAME or LIB/PREFIX*. F5 rechecks source/access."
                .into(),
            "Unavailable or unrecorded programs make coverage partial; no inferred references."
                .into(),
            "Enter shows capture details. F12 closes without editing or compiling.".into(),
        ]
    }
    pub(super) fn render(&mut self, f: &mut Frame) {
        let area = super::screen_area(f);
        classic::title(f, area, "", "Build References");
        classic::line(f, area, 2, 2, &self.source, STYLE_NORMAL);
        classic::line(
            f,
            area,
            3,
            2,
            format!("Programs: {} | direct recorded inputs", self.pattern),
            STYLE_NORMAL,
        );
        if let Some(input) = &self.filter {
            classic::line(
                f,
                area,
                5,
                2,
                format!("Program pattern> {input}"),
                STYLE_INPUT_ACTIVE,
            );
        } else if self.details {
            if let Some(r) = self.table.selected().and_then(|i| self.rows.get(i)) {
                let lines = vec![
                    r.program.clone(),
                    format!("Input {} {} | {}", r.index, r.state, r.toolchain),
                    format!("Captured file ID: {}", r.captured_id),
                    "Captured source SHA256:".into(),
                    r.captured_sha.clone(),
                    "Current source SHA256:".into(),
                    self.sha.clone(),
                    format!("Program ID: {}", r.program_id),
                    "Observed program SHA256:".into(),
                    r.program_sha.clone(),
                ];
                for (i, line) in lines.iter().enumerate() {
                    classic::line(f, area, 5 + i as u16, 2, line, STYLE_NORMAL);
                }
            }
        } else {
            self.table.render(
                f,
                Rect::new(
                    area.x + 1,
                    area.y + 5,
                    area.width.saturating_sub(2),
                    area.height.saturating_sub(10),
                ),
            );
        }
        let message = CpfMessage::from_status(self.status.clone());
        f.render_widget(
            Paragraph::new(format!(
                "{} {}",
                message.id,
                sanitize_runtime_message(&message.text)
            ))
            .style(if message.error {
                STYLE_ERROR
            } else {
                STYLE_NORMAL
            })
            .wrap(Wrap { trim: true }),
            Rect::new(
                area.x + 2,
                area.bottom().saturating_sub(4),
                area.width.saturating_sub(4),
                2,
            ),
        );
        HelpBar::new()
            .actions(vec![
                HelpAction::new("Enter", "Details"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F8", "Programs"),
                HelpAction::new("F12", "Return"),
            ])
            .render(
                f,
                Rect::new(
                    area.x + 2,
                    area.bottom().saturating_sub(2),
                    area.width.saturating_sub(4),
                    2,
                ),
            );
    }
    pub(super) fn handle(&mut self, key: KeyEvent) -> bool {
        if let Some(input) = &mut self.filter {
            match key.code {
                KeyCode::F(12) | KeyCode::Esc => self.filter = None,
                KeyCode::Enter => match pattern(input) {
                    Ok(p) => {
                        self.pattern = p;
                        self.filter = None;
                        self.refresh();
                    }
                    Err(e) => {
                        self.rows.clear();
                        self.table.set_rows(vec![]);
                        self.status = format!("CPF0006 {e}");
                    }
                },
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && !c.is_control()
                        && input.len() + c.len_utf8() <= 512 =>
                {
                    input.push(c)
                }
                _ => {}
            }
            return false;
        }
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return true,
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(8) => {
                self.filter = Some(String::new());
                self.details = false;
            }
            KeyCode::Enter => self.details = !self.details,
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(file_id: &str, sha: &str) -> Response {
        let mut r = Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![],
        };
        r.tables = vec![
            ResultTable {
                columns: [
                    "LIBRARY",
                    "PROGRAM",
                    "OBJECT_ID",
                    "BYTES",
                    "CURRENT_SHA256",
                    "RECORD_SCOPE",
                    "INPUT_COUNT",
                    "TOOLCHAIN",
                    "TOOLCHAIN_VERSION",
                ]
                .map(str::to_string)
                .to_vec(),
                rows: vec![
                    vec![
                        "QGPL",
                        "P",
                        "pgmid",
                        "64",
                        &"b".repeat(64),
                        "STATIC_CAPTURED_NOT_RESOLVED",
                        "1",
                        "c400c",
                        "0.2.0",
                    ]
                    .into_iter()
                    .map(|s| Some(s.into()))
                    .collect(),
                ],
            },
            ResultTable {
                columns: ["INDEX", "SOURCE", "FILE_ID", "SOURCE_SHA256"]
                    .map(str::to_string)
                    .to_vec(),
                rows: vec![vec![
                    Some("0".into()),
                    Some("QGPL/S(M)".into()),
                    Some(file_id.into()),
                    Some(sha.into()),
                ]],
            },
        ];
        r
    }
    #[test]
    fn captured_identity_and_hash_states_do_not_adopt_current_source() {
        let sha = "a".repeat(64);
        for (id, digest, state) in [
            ("file", sha.clone(), "MATCH"),
            ("file", "c".repeat(64), "CHANGED"),
            ("old", sha.clone(), "PRIOR_FILE"),
        ] {
            let (found, _) = interpret(
                &response(id, &digest),
                "QGPL/P",
                "pgmid",
                64,
                "QGPL/S(M)",
                "file",
                &sha,
            )
            .unwrap();
            assert_eq!(found[0].state, state);
            assert_eq!(found[0].captured_id, id);
        }
    }
    #[test]
    fn program_identity_size_and_input_schema_changes_are_refused() {
        let sha = "a".repeat(64);
        let r = response("file", &sha);
        assert!(interpret(&r, "QGPL/P", "other", 64, "QGPL/S(M)", "file", &sha).is_err());
        assert!(interpret(&r, "QGPL/P", "pgmid", 65, "QGPL/S(M)", "file", &sha).is_err());
        let mut r = r;
        r.tables[1].columns.swap(0, 1);
        assert!(interpret(&r, "QGPL/P", "pgmid", 64, "QGPL/S(M)", "file", &sha).is_err());
    }
    #[test]
    fn explicit_pattern_is_bounded_catalog_grammar_without_paths() {
        for good in ["qgpl/*", "QGPL/APP*", "QGPL/APP"] {
            assert!(pattern(good).is_ok());
        }
        for bad in ["*", "../P", "QGPL/../P", "QGPL/A*B", "QGPL//P", ""] {
            assert!(pattern(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn unrecorded_or_unrelated_inputs_are_not_invented() {
        let sha = "a".repeat(64);
        let r = response("file", &sha);
        assert!(
            interpret(&r, "QGPL/P", "pgmid", 64, "QGPL/S(OTHER)", "file", &sha)
                .unwrap()
                .0
                .is_empty()
        );
        let mut r = r;
        r.tables[0].rows[0][6] = Some("0".into());
        r.tables[1].rows.clear();
        let (rows, empty) =
            interpret(&r, "QGPL/P", "pgmid", 64, "QGPL/S(M)", "file", &sha).unwrap();
        assert!(rows.is_empty() && empty);
    }
}
