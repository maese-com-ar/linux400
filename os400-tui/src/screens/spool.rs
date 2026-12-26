//! Authenticated spool UI: captured durable targets, fresh reads, no local fallback.
use super::{Screen, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::*,
    widgets::{ConfirmDialog, InputField, SubfileTable},
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::Response;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    number: u64,
    name: String,
    uid: u32,
    user: String,
    job: Option<u64>,
    session: String,
    queue: String,
    queue_id: String,
    state: String,
    bytes: usize,
    digest: String,
}
impl Row {
    fn origin(&self, other: &Self) -> bool {
        self.number == other.number
            && self.name == other.name
            && self.uid == other.uid
            && self.user == other.user
            && self.job == other.job
            && self.session == other.session
            && self.queue == other.queue
            && self.queue_id == other.queue_id
            && self.digest == other.digest
    }
    fn decode(response: &Response) -> Result<Vec<Self>, String> {
        let columns = [
            "NUMBER",
            "NAME",
            "UID",
            "USER",
            "JOB",
            "SESSION_ID",
            "OUTQ",
            "QUEUE_ID",
            "STATE",
            "BYTES",
            "SHA256",
        ];
        if !response.succeeded() || response.tables.len() != 1 {
            return Err("Invalid spool response".into());
        }
        let table = &response.tables[0];
        if table.columns.len() != columns.len()
            || table.rows.len() > 64
            || columns
                .iter()
                .any(|n| table.columns.iter().filter(|c| c.as_str() == *n).count() != 1)
        {
            return Err("Invalid spool columns/capacity".into());
        }
        let mut numbers = BTreeSet::new();
        table
            .rows
            .iter()
            .map(|row| {
                if row.len() != columns.len() {
                    return Err("Invalid spool row".into());
                }
                let get = |n: &str| {
                    row[table.columns.iter().position(|c| c == n).unwrap()]
                        .clone()
                        .ok_or_else(|| "Missing spool value".to_string())
                };
                let job = row[table.columns.iter().position(|c| c == "JOB").unwrap()]
                    .as_ref()
                    .map(|v| v.parse::<u64>().map_err(|e| e.to_string()))
                    .transpose()?;
                let r = Self {
                    number: get("NUMBER")?.parse::<u64>().map_err(|e| e.to_string())?,
                    name: get("NAME")?,
                    uid: get("UID")?.parse::<u32>().map_err(|e| e.to_string())?,
                    user: get("USER")?,
                    job,
                    session: get("SESSION_ID")?,
                    queue: get("OUTQ")?,
                    queue_id: get("QUEUE_ID")?,
                    state: get("STATE")?,
                    bytes: get("BYTES")?.parse::<usize>().map_err(|e| e.to_string())?,
                    digest: get("SHA256")?,
                };
                if r.number == 0
                    || !numbers.insert(r.number)
                    || r.job == Some(0)
                    || r.bytes > 65536
                    || l400::scheduler::SessionId::try_from(r.session.clone()).is_err()
                    || r.digest.len() != 64
                    || !r
                        .digest
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    || r.queue_id.is_empty()
                    || r.queue_id.len() > 128
                    || !r.queue_id.bytes().all(|b| b.is_ascii_graphic())
                    || !matches!(
                        r.state.as_str(),
                        "Ready" | "Held" | "Writing" | "Delivered" | "Interrupted" | "Retained"
                    )
                {
                    return Err("Invalid spool identity/state/bounds".into());
                }
                l400::object::validate_object_name(&r.name).map_err(|e| e.to_string())?;
                l400::object::validate_object_name(&r.user).map_err(|e| e.to_string())?;
                let components = r.queue.split('/').collect::<Vec<_>>();
                if components.len() != 2
                    || components
                        .iter()
                        .any(|n| l400::object::validate_object_name(n).is_err())
                {
                    return Err("Invalid spool queue".into());
                }
                Ok(r)
            })
            .collect()
    }
}
#[derive(Clone)]
enum Modal {
    Detail(Row, String),
    Confirm(Row, ConfirmDialog),
    Change(Row, Change, InputField),
}
#[derive(Clone, Copy)]
enum Change {
    Copy,
    Move,
    Keep,
}
impl Change {
    fn input(self) -> InputField {
        let (label, width) = match self {
            Self::Copy => ("Copy to LIB/PF", 52),
            Self::Move => ("Move to LIB/OUTQ", 52),
            Self::Keep => ("Retain for days (1-3650)", 4),
        };
        let mut input = InputField::new(label, width).uppercase();
        input.active = true;
        input
    }
    fn instruction(self) -> &'static str {
        match self {
            Self::Copy => "Use a keyed PF with CHAR fields SPLF(20), SHA256(64), PAYLOAD(65536).",
            Self::Move => {
                "Move ready or held output to an authorized queue. A held file stays held."
            }
            Self::Keep => {
                "The deadline can only be extended. Expired files require explicit deletion."
            }
        }
    }
    fn command(self, value: &str) -> Result<(&'static str, String), String> {
        if matches!(self, Self::Keep) {
            let days = value
                .parse::<u16>()
                .ok()
                .filter(|n| (1..=3650).contains(n) && n.to_string() == value)
                .ok_or("Specify a whole number of days from 1 to 3650.")?;
            return Ok(("CHGSPLFA", format!("RTNDAYS({days})")));
        }
        if !value.split_once('/').is_some_and(|(library, file)| {
            [library, file]
                .into_iter()
                .all(|name| l400::object::validate_object_name(name).is_ok())
        }) {
            return Err("Enter a qualified library and object name.".into());
        }
        let value = l400::cl::quote_value(value);
        if matches!(self, Self::Copy) {
            Ok(("CPYSPLF", format!("TOFILE({value})")))
        } else {
            Ok(("CHGSPLFA", format!("OUTQ({value})")))
        }
    }
}
pub(super) fn sql_receipt(
    response: &Response,
    job: &str,
    queue: &str,
    queue_id: &str,
    payload: &str,
) -> Result<String, String> {
    let rows = Row::decode(response)?;
    if let [r] = rows.as_slice()
        && r.name == "STRSQL"
        && r.session == job
        && r.queue == queue
        && r.queue_id == queue_id
        && r.bytes == payload.len()
        && r.digest == l400::spool::digest(payload.as_bytes())
    {
        return Ok(format!(
            "CPF0000 Spool {} in {} ({})",
            r.number, r.queue, r.state
        ));
    }
    Err("CPF9898 Review WRKSPLF. SQL output receipt could not be verified.".into())
}

