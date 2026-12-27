mod display;

use crossterm::event::{KeyCode, KeyEvent};
use l400::{
    DEFAULT_PF_MEMBER, LogicalFile, PfSchema, PhysicalFile, describe_object, read_pf_schema,
    read_string_attr, resolve_l400_root,
};
use ratatui::{Frame, widgets::TableState};
use std::path::PathBuf;

use crate::screens::{Screen, ScreenResult};
use crate::session::SessionContext;
use crate::widgets::CommandInput;
use l400::cl::DisplayMember;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DataRow {
    rrn: usize,
    revision: Option<String>,
    key: String,
    cells: Vec<String>,
    values: Option<std::collections::BTreeMap<String, Option<String>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Filter,
    Edit,
    Detail(usize),
}

pub struct DspPfm {
    selection: DisplayMember,
    path: PathBuf,
    headers: Vec<String>,
    rows: Vec<DataRow>,
    visible: Vec<DataRow>,
    state: TableState,
    filter: Option<(String, String)>,
    horizontal: usize,
    mode: Mode,
    input: CommandInput,
    page_size: usize,
    detail_rows: usize,
    status: String,
    lf_detail: Option<String>,
    session: SessionContext,
}

impl DspPfm {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let query = crate::cl_parser::checked_command(data.unwrap_or_default())
            .and_then(|tokens| DisplayMember::parse(tokens.get(1..).unwrap_or_default()));
        let (mut selection, error) = match query {
            Ok(value) => (value, None),
            Err(error) => (
                DisplayMember {
                    file: String::new(),
                    member: String::new(),
                    update: false,
                    edit_detail: false,
                },
                Some(error.to_string()),
            ),
        };
        if !session.uses_runtime() && selection.member == "*FIRST" {
            selection.member = DEFAULT_PF_MEMBER.into();
        }
        let path = object_path(&selection.file, &session);
        let mut screen = Self {
            selection,
            path,
            headers: Vec::new(),
            rows: Vec::new(),
            visible: Vec::new(),
            state: TableState::default(),
            filter: None,
            horizontal: 0,
            mode: Mode::Browse,
            input: CommandInput::new(),
            page_size: 1,
            detail_rows: 0,
            status: String::new(),
            lf_detail: None,
            session,
        };
        if let Some(error) = error {
            screen.status = error;
        } else {
            screen.refresh();
        }
        screen
    }

    fn refresh(&mut self) {
        if self.selection.file.is_empty() {
            return;
        }
        self.headers.clear();
        self.rows.clear();
        self.horizontal = 0;
        self.lf_detail = None;
        if self.session.uses_runtime() {
            self.selection.edit_detail = true;
            let args = self.selection.arguments();
            match self.session.execute_runtime("DSPPFM", &args) {
                Ok(mut response) => {
                    if let Some(mut table) = response.tables.pop() {
                        let reviewed = table.columns.last().is_some_and(|key| key == "*REVISION");
                        if reviewed {
                            table.columns.pop();
                        }
                        self.headers = table.columns;
                        self.rows = table
                            .rows
                            .into_iter()
                            .map(|mut cells| {
                                let revision = if reviewed && cells.len() == self.headers.len() + 1
                                {
                                    cells.pop().flatten().filter(|value| !value.is_empty())
                                } else {
                                    None
                                };
                                let rrn = cells
                                    .first()
                                    .and_then(Option::as_deref)
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0);
                                let values = self
                                    .headers
                                    .iter()
                                    .cloned()
                                    .zip(cells.iter().cloned())
                                    .skip(1)
                                    .collect();
                                DataRow {
                                    rrn,
                                    revision,
                                    key: String::new(),
                                    cells: cells
                                        .into_iter()
                                        .map(|v| v.unwrap_or_else(|| "<NULL>".into()))
                                        .collect(),
                                    values: Some(values),
                                }
                            })
                            .collect();
                        self.status = format!(
                            "{} records in MBR({}).",
                            self.rows.len(),
                            self.selection.member
                        );
                    } else {
                        self.status = response.message;
                    }
                }
                Err(error) => self.status = error,
            }
            self.apply_filter();
            return;
        }
        if self.selection.update {
            self.status = "CPF0006 LOCK(*UPDATE) requires a database job.".into();
            self.apply_filter();
            return;
        }
        match describe_object(&self.path) {
            Ok(object) if object.attribute.as_deref() == Some("LF") => self.load_lf(),
            Ok(_) => self.load_pf(),
            Err(error) => self.status = format!("Error opening {}: {error}", self.selection.file),
        }
        self.apply_filter();
    }

    fn load_pf(&mut self) {
        let schema = read_pf_schema(&self.path).unwrap_or_else(|_| PfSchema::minimal(0));
        self.headers = pf_headers(&schema);
        match PhysicalFile::open_member(&self.path, &self.selection.member)
            .and_then(|pf| pf.read_all())
        {
            Ok(records) => {
                self.rows = records
                    .into_iter()
                    .enumerate()
                    .map(|(idx, (key, data))| DataRow {
                        values: None,
                        revision: None,
                        rrn: idx + 1,
                        key: String::from_utf8_lossy(&key).to_string(),
                        cells: pf_cells(idx + 1, &schema, &key, &data),
                    })
                    .collect();
                self.status = format!(
                    "{} records in MBR({}).",
                    self.rows.len(),
                    self.selection.member
                );
            }
            Err(error) => self.status = format!("Error reading PF: {error}"),
        }
    }

    fn load_lf(&mut self) {
        self.headers = vec![
            "RRN".to_string(),
            "LF_KEY".to_string(),
            "PF_KEY".to_string(),
        ];
        match LogicalFile::open(&self.path).and_then(|lf| lf.read_all_idx()) {
            Ok(records) => {
                let base = read_string_attr(&self.path, l400::L400_BASE_PF_ATTR)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string());
                let keys = read_pf_schema(PathBuf::from(&base).as_path())
                    .map(|schema| schema.key_fields.join(","))
                    .unwrap_or_else(|_| "KEY".to_string());
                self.lf_detail = Some(format!("Base PF: {base} Key fields: {keys}"));
                self.rows = records
                    .into_iter()
                    .enumerate()
                    .map(|(idx, (secondary, primary))| DataRow {
                        values: None,
                        revision: None,
                        rrn: idx + 1,
                        key: String::from_utf8_lossy(&secondary).to_string(),
                        cells: vec![
                            (idx + 1).to_string(),
                            String::from_utf8_lossy(&secondary).to_string(),
                            String::from_utf8_lossy(&primary).to_string(),
                        ],
                    })
                    .collect();
                self.status = format!(
                    "{} LF index rows. {}",
                    self.rows.len(),
                    self.lf_detail.clone().unwrap_or_default()
                );
            }
            Err(error) => self.status = format!("Error reading LF: {error}"),
        }
    }

    fn apply_filter(&mut self) {
        let previous = self.selected().map(|row| row.rrn);
        self.visible = self
            .rows
            .iter()
            .filter(|row| {
                self.filter.as_ref().is_none_or(|(field, value)| {
                    self.headers
                        .iter()
                        .position(|header| header == field)
                        .and_then(|index| row.cells.get(index))
                        .is_some_and(|cell| cell.contains(value))
                })
            })
            .cloned()
            .collect();
        if self.visible.is_empty() {
            self.state.select(None);
        } else {
            let selected = previous
                .and_then(|rrn| self.visible.iter().position(|row| row.rrn == rrn))
                .unwrap_or(0);
            self.state.select(Some(selected));
        }
    }

    fn selected(&self) -> Option<&DataRow> {
        self.state
            .selected()
            .and_then(|index| self.visible.get(index))
    }

    fn begin_input(&mut self, mode: Mode, value: String) {
        self.mode = mode;
        self.input.clear();
        self.input.active = true;
        self.input.cursor = value.len();
        self.input.value = value;
    }

    fn cancel_input(&mut self) {
        self.input.clear();
        self.input.active = false;
        self.mode = Mode::Browse;
    }

    fn can_edit(&self) -> bool {
        self.lf_detail.is_none()
            && (!self.session.uses_runtime()
                || self
                    .selected()
                    .is_some_and(|row| row.rrn > 0 && row.revision.is_some()))
    }

    fn begin_edit(&mut self) {
        if !self.can_edit() {
            self.status = "CPF0006 Select a physical file record with a current revision.".into();
            return;
        }
        if let Some(row) = self.selected() {
            let value = if let Some(values) = &row.values {
                serde_json::to_string(values).expect("record values have string keys")
            } else {
                format!(
                    "{} {}",
                    row.key,
                    row.cells.last().cloned().unwrap_or_default()
                )
            };
            self.begin_input(Mode::Edit, value);
        }
    }

    fn finish_edit(&mut self) {
        if self.session.uses_runtime() {
            if let Some(row) = self.selected()
                && let Some(revision) = &row.revision
                && row.rrn > 0
            {
                let values = &self.input.value;
                let mut args = self.selection.target();
                args.push(format!("RRN({})", row.rrn));
                args.push(l400::cl::encode_field("REVISION", revision));
                args.push(l400::cl::encode_field("VALUES", values));
                self.cancel_input();
                match self.session.execute_runtime("WRTPFM", &args) {
                    Ok(_) => self.refresh(),
                    Err(error) => self.status = error,
                }
            }
            return;
        }
        let mut parts = self.input.value.splitn(2, ' ');
        let key = parts.next().unwrap_or_default().trim().to_string();
        let data = parts.next().unwrap_or_default().trim().to_string();
        self.cancel_input();
        match PhysicalFile::open_member(&self.path, &self.selection.member)
            .and_then(|pf| pf.write_rcd(key.as_bytes(), data.as_bytes()))
        {
            Ok(_) => {
                self.status = format!("Record KEY({key}) changed.");
                self.refresh();
            }
            Err(error) => self.status = format!("Error editing record: {error}"),
        }
    }

    fn finish_filter(&mut self) {
        let value = self.input.value.trim();
        let next = if value.is_empty() {
            None
        } else if let Some((field, wanted)) = value.split_once('=')
            && let Some(name) = self
                .headers
                .iter()
                .find(|name| name.eq_ignore_ascii_case(field.trim()))
        {
            Some((name.clone(), wanted.to_string()))
        } else {
            self.status = "CPF0006 Enter a displayed field name followed by = and a value.".into();
            return;
        };
        self.cancel_input();
        self.filter = next;
        self.apply_filter();
        self.status = format!(
            "{} of {} records selected.",
            self.visible.len(),
            self.rows.len()
        );
    }

    fn move_selection(&mut self, key: KeyCode) {
        if let Some(index) = self.state.selected() {
            let last = self.visible.len().saturating_sub(1);
            let next = match key {
                KeyCode::Home => 0,
                KeyCode::End => last,
                KeyCode::Up => index.saturating_sub(1),
                KeyCode::Down => index.saturating_add(1),
                KeyCode::PageUp => index.saturating_sub(self.page_size),
                KeyCode::PageDown => index.saturating_add(self.page_size),
                _ => return,
            }
            .min(last);
            self.state.select(Some(next));
            if matches!(key, KeyCode::PageUp | KeyCode::PageDown) {
                *self.state.offset_mut() =
                    next.min(self.visible.len().saturating_sub(self.page_size));
            }
        }
    }
}