pub(super) fn job_spool_lines(
    response: &Response,
    job: &l400::service::JobView,
    session: Option<&str>,
) -> Result<Vec<String>, String> {
    let rows = Row::decode(response)?;
    if rows.iter().any(|r| {
        r.job != Some(job.number)
            || r.uid != job.uid
            || r.user != job.user
            || session != Some(r.session.as_str())
    }) {
        return Err("Spool origin does not match durable job/session; refresh".into());
    }
    if rows.is_empty() {
        return Ok(vec![
            "No authorized spool for this durable job/session.".into(),
        ]);
    }
    Ok(rows
        .into_iter()
        .map(|r| {
            format!(
                "Spool {} {} {} {} bytes OUTQ {}",
                r.number, r.name, r.state, r.bytes, r.queue
            )
        })
        .collect())
}
pub struct SpoolView {
    session: SessionContext,
    queue: Option<String>,
    filter: Option<u64>,
    job_scope: Option<l400::service::JobSelector>,
    queue_id: Option<String>,
    invalid_query: bool,
    input: InputField,
    choosing: bool,
    rows: Vec<Row>,
    table: SubfileTable,
    pending: VecDeque<(Row, String)>,
    modal: Option<Modal>,
    scroll: u16,
    status: String,
}
impl SpoolView {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut s = Self {
            session,
            queue: None,
            filter: None,
            job_scope: None,
            queue_id: None,
            invalid_query: false,
            input: InputField::new("OUTQ (empty=all authorized)", 255).uppercase(),
            choosing: false,
            rows: vec![],
            table: SubfileTable::new(
                vec!["Opt", "Number", "Name", "User", "OUTQ", "State"],
                vec![4, 8, 12, 12, 20, 12],
            ),
            pending: VecDeque::new(),
            modal: None,
            scroll: 0,
            status: String::new(),
        };
        let result = (|| {
            if let Some(data) = data {
                let (command, args) = data.split_once(' ').unwrap_or((data, ""));
                if !matches!(command, "WRKSPLF" | "WRKOUTQ" | "DSPOUTQ") {
                    return Err("Unsupported spool view command".to_string());
                }
                let fields = l400::cl::parse_fields(args).map_err(|e| e.to_string())?;
                if fields
                    .keys()
                    .any(|k| !matches!(k.as_str(), "OUTQ" | "SPLF" | "JOB" | "OUTQID"))
                {
                    return Err("Unsupported spool view parameter".into());
                }
                s.queue = fields.get("OUTQ").cloned();
                if let Some(id) = fields.get("OUTQID") {
                    l400::scheduler::registry::Reference::new(s.queue.as_deref().unwrap_or(""), id)
                        .map_err(|e| e.to_string())?;
                    s.queue_id = Some(id.clone());
                }
                s.filter = fields
                    .get("SPLF")
                    .map(|n| n.parse::<u64>().map_err(|e| e.to_string()))
                    .transpose()?;
                s.job_scope = fields
                    .get("JOB")
                    .map(|n| {
                        n.parse::<l400::service::JobSelector>()
                            .map_err(|e| e.to_string())
                    })
                    .transpose()?;
                if s.job_scope.is_some() && command != "WRKSPLF" {
                    return Err(
                        "Positive durable JOB selector is available only for WRKSPLF".into(),
                    );
                }
                if s.filter == Some(0) {
                    return Err("Positive durable SPLF required".into());
                }
                s.choosing = command != "WRKSPLF" && s.queue.is_none();
            }
            Ok(())
        })();
        match result {
            Ok(()) if !s.choosing => s.refresh(),
            Ok(()) => s.status = "Specify OUTQ; service authority applies.".into(),
            Err(e) => {
                s.invalid_query = true;
                s.fail(e)
            }
        }
        s
    }
    fn args(&self, file: Option<u64>) -> Vec<String> {
        let mut args = vec![];
        if let Some(q) = &self.queue {
            args.push(format!("OUTQ({})", l400::cl::quote_value(q)));
        }
        if let Some(id) = &self.queue_id {
            args.push(format!("OUTQID({})", l400::cl::quote_value(id)));
        }
        if let Some(n) = file.or(self.filter) {
            args.push(format!("SPLF({n})"));
        }
        if let Some(n) = &self.job_scope {
            args.push(format!("JOB({n})"));
        }
        args
    }
    fn fail(&mut self, error: String) {
        self.rows.clear();
        self.table.set_rows(vec![]);
        self.pending.clear();
        self.modal = None;
        self.status = error;
        self.scroll = 0;
    }
    fn update_table(&mut self) {
        self.table.set_rows(
            self.rows
                .iter()
                .map(|r| {
                    vec![
                        String::new(),
                        r.number.to_string(),
                        r.name.clone(),
                        r.user.clone(),
                        r.queue.clone(),
                        r.state.clone(),
                    ]
                })
                .collect(),
        );
    }
    fn refresh(&mut self) {
        if self.invalid_query {
            return;
        }
        self.pending.clear();
        self.modal = None;
        match self
            .session
            .execute_runtime("WRKSPLF", &self.args(None))
            .and_then(|r| Row::decode(&r))
            .and_then(|rows| {
                if self
                    .job_scope
                    .as_ref()
                    .is_some_and(|n| rows.iter().any(|r| r.job != Some(n.number())))
                {
                    Err("Runtime returned spool from another job".into())
                } else if self.queue_id.as_ref().is_some_and(|id| {
                    rows.iter()
                        .any(|r| &r.queue_id != id || Some(&r.queue) != self.queue.as_ref())
                }) {
                    Err("Runtime returned spool from another queue".into())
                } else if self
                    .filter
                    .is_some_and(|n| rows.iter().any(|r| r.number != n))
                {
                    Err("Runtime returned a different spool number".into())
                } else {
                    Ok(rows)
                }
            }) {
            Ok(rows) => {
                self.rows = rows;
                self.update_table();
                self.status = format!(
                    "{} authorized files; F5 revalidates. No local fallback.",
                    self.rows.len()
                );
            }
            Err(e) => self.fail(e),
        }
    }
    fn current(&self, row: &Row, mutation: bool) -> Result<Row, String> {
        let args = self.args(Some(row.number));
        let response = self.session.execute_runtime("WRKSPLF", &args)?;
        let rows = Row::decode(&response)?;
        if rows.len() != 1 || !row.origin(&rows[0]) || mutation && row != &rows[0] {
            return Err("Spool changed/unavailable; refresh and review again".into());
        }
        Ok(rows[0].clone())
    }
    fn display(&mut self, row: &Row) -> Result<(), String> {
        let row = self.current(row, false)?;
        let response = self
            .session
            .execute_runtime("DSPSPLF", &[format!("SPLF({})", row.number)])?;
        if response.tables.len() != 1 {
            return Err("Invalid spool content result".into());
        }
        let t = &response.tables[0];
        if t.columns != ["NUMBER", "CONTENT", "SHA256", "STATE"]
            || t.rows.len() != 1
            || t.rows[0].len() != 4
        {
            return Err("Invalid spool content columns".into());
        }
        let cells = &t.rows[0];
        let content = cells[1].clone().ok_or("Missing spool content")?;
        if cells[0].as_deref() != Some(row.number.to_string().as_str())
            || cells[2].as_deref() != Some(row.digest.as_str())
            || content.len() != row.bytes
            || l400::spool::digest(content.as_bytes()) != row.digest
            || !matches!(
                cells[3].as_deref(),
                Some("Ready" | "Held" | "Writing" | "Delivered" | "Interrupted" | "Retained")
            )
        {
            return Err("Spool content identity/digest/bounds differ".into());
        }
        self.modal = Some(Modal::Detail(row, content));
        self.scroll = 0;
        Ok(())
    }
    fn mutate(&mut self, row: &Row, command: &str) -> Result<(), String> {
        self.current(row, true)?;
        let mut args = vec![format!("SPLF({})", row.number)];
        if command == "DLTSPLF" {
            args.push("CONFIRM(*YES)".into());
        }
        self.session.execute_runtime(command, &args)?;
        Ok(())
    }
    fn change(&mut self, row: &Row, change: Change) -> Result<(), String> {
        let current = self.current(row, true)?;
        self.status = if matches!(change, Change::Keep) {
            self.session
                .execute_runtime(
                    "DSPSPLF",
                    &[format!("SPLF({})", row.number), "DETAIL(*RETENTION)".into()],
                )?
                .message
        } else {
            format!(
                "SPLF {} {} on {}. Review the destination before applying.",
                row.number, row.name, row.queue
            )
        };
        self.modal = Some(Modal::Change(current, change, change.input()));
        Ok(())
    }
    fn edit(&mut self, row: Row, change: Change, mut input: InputField, key: KeyEvent) {
        match key.code {
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => {
                self.refresh();
                return;
            }
            KeyCode::F(10) => match change.command(input.value.trim()) {
                Err(message) => self.status = message,
                Ok((command, argument)) => {
                    let result = self.current(&row, true).and_then(|_| {
                        self.session
                            .execute_runtime(command, &[format!("SPLF({})", row.number), argument])
                    });
                    match result {
                        Err(error) => self.fail(error),
                        Ok(response) => {
                            self.modal = None;
                            let last = self.pending.is_empty();
                            self.advance();
                            if last && !self.rows.is_empty() && !matches!(change, Change::Move) {
                                self.status = response.message;
                            }
                        }
                    }
                    return;
                }
            },
            KeyCode::Enter => self.status = "Review the value and press F10 to apply.".into(),
            KeyCode::Char(c) if c.is_ascii_graphic() => input.insert_char(c),
            KeyCode::Backspace => input.delete_back(),
            _ => {}
        }
        self.modal = Some(Modal::Change(row, change, input));
    }
    fn advance(&mut self) {
        while let Some((row, option)) = self.pending.pop_front() {
            let result = match option.as_str(){
                "2"=>self.mutate(&row,"HLDSPOOL"),
                "3"=>self.mutate(&row,"RLSSPOOL"),
                "4"=>self.current(&row,true).map(|current|{
                    self.modal=Some(Modal::Confirm(current,ConfirmDialog::new("Cancel spooled file",format!("OUTQ {} SPLF {} {}\nCancel and clear payload? External output cannot be undone.",row.queue,row.number,row.state))));
                }),
                "5"=>self.display(&row),
                "6"=>self.change(&row,Change::Copy),
                "7"=>self.change(&row,Change::Move),
                "8"=>self.change(&row,Change::Keep),
                _=>Err(format!("Unknown spool option {option}. Remaining batch cancelled.")),
            };
            if let Err(e) = result {
                self.fail(e);
                return;
            }
            if self.modal.is_some() {
                return;
            }
        }
        self.refresh();
    }
    pub fn cached_count(&self) -> usize {
        self.rows.len()
    }
    pub fn visible_content(&self) -> Option<&str> {
        match &self.modal {
            Some(Modal::Detail(_, text)) => Some(text),
            _ => None,
        }
    }
}
impl Screen for SpoolView {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (!self.choosing && self.modal.is_none()).then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn activate(&mut self) -> ScreenResult {
        if !self.choosing && self.modal.is_none() && !self.table.has_options() {
            self.refresh();
        }
        ScreenResult::none()
    }
    fn contextual_help(&self) -> Vec<String> {
        vec![match &self.modal{
            Some(Modal::Confirm(..))=>"Enter confirms deletion after another authority and state check. F12 cancels.",
            Some(Modal::Detail(..))=>"F5 revalidates content. F12 continues options. Esc cancels the batch.",
            Some(Modal::Change(_,change,_))=>change.instruction(),
            None=>"2=Hold 3=Release 4=Cancel 5=Display 6=Copy to PF 7=Move 8=Retention. Enter processes selected rows.",
        }.into(),"Every action checks the current queue and owner. If access changes, refresh the list before continuing.".into()]
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.choosing {
            match key.code {
                KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => {
                    self.choosing = false;
                    self.refresh();
                }
                KeyCode::Enter => {
                    self.queue = (!self.input.value.trim().is_empty())
                        .then(|| self.input.value.trim().into());
                    self.filter = None;
                    self.choosing = false;
                    self.refresh();
                }
                KeyCode::Char(c) => self.input.insert_char(c),
                KeyCode::Backspace => self.input.delete_back(),
                _ => {}
            }
            return ScreenResult::none();
        }
        if let Some(modal) = self.modal.clone() {
            match modal {
                Modal::Change(row, change, input) => self.edit(row, change, input, key),
                Modal::Confirm(row, mut dialog) => {
                    dialog.handle_key(key);
                    match dialog.result() {
                        Some(true) => match self.mutate(&row, "DLTSPLF") {
                            Ok(()) => {
                                self.modal = None;
                                self.advance();
                            }
                            Err(e) => self.fail(e),
                        },
                        Some(false) => {
                            self.pending.clear();
                            self.refresh();
                        }
                        None => self.modal = Some(Modal::Confirm(row, dialog)),
                    }
                }
                Modal::Detail(row, _) => match key.code {
                    KeyCode::F(5) => {
                        if let Err(e) = self.display(&row) {
                            self.fail(e)
                        }
                    }
                    KeyCode::F(12) => {
                        self.modal = None;
                        self.advance();
                    }
                    KeyCode::Esc | KeyCode::F(3) => {
                        self.pending.clear();
                        self.refresh();
                    }
                    KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
                    KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
                    _ => {}
                },
            }
            return ScreenResult::none();
        }
        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::Enter => {
                self.pending = self
                    .table
                    .take_options()
                    .into_iter()
                    .filter_map(|(i, o)| self.rows.get(i).cloned().map(|r| (r, o)))
                    .collect();
                self.advance();
            }
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(6) if self.queue_id.is_none() && !self.invalid_query => {
                self.input.value = self.queue.clone().unwrap_or_default();
                self.input.cursor = self.input.value.len();
                self.choosing = true;
            }
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => return ScreenResult::back(),
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            _ => {}
        }
        ScreenResult::none()
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Min(1),
                Constraint::Length(2),
                Constraint::Length(2),
            ])
            .split(area);
        classic::title(frame, parts[0], "WRKSPLF", "Authenticated Spool");
        classic::line(
            frame,
            parts[0],
            2,
            1,
            format!(
                "OUTQ: {}",
                self.queue.as_deref().unwrap_or("authorized files")
            ),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            parts[0],
            3,
            1,
            "2=Hold 3=Release 4=Cancel 5=Display 6=Copy to PF 7=Move 8=Retention",
            STYLE_NORMAL,
        );
        if self.choosing {
            self.input.active = true;
            self.input.render(frame, parts[1]);
        } else if let Some(modal) = &self.modal {
            match modal {
                Modal::Change(row, change, input) => {
                    let lines = Layout::vertical([
                        Constraint::Length(2),
                        Constraint::Length(2),
                        Constraint::Min(2),
                    ])
                    .split(parts[1]);
                    classic::line(
                        frame,
                        lines[0],
                        0,
                        1,
                        format!(
                            "SPLF {} {}   {}   {}",
                            row.number, row.name, row.queue, row.state
                        ),
                        STYLE_NORMAL,
                    );
                    input.render(frame, lines[1]);
                    frame.render_widget(
                        Paragraph::new(change.instruction())
                            .style(STYLE_NORMAL)
                            .wrap(Wrap { trim: false }),
                        lines[2],
                    );
                }
                Modal::Detail(row, text) => frame.render_widget(
                    Paragraph::new(format!(
                        "SPLF {} {} UID {} {}\nSession {} Job {}\nOUTQ {} {}\n\n{}",
                        row.number,
                        row.name,
                        row.uid,
                        row.user,
                        row.session,
                        row.job.map_or_else(|| "-".into(), |job| job.to_string()),
                        row.queue,
                        row.state,
                        text
                    ))
                    .style(STYLE_NORMAL)
                    .wrap(Wrap { trim: false })
                    .scroll((self.scroll, 0)),
                    parts[1],
                ),
                Modal::Confirm(_, dialog) => dialog.render(frame, area),
            }
        } else {
            self.table.render(frame, parts[1]);
        }
        frame.render_widget(
            Paragraph::new(self.status.clone())
                .style(STYLE_NORMAL)
                .wrap(Wrap { trim: false }),
            parts[2],
        );
        classic::line(
            frame,
            parts[3],
            0,
            1,
            if matches!(self.modal, Some(Modal::Change(..))) {
                "F1=Help F10=Apply F12=Cancel"
            } else if self.modal.is_some() {
                "F1=Help F5=Reload F12=Continue/cancel Esc=Cancel batch"
            } else if self.invalid_query || self.queue_id.is_some() {
                "F1=Help F3=Back F5=Refresh F12=Return"
            } else {
                "F1=Help F3=Back F5=Refresh F6=OUTQ filter"
            },
            STYLE_NORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, status};
    use super::*;
    use crossterm::event::KeyModifiers;
    #[test]
    fn job_spool_decoder_rejects_foreign_origin_and_missing_association() {
        let job = l400::service::JobView {
            number: 7,
            name: "BATCH".into(),
            user: "COMPILEUSER".into(),
            uid: 1001,
            state: l400::scheduler::JobState::Completed,
            queue: "QBATCH".into(),
            subsystem: "QBATCHSBS".into(),
            command: "CALL PGM(TEST)".into(),
            process_id: None,
            result: Some("Exit(0)".into()),
            observation: None,
            sample: None,
            execution_seconds: None,
            database_context: None,
            priority: None,
        };
        let id = "11111111111111111111111111111111";
        let mut response = rows(&[1]);
        response.tables[0].rows[0][4] = Some("7".into());
        assert!(
            job_spool_lines(&response, &job, Some(id)).unwrap()[0].contains("Spool 1 REPORT Ready")
        );
        assert!(job_spool_lines(&response, &job, None).is_err());
        for (column, value) in [
            (4, "8"),
            (5, "22222222222222222222222222222222"),
            (2, "65534"),
            (3, "NOBODY"),
        ] {
            let mut wrong = rows(&[1]);
            wrong.tables[0].rows[0][4] = Some("7".into());
            wrong.tables[0].rows[0][column] = Some(value.into());
            assert!(job_spool_lines(&wrong, &job, Some(id)).is_err());
        }
        assert!(
            job_spool_lines(&rows(&[]), &job, None).unwrap()[0].contains("No authorized spool")
        );
    }
    #[test]
    fn job_selector_is_preserved_on_refresh_and_foreign_job_purges_view() {
        let mut first = rows(&[1]);
        first.tables[0].rows[0][4] = Some("7".into());
        let mut wrong = rows(&[1]);
        wrong.tables[0].rows[0][4] = Some("8".into());
        let (_root, session, worker) = server(vec![first, wrong]);
        let mut screen = SpoolView::new(Some("WRKSPLF JOB(7)"), session);
        assert_eq!(screen.rows.len(), 1);
        screen.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(screen.rows.is_empty());
        assert!(screen.status.contains("another job"));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests.iter().all(|r| r.arguments == ["JOB(7)"]));
    }
    #[test]
    fn pinned_selector_cannot_drift_on_refresh_or_navigation() {
        let first = || {
            let mut response = rows(&[1]);
            response.tables[0].rows[0][4] = Some("7".into());
            response
        };
        let mut changed = first();
        changed.tables[0].rows[0][7] = Some("new-queue".into());
        let (_root, session, worker) = server(vec![first(), first(), changed]);
        let mut screen = SpoolView::new(
            Some("WRKSPLF OUTQ(QSYS/FIXOUTQ) OUTQID(fixed-queue-id) JOB(7/COMPILEUSER/BATCH)"),
            session,
        );
        assert_eq!(screen.rows.len(), 1);
        screen.handle_key(KeyCode::F(6).into());
        assert!(!screen.choosing);
        assert!(screen.current(&screen.rows[0], true).is_ok());
        screen.refresh();
        assert!(screen.rows.is_empty() && screen.status.contains("another queue"));
        let requests = worker.join().unwrap();
        assert!(requests.iter().all(|r| {
            r.arguments.iter().any(|v| v.contains("fixed-queue-id"))
                && r.arguments
                    .iter()
                    .any(|v| v == "JOB(000007/COMPILEUSER/BATCH)")
        }));
        assert!(requests[1].arguments.contains(&"SPLF(1)".into()));
        let mut invalid = SpoolView::new(Some("WRKSPLF OUTQID(bad)"), SessionContext::new(99));
        invalid.handle_key(KeyCode::F(6).into());
        assert!(invalid.invalid_query && !invalid.choosing);
    }
    fn rows(numbers: &[u64]) -> Response {
        Response {
            tables: vec![l400::service::ResultTable {
                columns: [
                    "NUMBER",
                    "NAME",
                    "UID",
                    "USER",
                    "JOB",
                    "SESSION_ID",
                    "OUTQ",
                    "QUEUE_ID",
                    "STATE",
                    "BYTES",
                    "SHA256",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                rows: numbers
                    .iter()
                    .map(|n| {
                        vec![
                            Some(n.to_string()),
                            Some("REPORT".into()),
                            Some("1001".into()),
                            Some("COMPILEUSER".into()),
                            None,
                            Some("11111111111111111111111111111111".into()),
                            Some("QSYS/FIXOUTQ".into()),
                            Some("fixed-queue-id".into()),
                            Some("Ready".into()),
                            Some("14".into()),
                            Some(l400::spool::digest(b"private report")),
                        ]
                    })
                    .collect(),
            }],
            ..status("CPF0000", "spool")
        }
    }
    fn content(n: u64) -> Response {
        Response {
            tables: vec![l400::service::ResultTable {
                columns: ["NUMBER", "CONTENT", "SHA256", "STATE"]
                    .into_iter()
                    .map(String::from)
                    .collect(),
                rows: vec![vec![
                    Some(n.to_string()),
                    Some("private report".into()),
                    Some(l400::spool::digest(b"private report")),
                    Some("Ready".into()),
                ]],
            }],
            ..status("CPF0000", "content")
        }
    }
    fn key(s: &mut SpoolView, k: KeyCode) {
        s.handle_key(KeyEvent::new(k, KeyModifiers::NONE));
    }
    fn rendered(s: &mut SpoolView, w: u16, h: u16) -> String {
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        t.draw(|f| s.render(f)).unwrap();
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    #[test]
    fn strict_spool_decoder_rejects_identity_aliases_and_bounds() {
        assert_eq!(Row::decode(&rows(&[1])).unwrap().len(), 1);
        assert!(Row::decode(&rows(&[1, 1])).is_err());
        for (index, value) in [
            (0, "0"),
            (5, "forged-session"),
            (7, ""),
            (8, "Cancelled"),
            (9, "65537"),
            (10, "fake-hash"),
        ] {
            let mut r = rows(&[1]);
            r.tables[0].rows[0][index] = Some(value.into());
            assert!(Row::decode(&r).is_err());
        }
        let mut r = rows(&[1]);
        r.tables[0].columns[1] = "NUMBER".into();
        assert!(Row::decode(&r).is_err());
    }
    #[test]
    fn copy_move_and_retention_require_review_and_fresh_file_identity() {
        for (opt, value, command, argument) in [
            ('6', "qgpl/copy", "CPYSPLF", "TOFILE('QGPL/COPY')"),
            ('7', "qgpl/other", "CHGSPLFA", "OUTQ('QGPL/OTHER')"),
            ('8', "14", "CHGSPLFA", "RTNDAYS(14)"),
        ] {
            let mut replies = vec![rows(&[1]), rows(&[1])];
            if opt == '8' {
                replies.push(status("CPF0000", "SPLF 1 has no retention deadline."));
            }
            replies.extend([rows(&[1]), status("CPF0000", "Confirmed"), rows(&[1])]);
            let (_root, session, worker) = server(replies);
            let mut screen = SpoolView::new(None, session);
            key(&mut screen, KeyCode::Char(opt));
            key(&mut screen, KeyCode::Enter);
            key(&mut screen, KeyCode::F(10));
            assert!(matches!(screen.modal, Some(Modal::Change(..))));
            for c in value.chars() {
                key(&mut screen, KeyCode::Char(c));
            }
            key(&mut screen, KeyCode::Enter);
            for (w, h) in [(80, 24), (132, 27)] {
                let text = rendered(&mut screen, w, h);
                assert!(
                    text.contains("F10=Apply") && text.contains(&value.to_ascii_uppercase()),
                    "{text}"
                );
            }
            key(&mut screen, KeyCode::F(10));
            let requests = worker.join().unwrap();
            let n = requests.len();
            if opt == '8' {
                assert_eq!(requests[2].command, "DSPSPLF");
                assert_eq!(requests[2].arguments, ["SPLF(1)", "DETAIL(*RETENTION)"]);
            }
            assert_eq!(requests[n - 3].command, "WRKSPLF");
            assert_eq!(requests[n - 2].command, command);
            assert_eq!(requests[n - 2].arguments, ["SPLF(1)", argument]);
            assert_eq!(requests[n - 1].command, "WRKSPLF");
        }
    }
    #[test]
    fn changing_output_while_copy_prompt_is_open_blocks_the_write() {
        let mut changed = rows(&[1]);
        changed.tables[0].rows[0][8] = Some("Delivered".into());
        let (_root, session, worker) = server(vec![rows(&[1]), rows(&[1]), changed]);
        let mut view = SpoolView::new(None, session);
        key(&mut view, KeyCode::Char('6'));
        key(&mut view, KeyCode::Enter);
        for c in "QGPL/DST".chars() {
            key(&mut view, KeyCode::Char(c));
        }
        key(&mut view, KeyCode::F(10));
        assert_eq!(view.cached_count(), 0);
        assert!(
            worker
                .join()
                .unwrap()
                .iter()
                .all(|request| request.command == "WRKSPLF")
        );
    }
    #[test]
    fn returning_to_idle_screen_revalidates_and_purges_revoked_rows() {
        let (_root, session, worker) = server(vec![rows(&[1]), status("CPF0001", "revoked")]);
        let mut s = SpoolView::new(None, session);
        assert_eq!(s.cached_count(), 1);
        s.activate();
        assert_eq!(s.cached_count(), 0);
        assert_eq!(worker.join().unwrap().len(), 2);
    }
    #[test]
    fn multirow_display_captures_numbers_and_fresh_queries_in_order() {
        let (_root, session, worker) = server(vec![
            rows(&[1, 2]),
            rows(&[1]),
            content(1),
            rows(&[2]),
            content(2),
            rows(&[1, 2]),
        ]);
        let mut s = SpoolView::new(None, session);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Down);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.visible_content(), Some("private report"));
        assert_eq!(s.pending.len(), 1);
        for (w, h) in [(80, 24), (132, 27)] {
            assert!(rendered(&mut s, w, h).contains("private report"));
        }
        key(&mut s, KeyCode::F(12));
        assert_eq!(s.pending.len(), 0);
        key(&mut s, KeyCode::F(12));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 6);
        assert_eq!(requests[2].command, "DSPSPLF");
        assert_eq!(requests[2].arguments, ["SPLF(1)"]);
        assert_eq!(requests[4].arguments, ["SPLF(2)"]);
    }
    #[test]
    fn revocation_purges_detail_pending_batch_and_rows_without_local_fallback() {
        let (_root, session, worker) = server(vec![
            rows(&[1, 2]),
            rows(&[1]),
            content(1),
            status("CPF0001", "revoked"),
        ]);
        let mut s = SpoolView::new(None, session);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Down);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Enter);
        assert!(s.visible_content().is_some());
        key(&mut s, KeyCode::F(5));
        assert_eq!(s.cached_count(), 0);
        assert!(s.visible_content().is_none());
        assert!(s.pending.is_empty());
        assert!(!rendered(&mut s, 80, 24).contains("private report"));
        assert_eq!(worker.join().unwrap().len(), 4);
    }
    #[test]
    fn cancel_confirmation_revalidates_state_and_never_deletes_changed_file() {
        let mut changed = rows(&[1]);
        changed.tables[0].rows[0][8] = Some("Delivered".into());
        let (_root, session, worker) = server(vec![rows(&[1]), rows(&[1]), changed]);
        let mut s = SpoolView::new(None, session);
        key(&mut s, KeyCode::Char('4'));
        key(&mut s, KeyCode::Enter);
        assert!(matches!(s.modal, Some(Modal::Confirm(..))));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.cached_count(), 0);
        assert!(
            worker
                .join()
                .unwrap()
                .iter()
                .all(|r| r.command != "DLTSPLF")
        );
    }
    #[test]
    fn checksum_mismatch_never_enters_visible_content_cache() {
        let mut wrong = content(1);
        wrong.tables[0].rows[0][1] = Some("foreign output".into());
        let (_root, session, worker) = server(vec![rows(&[1]), rows(&[1]), wrong]);
        let mut s = SpoolView::new(None, session);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.cached_count(), 0);
        assert!(s.visible_content().is_none());
        worker.join().unwrap();
    }
}