impl Screen for DspPfm {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        match self.mode {
            Mode::Detail(_) => vec![
                "Display record".into(),
                "Page Up and Page Down show all fields and full values. F12 returns to this row.".into(),
                "Text is quoted. A database null has no quotes.".into(),
            ],
            Mode::Filter => vec![
                "Select records".into(),
                "Enter FIELD=value. Field names ignore case. Text matches a case-sensitive substring.".into(),
                "Clear the field and press Enter for all rows. F12 keeps the previous filter.".into(),
            ],
            Mode::Edit => vec![
                "Edit record".into(),
                if self.session.uses_runtime() { "Keep the JSON field names. Values are quoted strings or null." } else { "Enter the key, a space and the record data." }.into(),
                "Use Home, End and the cursor keys within the field. Insert switches overwrite mode.".into(),
                "Enter sends the change for this record. F12 cancels without writing.".into(),
            ],
            Mode::Browse => vec![
                "DSPPFM - Display Physical File Member".into(),
                "Use the arrows, Home, End and paging keys to select a row. 5 displays every field.".into(),
                "F10 and F11 move between columns. F17 narrows the displayed rows.".into(),
                "2 edits a physical record. If it changed, press F5 to read it again.".into(),
                "LOCK(*UPDATE) needs commitment control and change authority.".into(),
                "F5 rereads the same selection. End commitment control in this job to release locks.".into(),
            ],
        }
    }

    fn render(&mut self, frame: &mut Frame) {
        self.draw(frame);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match self.mode {
            Mode::Edit | Mode::Filter => match key.code {
                KeyCode::Enter if self.mode == Mode::Edit => self.finish_edit(),
                KeyCode::Enter => self.finish_filter(),
                KeyCode::Esc | KeyCode::F(3 | 12) => self.cancel_input(),
                KeyCode::Tab | KeyCode::BackTab => {}
                KeyCode::Char(_)
                    if self.input.value.len() >= l400::service::MAX_FRAME
                        && !key
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL) =>
                {
                    self.status = "CPF0006 Entry exceeds the request limit.".into();
                }
                _ => {
                    self.input.handle_key(key);
                }
            },
            Mode::Detail(start) => {
                let last = self.detail_rows.saturating_sub(1) / self.page_size * self.page_size;
                self.mode = match key.code {
                    KeyCode::Esc | KeyCode::F(3 | 12) => Mode::Browse,
                    KeyCode::PageUp => Mode::Detail(start.saturating_sub(self.page_size)),
                    KeyCode::PageDown => {
                        Mode::Detail(start.saturating_add(self.page_size).min(last))
                    }
                    KeyCode::Home => Mode::Detail(0),
                    KeyCode::End => Mode::Detail(last),
                    _ => self.mode,
                };
            }
            Mode::Browse => match key.code {
                KeyCode::F(3 | 12) | KeyCode::Esc => return ScreenResult::back(),
                KeyCode::F(5) => self.refresh(),
                KeyCode::F(10) => self.horizontal = self.horizontal.saturating_sub(1),
                KeyCode::F(11) => {
                    self.horizontal = self
                        .horizontal
                        .saturating_add(1)
                        .min(self.headers.len().saturating_sub(1));
                }
                KeyCode::F(17) => self.begin_input(
                    Mode::Filter,
                    self.filter
                        .as_ref()
                        .map(|(field, value)| format!("{field}={value}"))
                        .unwrap_or_default(),
                ),
                KeyCode::Char('2') => self.begin_edit(),
                KeyCode::Char('5') | KeyCode::Enter if self.selected().is_some() => {
                    self.mode = Mode::Detail(0);
                }
                code => self.move_selection(code),
            },
        }
        ScreenResult::none()
    }
}

fn object_path(spec: &str, session: &SessionContext) -> PathBuf {
    let root = resolve_l400_root();
    if let Some((library, file)) = spec.split_once('/') {
        root.join(library).join(file)
    } else {
        root.join(session.snapshot().current_library).join(spec)
    }
}

fn pf_headers(schema: &PfSchema) -> Vec<String> {
    if schema.fields.is_empty() {
        vec!["RRN".to_string(), "KEY".to_string(), "DATA".to_string()]
    } else {
        let mut headers = vec!["RRN".to_string()];
        headers.extend(schema.fields.iter().map(|field| field.name.clone()));
        headers
    }
}

fn pf_cells(rrn: usize, schema: &PfSchema, key: &[u8], data: &[u8]) -> Vec<String> {
    let key = String::from_utf8_lossy(key).to_string();
    let data = String::from_utf8_lossy(data).to_string();
    if schema.fields.is_empty() {
        vec![rrn.to_string(), key, data]
    } else {
        let parts = data.split('|').map(str::to_string).collect::<Vec<_>>();
        let mut cells = vec![rrn.to_string()];
        for field in &schema.fields {
            if field.name == "KEY" || field.name == "RRN" {
                cells.push(key.clone());
            } else if field.name == "DATA" {
                cells.push(data.clone());
            } else {
                cells.push(
                    parts
                        .get(cells.len().saturating_sub(2))
                        .cloned()
                        .unwrap_or_default(),
                );
            }
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_headers_include_pf_fields() {
        let schema = PfSchema {
            record_len: 80,
            fields: vec![
                l400::PfField {
                    name: "KEY".into(),
                    type_: "CHAR".into(),
                    length: 10,
                    text: None,
                },
                l400::PfField {
                    name: "DATA".into(),
                    type_: "CHAR".into(),
                    length: 40,
                    text: None,
                },
            ],
            key_fields: vec!["KEY".into()],
        };
        assert_eq!(pf_headers(&schema), vec!["RRN", "KEY", "DATA"]);
    }
}

#[cfg(test)]
mod record_display_tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    fn fixture(rows: usize) -> DspPfm {
        // No catalog lookups. Populate the display from a typed table snapshot.
        let mut screen = DspPfm::new(None, SessionContext::new(501));
        screen.selection = DisplayMember::parse(&["QGPL/BATCHDB".into()]).unwrap();
        screen.status.clear();
        screen.headers = vec!["RRN".into(), "ID".into(), "VALUE".into()];
        screen.rows = (1..=rows)
            .map(|i| DataRow {
                rrn: i,
                revision: None,
                key: i.to_string(),
                cells: vec![i.to_string(), i.to_string(), (41 + i).to_string()],
                values: None,
            })
            .collect();
        screen.apply_filter();
        screen
    }

    fn draw(screen: &mut DspPfm, width: u16, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|frame| screen.render(frame)).unwrap();
        term.backend()
            .buffer()
            .content()
            .chunks(usize::from(width))
            .map(|line| line.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn press(screen: &mut DspPfm, code: KeyCode) {
        screen.handle_key(KeyEvent::from(code));
    }

    fn enter(screen: &mut DspPfm, text: &str) {
        for c in text.chars() {
            press(screen, KeyCode::Char(c));
        }
        press(screen, KeyCode::Enter);
    }

    #[test]
    fn both_sizes_keep_the_live_record_marker_and_page_by_visible_rows() {
        for (width, height) in [(80, 24), (132, 27)] {
            let mut view = fixture(1);
            let display = draw(&mut view, width, height);
            assert!(display.contains("File: QGPL/BATCHDB MBR(PF_MEMBER) Count(1)"));
            let mut text = display.lines().skip_while(|row| !row.contains("RRN"));
            assert_eq!(
                text.next().unwrap().split_whitespace().collect::<Vec<_>>(),
                ["RRN", "ID", "VALUE"]
            );
            assert_eq!(
                text.next().unwrap().split_whitespace().collect::<Vec<_>>(),
                ["1", "1", "42"]
            );
            assert!(display.contains("Bottom") && display.contains("F17=Filter"));
            let mut view = fixture(80);
            assert!(draw(&mut view, width, height).contains("More..."));
            let size = view.page_size;
            press(&mut view, KeyCode::PageDown);
            assert_eq!(view.selected().unwrap().rrn, size + 1);
            press(&mut view, KeyCode::PageUp);
            assert_eq!(view.selected().unwrap().rrn, 1);
            press(&mut view, KeyCode::End);
            assert!(draw(&mut view, width, height).contains("Bottom"));
            assert_eq!(view.selected().unwrap().rrn, 80);
        }
    }

    #[test]
    fn filter_keeps_values_case_sensitive_and_rejects_unknown_fields_without_losing_input() {
        let mut view = fixture(3);
        view.rows[1].cells[2] = "Café counter".into();
        view.apply_filter();
        press(&mut view, KeyCode::End);
        press(&mut view, KeyCode::F(17));
        enter(&mut view, "MISSING=Café");
        assert!(view.status.starts_with("CPF0006") && view.visible.len() == 3);
        assert_eq!(view.input.value, "MISSING=Café");
        press(&mut view, KeyCode::Home);
        view.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
        enter(&mut view, "value=Café");
        assert_eq!(view.visible.len(), 1);
        assert_eq!(view.selected().unwrap().rrn, 2);
        press(&mut view, KeyCode::F(17));
        press(&mut view, KeyCode::F(12));
        assert_eq!(view.visible.len(), 1);
        press(&mut view, KeyCode::F(17));
        press(&mut view, KeyCode::Home);
        view.handle_key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL));
        press(&mut view, KeyCode::Enter);
        assert_eq!(view.visible.len(), 3);
        assert_eq!(view.selected().unwrap().rrn, 2);
    }

    #[test]
    fn details_distinguish_null_and_wrapped_text_and_return_to_the_original_row() {
        let mut view = fixture(3);
        let long = format!("{}END-OF-RECORD", "ñ".repeat(2700));
        view.rows[1].cells[1] = "<NULL>".into();
        view.rows[1].cells[2] = long;
        view.rows[1].values = Some([("ID".to_owned(), None)].into_iter().collect());
        view.apply_filter();
        press(&mut view, KeyCode::Down);
        press(&mut view, KeyCode::Char('5'));
        let first = draw(&mut view, 80, 24);
        assert!(first.contains("ID = null") && first.contains("More..."));
        assert!(!first.contains("END-OF-RECORD"));
        press(&mut view, KeyCode::End);
        assert!(draw(&mut view, 80, 24).contains("END-OF-RECORD"));
        press(&mut view, KeyCode::Home);
        press(&mut view, KeyCode::F(12));
        assert_eq!(view.selected().unwrap().rrn, 2);
        press(&mut view, KeyCode::Char('2'));
        press(&mut view, KeyCode::Home);
        press(&mut view, KeyCode::Insert);
        press(&mut view, KeyCode::Char('É'));
        assert!(view.input.value.starts_with('É'));
        press(&mut view, KeyCode::F(12));
        assert!(view.input.value.is_empty());
        assert_eq!(view.selected().unwrap().cells[1], "<NULL>");
    }
}
