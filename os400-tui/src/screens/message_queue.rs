//! Operator inquiry UI. Every operation uses the shared authenticated connection.
mod details;
use super::{Screen, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::help_bar::{HelpAction, HelpBar};
use crate::widgets::{ConfirmDialog, InputField, SubfileTable};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::Response;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Inquiry {
    number: u64,
    state: String,
    uid: u32,
    profile: String,
    job: String,
    text: String,
    reply: String,
    attended: bool,
    severity: u8,
}
impl Inquiry {
    fn same_origin(&self, other: &Self) -> bool {
        self.number == other.number
            && self.uid == other.uid
            && self.profile == other.profile
            && self.job == other.job
            && self.text == other.text
            && self.severity == other.severity
    }
    fn decode(response: &Response) -> Result<Vec<Self>, String> {
        let names = [
            "NUMBER",
            "STATE",
            "FROM_UID",
            "FROM_PROFILE",
            "FROM_JOB",
            "TEXT",
            "REPLY",
            "ATTENDED",
            "SEV",
        ];
        if !response.succeeded() || response.tables.len() != 1 {
            return Err("Invalid inquiry result".into());
        }
        let table = &response.tables[0];
        if table.columns.len() != names.len()
            || names
                .iter()
                .any(|name| table.columns.iter().filter(|c| c.as_str() == *name).count() != 1)
            || table.rows.len() > 64
        {
            return Err("Invalid inquiry columns or capacity".into());
        }
        let mut numbers = BTreeSet::new();
        table
            .rows
            .iter()
            .map(|row| {
                if row.len() != names.len() {
                    return Err("Invalid inquiry row".into());
                }
                let get = |name: &str| -> Result<String, String> {
                    row[table.columns.iter().position(|c| c == name).unwrap()]
                        .clone()
                        .ok_or_else(|| "Missing inquiry value".into())
                };
                let inquiry = Self {
                    number: get("NUMBER")?
                        .parse()
                        .map_err(|_| "Invalid inquiry number")?,
                    uid: get("FROM_UID")?
                        .parse()
                        .map_err(|_| "Invalid inquiry UID")?,
                    state: get("STATE")?,
                    profile: get("FROM_PROFILE")?,
                    job: get("FROM_JOB")?,
                    text: get("TEXT")?,
                    reply: get("REPLY")?,
                    severity: get("SEV")?.parse().map_err(|_| "Invalid severity")?,
                    attended: match get("ATTENDED")?.as_str() {
                        "YES" => true,
                        "NO" => false,
                        _ => return Err("Invalid attended state".into()),
                    },
                };
                if inquiry.severity > 99
                    || inquiry.number == 0
                    || !numbers.insert(inquiry.number)
                    || inquiry.profile.is_empty()
                    || inquiry.job.is_empty()
                    || !matches!(
                        inquiry.state.as_str(),
                        "PENDING" | "ANSWERED" | "INFO" | "DIAGNOSTIC"
                    )
                    || inquiry.text.len() > 4096
                    || inquiry.reply.len() > 2048
                    || inquiry.state == "PENDING" && inquiry.attended
                    || inquiry.state != "ANSWERED" && !inquiry.reply.is_empty()
                    || inquiry.state == "ANSWERED" && inquiry.reply.trim().is_empty()
                    || inquiry
                        .profile
                        .chars()
                        .chain(inquiry.job.chars())
                        .any(char::is_control)
                    || inquiry
                        .text
                        .chars()
                        .chain(inquiry.reply.chars())
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
                {
                    return Err("Invalid inquiry identity or state".into());
                }
                Ok(inquiry)
            })
            .collect()
    }
}

#[derive(Clone)]
enum Modal {
    Detail(Inquiry),
    Reply(Inquiry),
    Confirm(Inquiry, String, String, ConfirmDialog),
    ConfirmReceipt(Inquiry, String, ConfirmDialog),
    ConfirmRemoval(Inquiry, String, ConfirmDialog),
}

pub struct MessageQueue {
    session: SessionContext,
    queue: String,
    filter: Option<u64>,
    selection: l400::messaging::Selection,
    queue_input: InputField,
    reply_input: InputField,
    choosing_queue: bool,
    rows: Vec<Inquiry>,
    table: SubfileTable,
    queued: VecDeque<(Inquiry, String)>,
    modal: Option<Modal>,
    scroll: u16,
    status: String,
    decision_lines: Vec<String>,
    fresh: bool,
}
impl MessageQueue {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut screen = Self {
            session,
            queue: String::new(),
            filter: None,
            selection: l400::messaging::Selection::default(),
            queue_input: InputField::new("Queue", 511).uppercase(),
            reply_input: InputField::new("Reply", 2048),
            choosing_queue: true,
            rows: vec![],
            table: SubfileTable::new(
                vec!["Opt", "Number", "State", "Sev", "Sender", "Text"],
                vec![4, 10, 10, 4, 16, 76],
            ),
            queued: VecDeque::new(),
            modal: None,
            scroll: 0,
            status: "Specify one message queue.".into(),
            fresh: false,
            decision_lines: vec![],
        };
        if let Some(data) = data {
            match screen.configure(data) {
                Ok(()) => {
                    screen.choosing_queue = false;
                    screen.refresh();
                }
                Err(error) => screen.fail(error),
            }
        }
        screen
    }
    fn configure(&mut self, command: &str) -> Result<(), String> {
        let tokens = l400::cl::tokenize(command).map_err(|e| e.to_string())?;
        if tokens
            .first()
            .is_none_or(|c| !c.eq_ignore_ascii_case("DSPMSG"))
        {
            return Err("Use DSPMSG MSGQ(library/queue)".into());
        }
        l400::cl::validate_arguments(&tokens[1..]).map_err(|e| e.to_string())?;
        if tokens[1..]
            .iter()
            .any(|t| l400::cl::named_argument(t).ok().flatten().is_none())
        {
            return Err("Keyword parameters required".into());
        }
        let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).map_err(|e| e.to_string())?;
        if fields.keys().any(|k| {
            !matches!(
                k.as_str(),
                "MSGQ" | "MSGKEY" | "MSGTYPE" | "ATTENDED" | "SEV" | "STATUS"
            )
        }) {
            return Err("Unsupported DSPMSG parameter".into());
        }
        let selection = l400::messaging::Selection::parse(
            fields.get("MSGTYPE").map_or("*ALL", String::as_str),
            fields.get("ATTENDED").map_or("*ALL", String::as_str),
            fields.get("SEV").map_or("0", String::as_str),
        )
        .and_then(|s| s.with_reply_status(fields.get("STATUS").map_or("*ALL", String::as_str)))
        .map_err(|e| e.to_string())?;
        let queue = fields
            .get("MSGQ")
            .ok_or("MSGQ is required")?
            .trim()
            .to_ascii_uppercase();
        let (lib, object) = queue
            .split_once('/')
            .map(|(l, o)| (l.to_string(), o.to_string()))
            .unwrap_or_else(|| (self.session.snapshot().current_library, queue));
        l400::object::validate_object_name(&lib).map_err(|e| e.to_string())?;
        l400::object::validate_object_name(&object).map_err(|e| e.to_string())?;
        self.queue = format!("{lib}/{object}");
        self.filter = fields
            .get("MSGKEY")
            .map(|v| v.parse::<u64>().map_err(|_| "Invalid MSGKEY"))
            .transpose()?;
        if self.filter == Some(0) {
            return Err("Invalid MSGKEY".into());
        }
        self.selection = selection;
        Ok(())
    }
    fn read(&self, number: Option<u64>) -> Result<Vec<Inquiry>, String> {
        let mut args = vec![format!("MSGQ({})", l400::cl::quote_value(&self.queue))];
        if let Some(number) = number {
            args.push(format!("MSGKEY({number})"));
        }
        args.extend(self.selection.arguments());
        let rows = Inquiry::decode(&self.session.execute_runtime("DSPMSG", &args)?)?;
        if rows.iter().any(|row| {
            let kind = match row.state.as_str() {
                "PENDING" | "ANSWERED" => l400::messaging::Kind::Inquiry,
                "INFO" => l400::messaging::Kind::Informational,
                _ => l400::messaging::Kind::Diagnostic,
            };
            !self
                .selection
                .matches_fields(kind, row.attended, row.severity)
                || !self.selection.matches_reply(row.state == "ANSWERED")
                || number.is_some_and(|n| n != row.number)
        }) {
            return Err("Message result no longer matches selection; refresh before acting".into());
        }
        Ok(rows)
    }
    fn prompt(&mut self) -> ScreenResult {
        if self.table.has_options() {
            self.status = "Review or cancel row options before opening F4 parameters.".into();
            return ScreenResult::none();
        }
        let mut args = vec!["DSPMSG".to_string()];
        let queue = if self.choosing_queue {
            self.queue_input.value.trim()
        } else {
            self.queue.as_str()
        };
        if !queue.is_empty() {
            args.push(format!("MSGQ({})", l400::cl::quote_value(queue)));
        }
        if let Some(number) = self.filter {
            args.push(format!("MSGKEY({number})"));
        }
        args.extend(self.selection.arguments());
        ScreenResult::with_data(super::ScreenId::CommandPrompt, args.join(" "))
    }
    fn retention_prompt(&mut self) -> ScreenResult {
        if self.table.has_options() {
            self.status =
                "Review or cancel row options before opening retention parameters.".into();
            return ScreenResult::none();
        }
        let result = (|| {
            let response = self.session.execute_runtime(
                "DSPOBJD",
                &[format!("OBJ({})", l400::cl::quote_value(&self.queue))],
            )?;
            let table = response
                .tables
                .first()
                .ok_or("Missing queue identity result")?;
            if !response.succeeded()
                || response.tables.len() != 1
                || table.rows.len() != 1
                || table.columns.len() > 64
                || table.columns.iter().collect::<BTreeSet<_>>().len() != table.columns.len()
                || table.rows[0].len() != table.columns.len()
            {
                return Err("Invalid queue identity result".to_string());
            }
            let get = |key: &str| -> Result<&str, String> {
                let index = table
                    .columns
                    .iter()
                    .position(|name| name == key)
                    .ok_or("Missing queue identity column")?;
                table.rows[0][index]
                    .as_deref()
                    .ok_or_else(|| "Missing queue identity value".into())
            };
            let (library, object) = self
                .queue
                .split_once('/')
                .ok_or("Invalid queue specification")?;
            let id = get("ID")?;
            if get("LIBRARY")? != library
                || get("NAME")? != object
                || get("TYPE")? != "*MSGQ"
                || id.is_empty()
                || id.len() > 128
                || !id.bytes().all(|b| b.is_ascii_graphic())
            {
                return Err("Message queue identity changed or unavailable".into());
            }
            Ok(format!(
                "L400RTNMSG MSGQ({}) OP(*PLAN) OBJID({})",
                l400::cl::quote_value(&self.queue),
                l400::cl::quote_value(id)
            ))
        })();
        match result {
            Ok(command) => ScreenResult::with_data(super::ScreenId::CommandPrompt, command),
            Err(error) => {
                self.fail(error);
                ScreenResult::none()
            }
        }
    }
    fn fail(&mut self, error: impl Into<String>) {
        self.decision_lines.clear();
        self.fresh = false;
        self.status = error.into();
        self.session.set_last_message(self.status.clone());
        self.rows.clear();
        self.queued.clear();
        self.modal = None;
        self.reply_input.clear();
        self.sync();
    }
    fn sync(&mut self) {
        self.table.set_rows(
            self.rows
                .iter()
                .map(|r| {
                    vec![
                        String::new(),
                        r.number.to_string(),
                        if r.attended {
                            "ATTENDED".into()
                        } else {
                            r.state.clone()
                        },
                        r.severity.to_string(),
                        r.profile.clone(),
                        r.text.replace(['\n', '\t'], " "),
                    ]
                })
                .collect(),
        );
    }
    fn refresh(&mut self) {
        let selected = self
            .table
            .selected()
            .and_then(|i| self.rows.get(i))
            .map(|r| r.number);
        match self.read(self.filter) {
            Ok(rows) => {
                self.fresh = true;
                self.rows = rows;
                self.sync();
                if let Some(index) = self.rows.iter().position(|r| Some(r.number) == selected) {
                    self.table.select(index);
                }
                self.status = format!(
                    "{} messages loaded. 4=Admin delete 5=Display 6=Reply 7=Confirm receipt",
                    self.rows.len()
                );
            }
            Err(error) => self.fail(error),
        }
    }
    fn read_decisions(&mut self, selected: &Inquiry) {
        let result = self
            .session
            .execute_runtime(
                "L400DSPMDE",
                &[
                    format!("MSGQ({})", l400::cl::quote_value(&self.queue)),
                    format!("MSGKEY({})", selected.number),
                ],
            )
            .and_then(|response| details::decode(response, selected, &self.selection));
        match result {
            Ok((row, lines)) => {
                self.modal = Some(Modal::Detail(row));
                self.decision_lines = lines;
                self.scroll = 0;
            }
            Err(error) => self.fail(error),
        }
    }
    fn current(&self, selected: &Inquiry) -> Result<Inquiry, String> {
        let mut rows = self.read(Some(selected.number))?;
        if rows.len() != 1 || !selected.same_origin(&rows[0]) {
            return Err("Inquiry destination changed; batch stopped".into());
        }
        Ok(rows.remove(0))
    }
    fn advance(&mut self) {
        self.decision_lines.clear();
        if let Some((selected, option)) = self.queued.pop_front() {
            let result = self
                .current(&selected)
                .and_then(|row| match option.as_str() {
                    "4" if row.attended => {
                        let dialog = ConfirmDialog::new("Delete message history", format!("Queue {} number {}\nAdministratively remove message/reply content?\nThis cannot be undone here; confirmation alone keeps history.", self.queue, row.number));
                        Ok(Modal::ConfirmRemoval(row, token("remove"), dialog))
                    }
                    "4" => Err("Confirm receipt before administrative deletion".into()),
                    "5" => Ok(Modal::Detail(row)),
                    "6" if row.state == "PENDING" => Ok(Modal::Reply(row)),
                    "6" => Err("Only a pending inquiry accepts a reply; refresh before another action".into()),
                    "7" if row.state != "PENDING" && !row.attended => {
                        let dialog = ConfirmDialog::new("Confirm receipt", format!("Queue {} number {}\nMark attended and keep message/reply history?\nThis does not delete the message.", self.queue, row.number));
                        Ok(Modal::ConfirmReceipt(row, token("ack"), dialog))
                    }
                    "7" => Err("Reply to pending inquiries first; already attended messages keep their history".into()),
                    _ => Err(format!("Unsupported inquiry option {option}")),
                });
            match result {
                Ok(modal) => {
                    self.modal = Some(modal);
                    self.scroll = 0;
                    self.reply_input.clear();
                }
                Err(error) => self.fail(error),
            }
        } else {
            self.modal = None;
            self.refresh();
        }
    }
    fn cancel(&mut self) {
        self.decision_lines.clear();
        self.queued.clear();
        self.modal = None;
        self.reply_input.clear();
        self.status =
            "Message actions cancelled; no reply sent; no confirmation sent; no deletion sent."
                .into();
    }
    fn confirm_receipt(&mut self, selected: Inquiry, token: String) {
        self.confirm_action(selected, token, false);
    }
    fn confirm_removal(&mut self, selected: Inquiry, token: String) {
        self.confirm_action(selected, token, true);
    }
    fn confirm_action(&mut self, selected: Inquiry, token: String, removal: bool) {
        let action = if removal { "Removal" } else { "Receipt" };
        let result = (|| {
            let current = self.current(&selected)?;
            if current.state == "PENDING" || current.attended != removal {
                return Err("Message cannot be confirmed; refresh before another action".into());
            }
            let response = self
                .session
                .execute_runtime(
                    if removal { "L400DLTMSG" } else { "L400ACKMSG" },
                    &[
                        format!("MSGQ({})", l400::cl::quote_value(&self.queue)),
                        format!("MSGKEY({})", selected.number),
                        format!("KEY({})", l400::cl::quote_value(&token)),
                    ],
                )
                .map_err(|e| format!("{action} not confirmed; no automatic retry. {e}"))?;
            if response.tables.len() != 1
                || response.tables[0].columns != ["NUMBER", "STATE"]
                || response.tables[0].rows
                    != [vec![
                        Some(selected.number.to_string()),
                        Some(if removal { "REMOVED" } else { "ATTENDED" }.into()),
                    ]]
            {
                return Err(format!(
                    "{action} result uncertain; refresh history before retrying"
                ));
            }
            Ok::<(), String>(())
        })();
        match result {
            Ok(()) => {
                self.modal = None;
                if removal && self.filter == Some(selected.number) {
                    self.filter = None;
                }
                self.advance();
                if self.fresh {
                    self.status = if removal {
                        "Message/reply history removed; original decisions remain recorded."
                    } else {
                        "Receipt confirmed; message and reply history preserved."
                    }
                    .into();
                }
            }
            Err(error) => self.fail(error),
        }
    }
    fn confirm_reply(&mut self, selected: Inquiry, text: String, token: String) {
        let result = (|| {
            if self.current(&selected)?.state != "PENDING" {
                return Err("Inquiry already answered; no reply sent".into());
            }
            let response = self
                .session
                .execute_runtime(
                    "SNDRPY",
                    &[
                        format!("MSGQ({})", l400::cl::quote_value(&self.queue)),
                        format!("MSGKEY({})", selected.number),
                        format!("RPY({})", l400::cl::quote_value(&text)),
                        format!("KEY({})", l400::cl::quote_value(&token)),
                    ],
                )
                .map_err(|error| format!("Reply not confirmed; no automatic retry. {error}"))?;
            let table = response
                .tables
                .first()
                .ok_or("Reply result uncertain: missing acknowledgement")?;
            if response.tables.len() != 1
                || table.columns != ["NUMBER", "STATE"]
                || table.rows
                    != [vec![
                        Some(selected.number.to_string()),
                        Some("ANSWERED".into()),
                    ]]
            {
                return Err(
                    "Reply result uncertain: invalid acknowledgement; no automatic retry".into(),
                );
            }
            Ok::<(), String>(())
        })();
        match result {
            Ok(()) => {
                self.modal = None;
                self.reply_input.clear();
                self.advance();
            }
            Err(error) => self.fail(error),
        }
    }
}
fn token(action: &str) -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    format!(
        "ui-{}-{}-{}-{}",
        action,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}
fn input(field: &mut InputField, code: KeyCode) {
    match code {
        KeyCode::Char(c) if !c.is_control() => field.insert_char(c),
        KeyCode::Backspace => field.delete_back(),
        KeyCode::Delete => field.delete_forward(),
        KeyCode::Left => field.move_left(),
        KeyCode::Right => field.move_right(),
        KeyCode::Home => field.move_home(),
        KeyCode::End => field.move_end(),
        _ => (),
    }
}
fn render_input(field: &InputField, frame: &mut Frame, area: ratatui::layout::Rect) {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let label_width = field.label.width() + 3;
    if area.height == 0 || usize::from(area.width) <= label_width {
        return;
    }
    let available = usize::from(area.width) - label_width - 1;
    let mut width = field.value[..field.cursor].width();
    let mut start = 0;
    for (index, character) in field.value[..field.cursor].char_indices() {
        if width <= available {
            break;
        }
        width = width.saturating_sub(character.width().unwrap_or(0));
        start = index + character.len_utf8();
    }
    let mut view = field.clone();
    view.value = field.value[start..].into();
    view.cursor = field.cursor - start;
    view.width = area.width;
    view.render(frame, area);
    if field.active {
        frame.set_cursor_position((area.x + (label_width + width) as u16, area.y));
    }
}
impl Screen for MessageQueue {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (!self.choosing_queue && self.modal.is_none()).then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        let mode = match &self.modal {
            Some(Modal::ConfirmRemoval(..)) => {
                "Administrative deletion removes content only after attendance and when no live wait needs delivery. It is irreversible here; confirming receipt keeps history. Enter submits once, F12 cancels."
            }
            Some(Modal::ConfirmReceipt(..)) => {
                "Confirm receipt marks this message attended and keeps its history. Pending inquiries need a reply first. This is separate from administrative deletion."
            }
            Some(Modal::Confirm(..)) => {
                "Enter sends this exact reply after revalidating the inquiry. F12 cancels the entire batch."
            }
            Some(Modal::Reply(_)) => {
                "Type a nonempty UTF-8 reply (maximum 2048 bytes); Enter reviews it, F12 cancels the batch."
            }
            Some(Modal::Detail(_)) => {
                "Page Up/Down scrolls text. F5 reloads and clears captured detail. F8 reads stored source and send/reply/receipt actors with current queue Read authority. This is current-message data, not a history or event log. F12 continues, Esc cancels the batch."
            }
            None if self.choosing_queue => {
                "Enter chooses the explicit queue. F4 opens shared parameters with the queue text already entered; no default destination. F12 returns without reading a queue."
            }
            None => {
                "4=Admin delete history, 5=Display, 6=Reply, 7=Confirm receipt (keep history). Enter processes options in row order. F4 edits queue/number/selection after row options are cleared. F5 preserves type/attendance/minimum severity and reloads with current authority."
            }
        };
        let mut help=vec![mode.into(), "Read, reply and receipt-confirmation authorities are separate; the service revalidates each. No local fallback or automatic retry after transport failure.".into(), "A new authenticated session may inspect a persisted answer after restart; this UI does not adopt or resume the sender job.".into()];
        if !self.choosing_queue && self.modal.is_none() && !self.table.has_options() {
            help.insert(1,"F6 opens retention review for the ENTIRE queue; displayed filters and MSGKEY do not restrict its scope. Choose KEEP and optional ACK-time cutoff explicitly. Opening parameters seeds PLAN only; application still requires the service's exact hash/key/confirmation. Read access does not grant retention Admin authority.".into());
        }
        help
    }
    fn activate(&mut self) -> ScreenResult {
        if !self.choosing_queue && self.modal.is_none() && !self.table.has_options() {
            self.refresh();
        }
        ScreenResult::none()
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.choosing_queue {
            match key.code {
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return ScreenResult::back(),
                KeyCode::F(4) => return self.prompt(),
                KeyCode::Enter => {
                    let cmd = format!(
                        "DSPMSG MSGQ({})",
                        l400::cl::quote_value(&self.queue_input.value)
                    );
                    match self.configure(&cmd) {
                        Ok(()) => {
                            self.choosing_queue = false;
                            self.refresh();
                        }
                        Err(e) => self.fail(e),
                    }
                }
                code => input(&mut self.queue_input, code),
            }
            return ScreenResult::none();
        }
        if let Some(modal) = self.modal.clone() {
            match modal {
                Modal::ConfirmRemoval(row, token, mut dialog) => {
                    dialog.handle_key(key);
                    match dialog.result() {
                        Some(true) => self.confirm_removal(row, token),
                        Some(false) => self.cancel(),
                        None => self.modal = Some(Modal::ConfirmRemoval(row, token, dialog)),
                    }
                }
                Modal::ConfirmReceipt(row, token, mut dialog) => {
                    dialog.handle_key(key);
                    match dialog.result() {
                        Some(true) => self.confirm_receipt(row, token),
                        Some(false) => self.cancel(),
                        None => self.modal = Some(Modal::ConfirmReceipt(row, token, dialog)),
                    }
                }
                Modal::Confirm(row, text, token, mut dialog) => {
                    dialog.handle_key(key);
                    match dialog.result() {
                        Some(true) => self.confirm_reply(row, text, token),
                        Some(false) => self.cancel(),
                        None => self.modal = Some(Modal::Confirm(row, text, token, dialog)),
                    }
                }
                Modal::Reply(row) => match key.code {
                    KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => self.cancel(),
                    KeyCode::Enter => {
                        let text = self.reply_input.value.clone();
                        if text.trim().is_empty() || text.len() > 2048 {
                            self.status =
                                "Reply must contain 1..2048 UTF-8 bytes; no truncation.".into();
                        } else {
                            let dialog = ConfirmDialog::new(
                                "Confirm inquiry reply",
                                format!(
                                    "Queue {} number {}\nSend the reviewed reply ({} bytes)?",
                                    self.queue,
                                    row.number,
                                    text.len()
                                ),
                            );
                            self.modal = Some(Modal::Confirm(row, text, token("reply"), dialog));
                        }
                    }
                    KeyCode::F(5) => match self.current(&row) {
                        Ok(current) if current.state == "PENDING" => {
                            self.modal = Some(Modal::Reply(current))
                        }
                        Ok(_) => self.fail("Inquiry already answered; batch stopped"),
                        Err(error) => self.fail(error),
                    },
                    KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
                    KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
                    code => input(&mut self.reply_input, code),
                },
                Modal::Detail(row) => match key.code {
                    KeyCode::F(12) => {
                        self.modal = None;
                        self.advance();
                    }
                    KeyCode::Esc | KeyCode::F(3) => self.cancel(),
                    KeyCode::F(8) => self.read_decisions(&row),
                    KeyCode::F(5) => match self.current(&row) {
                        Ok(row) => {
                            self.decision_lines.clear();
                            self.scroll = 0;
                            self.modal = Some(Modal::Detail(row));
                        }
                        Err(e) => self.fail(e),
                    },
                    KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
                    KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
                    _ => (),
                },
            }
            return ScreenResult::none();
        }
        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::Enter => {
                self.queued = self
                    .table
                    .take_options()
                    .into_iter()
                    .filter_map(|(i, o)| self.rows.get(i).cloned().map(|r| (r, o)))
                    .collect();
                self.advance();
            }
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return ScreenResult::back(),
            KeyCode::F(4) => return self.prompt(),
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(6) => return self.retention_prompt(),
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            _ => (),
        }
        ScreenResult::none()
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(6),
                Constraint::Min(1),
                Constraint::Length(1),
                Constraint::Length(2),
            ])
            .split(area);
        classic::title(frame, parts[0], "DSPMSG", "Message queue");
        classic::line(
            frame,
            parts[0],
            2,
            1,
            format!("Queue: {}", self.queue),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            parts[0],
            3,
            1,
            self.selection.summary(),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            parts[0],
            4,
            1,
            "4=Admin delete  5=Display  6=Reply  7=Confirm receipt",
            STYLE_NORMAL,
        );
        if self.choosing_queue {
            self.queue_input.active = true;
            render_input(&self.queue_input, frame, parts[1]);
        } else if let Some(modal) = &self.modal {
            let row = match modal {
                Modal::Detail(r)
                | Modal::Reply(r)
                | Modal::Confirm(r, ..)
                | Modal::ConfirmReceipt(r, ..)
                | Modal::ConfirmRemoval(r, ..) => r,
            };
            let mut text = format!(
                "Number: {}   {}   Sender: {} UID {}\nAttended: {}   Source job: {}   Severity: {}\n\n{}\n\nReply: {}",
                row.number,
                row.state,
                row.profile,
                row.uid,
                if row.attended { "YES" } else { "NO" },
                row.job,
                row.severity,
                row.text,
                row.reply
            );
            if matches!(modal, Modal::Detail(_)) && !self.decision_lines.is_empty() {
                text.push_str("\n\n");
                text.push_str(&self.decision_lines.join("\n"));
            }
            match modal {
                Modal::Reply(_) => text.push_str(&format!(
                    "\n\nPrepared reply ({} bytes):\n{}",
                    self.reply_input.value.len(),
                    self.reply_input.value
                )),
                Modal::Confirm(_, reply, ..) => text.push_str(&format!(
                    "\n\nPrepared reply ({} bytes):\n{}",
                    reply.len(),
                    reply
                )),
                _ => (),
            }
            frame.render_widget(
                Paragraph::new(text)
                    .style(STYLE_NORMAL)
                    .wrap(Wrap { trim: false })
                    .scroll((self.scroll, 0)),
                parts[1],
            );
            if matches!(modal, Modal::Reply(_)) {
                let mut rect = parts[1];
                rect.y += rect.height.saturating_sub(1);
                rect.height = rect.height.min(1);
                self.reply_input.active = true;
                render_input(&self.reply_input, frame, rect);
            }
            if let Modal::Confirm(_, _, _, dialog)
            | Modal::ConfirmReceipt(_, _, dialog)
            | Modal::ConfirmRemoval(_, _, dialog) = modal
            {
                dialog.render(frame, area);
            }
        } else {
            self.table.render(frame, parts[1]);
        }
        frame.render_widget(
            Paragraph::new(self.status.clone()).style(STYLE_NORMAL),
            parts[2],
        );
        let actions = match &self.modal {
            Some(Modal::ConfirmRemoval(..)) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Delete history"),
                HelpAction::new("F12", "Cancel batch"),
            ],
            Some(Modal::ConfirmReceipt(..)) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Confirm receipt"),
                HelpAction::new("F12", "Cancel batch"),
            ],
            Some(Modal::Confirm(..)) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Confirm reply"),
                HelpAction::new("F12", "Cancel batch"),
            ],
            Some(Modal::Reply(_)) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Review"),
                HelpAction::new("F5", "Revalidate"),
                HelpAction::new("PgUp/Dn", "Scroll"),
                HelpAction::new("F12", "Cancel batch"),
            ],
            Some(Modal::Detail(_)) => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F8", "Decisions"),
                HelpAction::new("F5", "Reload"),
                HelpAction::new("PgUp/Dn", "Scroll"),
                HelpAction::new("F12", "Continue"),
                HelpAction::new("Esc", "Cancel batch"),
            ],
            None if self.choosing_queue => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F4", "Parameters"),
                HelpAction::new("F12", "Cancel"),
            ],
            None if self.table.has_options() => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Review options"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F12", "Cancel"),
            ],
            None => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F4", "Parameters"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F6", "Retention"),
                HelpAction::new("F12", "Cancel"),
            ],
        };
        HelpBar::new().actions(actions).render(frame, parts[3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::job_test_support::{server, server_with_optional_response, status};
    use l400::service::{PROTOCOL_VERSION, ResultTable};
    use ratatui::{Terminal, backend::TestBackend};
    fn retention_catalog() -> Response {
        Response {
            tables: vec![ResultTable {
                columns: ["LIBRARY", "NAME", "TYPE", "ID"].map(String::from).to_vec(),
                rows: vec![
                    vec!["QSYS", "FIXMSG", "*MSGQ", "reviewed-queue-id"]
                        .into_iter()
                        .map(|s| Some(s.into()))
                        .collect(),
                ],
            }],
            ..status("CPF0000", "catalog")
        }
    }
    #[test]
    fn retention_prompt_exports_current_identity_without_inventing_policy_or_filter_scope() {
        let mut message = row(1);
        message.state = "INFO".into();
        message.severity = 40;
        let (_root, session, worker) = server(vec![rows(&[message]), retention_catalog()]);
        let mut screen = MessageQueue::new(
            Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY(1) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)"),
            session,
        );
        let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(6)));
        assert_eq!(prompt.next, Some(super::super::ScreenId::CommandPrompt));
        let tokens = l400::cl::tokenize(&prompt.data.unwrap()).unwrap();
        assert_eq!(tokens[0], "L400RTNMSG");
        let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap();
        assert_eq!(fields.len(), 3);
        for (key, value) in [
            ("MSGQ", "QSYS/FIXMSG"),
            ("OP", "*PLAN"),
            ("OBJID", "reviewed-queue-id"),
        ] {
            assert_eq!(fields[key], value);
        }
        assert!(screen.contextual_help().join(" ").contains("ENTIRE queue"));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].command, "DSPOBJD");
        assert_eq!(
            l400::cl::parse_fields(&requests[1].arguments.join(" ")).unwrap()["OBJ"],
            "QSYS/FIXMSG"
        );
    }
    #[test]
    fn retention_prompt_rejects_denied_or_ambiguous_catalog_and_purges_prepared_data() {
        for mutation in 0..15 {
            let mut bad = retention_catalog();
            match mutation {
                0 => bad.code = "CPF0001".into(),
                1 => bad.tables[0].rows.clear(),
                2 => {
                    let row = bad.tables[0].rows[0].clone();
                    bad.tables[0].rows.push(row);
                }
                3 => bad.tables[0].rows[0][0] = Some("OTHER".into()),
                4 => bad.tables[0].rows[0][1] = Some("OTHER".into()),
                5 => bad.tables[0].rows[0][2] = Some("*FILE".into()),
                6 => bad.tables[0].rows[0][3] = None,
                7 => bad.tables[0].rows[0][3] = Some(String::new()),
                8 => bad.tables[0].rows[0][3] = Some("x".repeat(129)),
                9 => bad.tables[0].rows[0][3] = Some("id\ncontrol".into()),
                10 => bad.tables[0].rows[0][3] = Some("índice".into()),
                11 => {
                    bad.tables[0].columns.push("ID".into());
                    bad.tables[0].rows[0].push(Some("different".into()));
                }
                12 => bad.tables[0].columns[3] = "UNKNOWN".into(),
                13 => {
                    bad.tables[0].rows[0].pop();
                }
                _ => bad.tables.clear(),
            }
            let (_root, session, worker) = server(vec![rows(&[row(1)]), bad]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(6)));
            assert!(
                prompt.next.is_none()
                    && screen.rows.is_empty()
                    && screen.modal.is_none()
                    && screen.queued.is_empty(),
                "{mutation}"
            );
            assert!(
                worker
                    .join()
                    .unwrap()
                    .iter()
                    .all(|r| matches!(r.command.as_str(), "DSPMSG" | "DSPOBJD"))
            );
        }
    }
    #[test]
    fn retention_prompt_help_and_entry_keys_respect_current_operator_context() {
        let mut screen = MessageQueue::new(None, SessionContext::new(92));
        assert!(screen.contextual_help()[0].contains("explicit queue"));
        assert!(!screen.contextual_help().join(" ").contains("F6"));
        assert!(
            screen
                .handle_key(KeyEvent::from(KeyCode::F(6)))
                .next
                .is_none()
        );
        assert!(!rendered(&mut screen, 80, 24).contains("Retention"));
    }
    #[test]
    fn operator_prompt_preserves_exact_queue_key_and_selection_without_reading_again() {
        let mut message = row(1);
        message.state = "INFO".into();
        message.severity = 40;
        let (_root, session, worker) = server(vec![rows(&[message])]);
        let mut screen = MessageQueue::new(
            Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY(1) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)"),
            session,
        );
        let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(prompt.next, Some(super::super::ScreenId::CommandPrompt));
        let data = prompt.data.unwrap();
        let tokens = l400::cl::tokenize(&data).unwrap();
        let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap();
        assert_eq!(fields.len(), 5);
        for (key, value) in [
            ("MSGQ", "QSYS/FIXMSG"),
            ("MSGKEY", "1"),
            ("MSGTYPE", "*INFO"),
            ("ATTENDED", "*NO"),
            ("SEV", "40"),
        ] {
            assert_eq!(fields[key], value);
        }
        assert!(screen.rows.len() == 1 && screen.modal.is_none());
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn operator_prompt_entry_preserves_partial_input_without_an_implicit_destination() {
        let mut screen = MessageQueue::new(None, SessionContext::new(91));
        let empty = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(empty.data.as_deref(), Some("DSPMSG"));
        screen.queue_input.value = "QGPL/PARTIAL".into();
        let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        let tokens = l400::cl::tokenize(&prompt.data.unwrap()).unwrap();
        assert_eq!(
            l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap()["MSGQ"],
            "QGPL/PARTIAL"
        );
        assert!(screen.choosing_queue && screen.rows.is_empty());
        let help = rendered(&mut screen, 80, 24);
        assert!(help.contains("Parameters") && !help.contains("Refresh"));
    }
    #[test]
    fn operator_prompt_blocks_pending_options_and_does_not_leave_an_active_modal() {
        let message = row(1);
        let (_root, session, worker) = server(vec![
            rows(std::slice::from_ref(&message)),
            rows(std::slice::from_ref(&message)),
            rows(&[message]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        key(&mut screen, KeyCode::Char('5'));
        assert!(!rendered(&mut screen, 132, 27).contains("Parameters"));
        assert!(
            screen
                .handle_key(KeyEvent::from(KeyCode::F(4)))
                .next
                .is_none()
        );
        assert!(
            screen
                .handle_key(KeyEvent::from(KeyCode::F(6)))
                .next
                .is_none()
        );
        assert!(screen.status.contains("row options") && screen.table.has_options());
        key(&mut screen, KeyCode::Enter);
        assert!(matches!(screen.modal, Some(Modal::Detail(_))));
        assert!(
            screen
                .handle_key(KeyEvent::from(KeyCode::F(4)))
                .next
                .is_none()
        );
        assert!(
            screen
                .handle_key(KeyEvent::from(KeyCode::F(6)))
                .next
                .is_none()
        );
        assert!(matches!(screen.modal, Some(Modal::Detail(_))));
        key(&mut screen, KeyCode::F(12));
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::F(4))).next,
            Some(super::super::ScreenId::CommandPrompt)
        );
        assert_eq!(worker.join().unwrap().len(), 3);
    }
    #[test]
    fn selection_survives_refresh_detail_and_filters_are_not_sent_to_effects() {
        let mut message = row(1);
        message.state = "INFO".into();
        message.severity = 40;
        let mut receipt = ack(1);
        receipt.tables[0].rows[0][1] = Some("ATTENDED".into());
        let (_root, session, worker) = server(vec![
            rows(&[message.clone()]),
            rows(&[message.clone()]),
            rows(&[message.clone()]),
            rows(&[message]),
            receipt,
            rows(&[]),
        ]);
        let mut screen = MessageQueue::new(
            Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)"),
            session,
        );
        key(&mut screen, KeyCode::F(5));
        for (width, height) in [(80, 24), (132, 27)] {
            let view = rendered(&mut screen, width, height);
            assert!(
                view.contains("MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)"),
                "{view}"
            );
        }
        select(&mut screen, '7');
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty() && screen.modal.is_none());
        let requests = worker.join().unwrap();
        for request in requests.iter().filter(|r| r.command == "DSPMSG") {
            let args = l400::cl::parse_fields(&request.arguments.join(" ")).unwrap();
            assert_eq!(args["MSGTYPE"], "*INFO");
            assert_eq!(args["ATTENDED"], "*NO");
            assert_eq!(args["SEV"], "40");
        }
        let effect = requests.iter().find(|r| r.command == "L400ACKMSG").unwrap();
        assert_eq!(
            l400::cl::parse_fields(&effect.arguments.join(" "))
                .unwrap()
                .len(),
            3
        );
    }
    #[test]
    fn selection_mismatch_or_concurrent_attendance_stops_prepared_action() {
        for concurrent in [false, true] {
            let mut original = row(1);
            original.state = "INFO".into();
            original.severity = 50;
            let mut changed = original.clone();
            if concurrent {
                changed.attended = true;
            } else {
                changed.severity = 49;
            }
            let (_root, session, worker) = server(vec![rows(&[original]), rows(&[changed])]);
            let mut screen = MessageQueue::new(
                Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGTYPE(*INFO) ATTENDED(*NO) SEV(50)"),
                session,
            );
            select(&mut screen, '7');
            assert!(screen.rows.is_empty() && screen.modal.is_none());
            assert!(screen.status.contains("selection"));
            assert!(worker.join().unwrap().iter().all(|r| r.command == "DSPMSG"));
        }
    }
    #[test]
    fn admin_delete_reviews_content_loss_and_sends_once_then_clears_deleted_filter() {
        let mut message = row(1);
        message.state = "INFO".into();
        message.attended = true;
        let mut removal = ack(1);
        removal.tables[0].rows[0][1] = Some("REMOVED".into());
        let (_root, session, worker) = server(vec![
            rows(&[message.clone()]),
            rows(&[message.clone()]),
            rows(&[message]),
            removal,
            rows(&[]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY(1)"), session);
        select(&mut screen, '4');
        assert!(matches!(screen.modal, Some(Modal::ConfirmRemoval(..))));
        for (width, height) in [(80, 24), (132, 27)] {
            let display = rendered(&mut screen, width, height);
            assert!(display.contains("Delete message history"));
            assert!(display.contains("cannot be undone"));
        }
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty() && screen.modal.is_none());
        assert!(screen.filter.is_none());
        assert!(screen.status.contains("history removed"));
        let requests = worker.join().unwrap();
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.command == "L400DLTMSG")
                .count(),
            1
        );
        assert!(
            l400::cl::parse_fields(&requests[3].arguments.join(" ")).unwrap()["KEY"]
                .starts_with("ui-remove-")
        );
        assert!(
            !requests[4]
                .arguments
                .iter()
                .any(|a| a.starts_with("MSGKEY"))
        );
    }
    #[test]
    fn unattended_and_cancelled_admin_delete_never_submit() {
        for attended in [false, true] {
            let mut message = row(1);
            message.state = "INFO".into();
            message.attended = attended;
            let (_root, session, worker) = server(vec![rows(&[message.clone()]), rows(&[message])]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '4');
            if attended {
                key(&mut screen, KeyCode::F(12));
                assert!(screen.status.contains("no deletion sent"));
            } else {
                assert!(screen.status.contains("Confirm receipt before"));
            }
            assert!(screen.modal.is_none());
            assert!(
                worker
                    .join()
                    .unwrap()
                    .iter()
                    .all(|r| r.command != "L400DLTMSG")
            );
        }
    }
    #[test]
    fn denied_or_uncertain_admin_delete_drops_payload_and_never_retries() {
        for response in [Some(status("CPF0001", "admin revoked")), None] {
            let mut message = row(1);
            message.state = "INFO".into();
            message.attended = true;
            let (_root, session, worker) = server_with_optional_response(vec![
                Some(rows(&[message.clone()])),
                Some(rows(&[message.clone()])),
                Some(rows(&[message])),
                response,
            ]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '4');
            key(&mut screen, KeyCode::Enter);
            assert!(screen.rows.is_empty() && screen.modal.is_none() && screen.queued.is_empty());
            assert!(screen.status.contains("no automatic retry"));
            assert!(!rendered(&mut screen, 132, 27).contains("Inquiry 1"));
            assert_eq!(
                worker
                    .join()
                    .unwrap()
                    .iter()
                    .filter(|r| r.command == "L400DLTMSG")
                    .count(),
                1
            );
        }
    }
    #[test]
    fn administrative_delete_revalidates_attendance_before_send() {
        let mut original = row(1);
        original.state = "INFO".into();
        original.attended = true;
        let mut changed = original.clone();
        changed.attended = false;
        let (_root, session, worker) = server(vec![
            rows(&[original.clone()]),
            rows(&[original]),
            rows(&[changed]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '4');
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty());
        assert!(
            worker
                .join()
                .unwrap()
                .iter()
                .all(|r| r.command != "L400DLTMSG")
        );
    }
    #[test]
    fn failed_refresh_after_delete_is_reported_instead_of_success() {
        let mut message = row(1);
        message.state = "INFO".into();
        message.attended = true;
        let mut removal = ack(1);
        removal.tables[0].rows[0][1] = Some("REMOVED".into());
        let (_root, session, worker) = server(vec![
            rows(&[message.clone()]),
            rows(&[message.clone()]),
            rows(&[message]),
            removal,
            status("CPF0001", "read revoked"),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '4');
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty());
        assert!(screen.status.contains("read revoked"));
        assert!(!screen.status.contains("history removed"));
        worker.join().unwrap();
    }
    #[test]
    fn receipt_action_reviews_then_confirms_once_and_keeps_history_at_both_widths() {
        let mut info = row(1);
        info.state = "INFO".into();
        let mut attended = info.clone();
        attended.attended = true;
        let mut confirmation = ack(1);
        confirmation.tables[0].rows[0][1] = Some("ATTENDED".into());
        let (_root, session, worker) = server(vec![
            rows(&[info.clone()]),
            rows(&[info.clone()]),
            rows(&[info]),
            confirmation,
            rows(&[attended]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '7');
        assert!(matches!(screen.modal, Some(Modal::ConfirmReceipt(..))));
        for (width, height) in [(80, 24), (132, 27)] {
            let display = rendered(&mut screen, width, height);
            assert!(display.contains("Confirm receipt"));
            assert!(display.contains("does not delete"));
        }
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows[0].attended);
        assert_eq!(screen.rows[0].text, "Inquiry 1");
        assert!(screen.status.contains("history preserved"));
        let requests = worker.join().unwrap();
        assert_eq!(
            requests
                .iter()
                .filter(|r| r.command == "L400ACKMSG")
                .count(),
            1
        );
        let fields = l400::cl::parse_fields(&requests[3].arguments.join(" ")).unwrap();
        assert!(fields["KEY"].starts_with("ui-ack-"));
        assert_eq!(fields.len(), 3);
        assert!(!fields.contains_key("USER"));
    }
    #[test]
    fn pending_and_cancelled_receipt_actions_never_send_a_command() {
        for pending in [true, false] {
            let mut message = row(1);
            if !pending {
                message.state = "INFO".into();
            }
            let (_root, session, worker) = server(vec![rows(&[message.clone()]), rows(&[message])]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '7');
            if pending {
                assert!(screen.modal.is_none());
                assert!(screen.status.contains("pending inquiries"));
            } else {
                key(&mut screen, KeyCode::F(12));
                assert!(screen.status.contains("no confirmation sent"));
            }
            assert!(
                worker
                    .join()
                    .unwrap()
                    .iter()
                    .all(|r| r.command != "L400ACKMSG")
            );
        }
    }
    #[test]
    fn revoked_or_uncertain_receipt_clears_details_without_retrying() {
        for response in [Some(status("CPF0001", "confirm revoked")), None] {
            let mut info = row(1);
            info.state = "INFO".into();
            let responses = vec![
                Some(rows(&[info.clone()])),
                Some(rows(&[info.clone()])),
                Some(rows(&[info])),
                response,
            ];
            let (_root, session, worker) = server_with_optional_response(responses);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '7');
            key(&mut screen, KeyCode::Enter);
            assert!(screen.rows.is_empty() && screen.modal.is_none() && screen.queued.is_empty());
            assert!(screen.status.contains("no automatic retry"));
            assert!(!rendered(&mut screen, 80, 24).contains("Inquiry 1"));
            assert_eq!(
                worker
                    .join()
                    .unwrap()
                    .iter()
                    .filter(|r| r.command == "L400ACKMSG")
                    .count(),
                1
            );
        }
    }
    #[test]
    fn post_confirmation_refresh_failure_is_not_hidden_by_success_status() {
        let mut info = row(1);
        info.state = "INFO".into();
        let mut confirmation = ack(1);
        confirmation.tables[0].rows[0][1] = Some("ATTENDED".into());
        let (_root, session, worker) = server(vec![
            rows(&[info.clone()]),
            rows(&[info.clone()]),
            rows(&[info]),
            confirmation,
            status("CPF0001", "read revoked"),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '7');
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty());
        assert!(screen.status.contains("read revoked"));
        assert!(!screen.status.contains("history preserved"));
        worker.join().unwrap();
    }
    #[test]
    fn attended_decoder_rejects_pending_forgery_and_missing_or_unknown_flags() {
        let mut message = row(1);
        message.attended = true;
        assert!(Inquiry::decode(&rows(&[message.clone()])).is_err());
        message.state = "INFO".into();
        assert!(Inquiry::decode(&rows(&[message.clone()])).is_ok());
        let mut response = rows(&[message]);
        response.tables[0].rows[0][7] = Some("MAYBE".into());
        assert!(Inquiry::decode(&response).is_err());
        response.tables[0].columns.pop();
        response.tables[0].rows[0].pop();
        assert!(Inquiry::decode(&response).is_err());
    }
    #[test]
    fn severity_is_bounded_and_changes_invalidate_prepared_origin() {
        let mut original = row(1);
        original.severity = 99;
        let decoded = Inquiry::decode(&rows(&[original.clone()])).unwrap();
        assert_eq!(decoded[0].severity, 99);
        let mut altered = original.clone();
        altered.severity = 98;
        assert!(!original.same_origin(&altered));
        for value in ["100", "-1", "bad"] {
            let mut response = rows(&[original.clone()]);
            response.tables[0].rows[0][8] = Some(value.into());
            assert!(Inquiry::decode(&response).is_err());
        }
        let mut missing = rows(&[original]);
        missing.tables[0].rows[0][8] = None;
        assert!(Inquiry::decode(&missing).is_err());
    }
    fn row(number: u64) -> Inquiry {
        Inquiry {
            number,
            state: "PENDING".into(),
            uid: 1001,
            profile: "SENDER".into(),
            job: "original-job".into(),
            text: format!("Inquiry {number}"),
            reply: String::new(),
            attended: false,
            severity: 0,
        }
    }
    fn rows(inquiries: &[Inquiry]) -> Response {
        Response {
            version: PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "messages".into(),
            session: None,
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
                .into_iter()
                .map(String::from)
                .collect(),
                rows: inquiries
                    .iter()
                    .map(|r| {
                        vec![
                            Some(r.number.to_string()),
                            Some(r.state.clone()),
                            Some(r.uid.to_string()),
                            Some(r.profile.clone()),
                            Some(r.job.clone()),
                            Some(r.text.clone()),
                            Some(r.reply.clone()),
                            Some(if r.attended { "YES" } else { "NO" }.into()),
                            Some(r.severity.to_string()),
                        ]
                    })
                    .collect(),
            }],
        }
    }
    fn ack(number: u64) -> Response {
        Response {
            tables: vec![ResultTable {
                columns: vec!["NUMBER".into(), "STATE".into()],
                rows: vec![vec![Some(number.to_string()), Some("ANSWERED".into())]],
            }],
            ..status("CPF0000", "answered")
        }
    }
    fn key(screen: &mut MessageQueue, code: KeyCode) {
        screen.handle_key(KeyEvent::from(code));
    }
    fn select(screen: &mut MessageQueue, option: char) {
        key(screen, KeyCode::Char(option));
        key(screen, KeyCode::Enter);
    }
    fn type_reply(screen: &mut MessageQueue, text: &str) {
        for c in text.chars() {
            key(screen, KeyCode::Char(c));
        }
        key(screen, KeyCode::Enter);
    }
    fn rendered(screen: &mut MessageQueue, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| screen.render(f)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    #[test]
    fn non_inquiry_messages_are_displayable_and_cannot_carry_replies() {
        for state in ["INFO", "DIAGNOSTIC"] {
            let mut message = row(1);
            message.state = state.into();
            assert_eq!(
                Inquiry::decode(&rows(&[message.clone()])).unwrap(),
                [message.clone()]
            );
            message.reply = "Impossible reply".into();
            assert!(Inquiry::decode(&rows(&[message])).is_err());
        }
    }
    #[test]
    fn malformed_or_ambiguous_message_results_are_rejected() {
        let mut response = rows(&[row(1)]);
        assert_eq!(Inquiry::decode(&response).unwrap().len(), 1);
        response.tables[0].columns[1] = "NUMBER".into();
        assert!(Inquiry::decode(&response).is_err());
        response = rows(&[row(1), row(1)]);
        assert!(Inquiry::decode(&response).is_err());
        response = rows(&[row(1)]);
        response.tables[0].rows[0][5] = None;
        assert!(Inquiry::decode(&response).is_err());
        let mut invalid = row(1);
        invalid.reply = "reply while pending".into();
        assert!(Inquiry::decode(&rows(&[invalid])).is_err());
        invalid = row(0);
        assert!(Inquiry::decode(&rows(&[invalid])).is_err());
    }
    #[test]
    fn detail_batch_revalidates_in_order_and_cancel_stops_remaining() {
        let (_root, session, worker) = server(vec![rows(&[row(1), row(2)]), rows(&[row(1)])]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        key(&mut screen, KeyCode::Char('5'));
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::Char('5'));
        key(&mut screen, KeyCode::Enter);
        assert!(matches!(&screen.modal,Some(Modal::Detail(r)) if r.number==1));
        assert_eq!(screen.queued.len(), 1);
        assert!(rendered(&mut screen, 80, 24).contains("original-job"));
        key(&mut screen, KeyCode::Esc);
        assert!(screen.modal.is_none());
        assert!(screen.queued.is_empty());
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].arguments.contains(&"MSGKEY(1)".into()));
    }
    #[test]
    fn reply_is_confirmed_revalidated_and_quoted_without_identity_parameters() {
        let mut answered = row(1);
        answered.state = "ANSWERED".into();
        answered.reply = "D'Angelo ✓".into();
        let (_root, session, worker) = server(vec![
            rows(&[row(1)]),
            rows(&[row(1)]),
            rows(&[row(1)]),
            ack(1),
            rows(&[answered]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '6');
        type_reply(&mut screen, "D'Angelo ✓");
        assert!(matches!(screen.modal, Some(Modal::Confirm(..))));
        key(&mut screen, KeyCode::Enter);
        assert_eq!(screen.rows[0].reply, "D'Angelo ✓");
        let requests = worker.join().unwrap();
        assert_eq!(requests.iter().filter(|r| r.command == "SNDRPY").count(), 1);
        let fields = l400::cl::parse_fields(&requests[3].arguments.join(" ")).unwrap();
        assert_eq!(fields["RPY"], "D'Angelo ✓");
        assert!(!fields.contains_key("USER"));
        assert!(!fields.contains_key("JOB"));
        assert!(fields["KEY"].starts_with("ui-reply-"));
    }
    #[test]
    fn revoked_read_during_confirmation_clears_payload_and_stops_batch() {
        let (_root, session, worker) = server(vec![
            rows(&[row(1), row(2)]),
            rows(&[row(1)]),
            status("CPF0001", "read revoked"),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        key(&mut screen, KeyCode::Char('6'));
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::Char('6'));
        key(&mut screen, KeyCode::Enter);
        type_reply(&mut screen, "secret decision");
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty() && screen.modal.is_none() && screen.queued.is_empty());
        assert!(screen.reply_input.value.is_empty());
        assert!(!rendered(&mut screen, 132, 27).contains("secret decision"));
        assert_eq!(worker.join().unwrap().len(), 3);
    }
    #[test]
    fn reply_revocation_and_uncertain_transport_never_reconnect_or_retry() {
        for last in [Some(status("CPF0001", "reply revoked")), None] {
            let mut responses = vec![rows(&[row(1)]), rows(&[row(1)]), rows(&[row(1)])];
            if let Some(last) = last {
                responses.push(last);
            }
            let (_root, session, worker) = server(responses);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '6');
            type_reply(&mut screen, "yes");
            key(&mut screen, KeyCode::Enter);
            assert!(screen.rows.is_empty() && screen.modal.is_none());
            assert!(screen.status.contains("no automatic retry"));
            key(&mut screen, KeyCode::F(5));
            assert!(screen.rows.is_empty());
            worker.join().unwrap();
        }
    }
    #[test]
    fn changed_origin_or_concurrent_answer_prevents_reply() {
        let mut different_uid = row(1);
        different_uid.uid = 1002;
        let mut different_job = row(1);
        different_job.job = "replaced-source-job".into();
        for changed in [different_uid, different_job] {
            let (_root, session, worker) = server(vec![rows(&[row(1)]), rows(&[changed])]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '6');
            assert!(screen.modal.is_none() && screen.rows.is_empty());
            assert_eq!(worker.join().unwrap().len(), 2);
        }
        let mut answered = row(1);
        answered.state = "ANSWERED".into();
        answered.reply = "other operator".into();
        let (_root, session, worker) =
            server(vec![rows(&[row(1)]), rows(&[row(1)]), rows(&[answered])]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '6');
        type_reply(&mut screen, "another answer");
        key(&mut screen, KeyCode::Enter);
        assert!(screen.rows.is_empty());
        assert_eq!(worker.join().unwrap().len(), 3);
    }
    #[test]
    fn utf8_capacity_and_cancelled_confirmation_do_not_send() {
        let (_root, session, worker) = server(vec![rows(&[row(1)]), rows(&[row(1)])]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        select(&mut screen, '6');
        type_reply(&mut screen, &"✓".repeat(683));
        assert!(matches!(screen.modal, Some(Modal::Reply(_))));
        assert!(screen.status.contains("no truncation"));
        screen.reply_input.clear();
        type_reply(&mut screen, "yes");
        key(&mut screen, KeyCode::F(12));
        assert!(screen.modal.is_none());
        assert!(screen.reply_input.value.is_empty());
        assert_eq!(worker.join().unwrap().len(), 2);
    }
    #[test]
    fn restart_view_displays_persisted_reply_and_refresh_preserves_number() {
        let mut answered = row(2);
        answered.state = "ANSWERED".into();
        answered.reply = "persisted decision".into();
        let (_root, session, worker) = server(vec![
            rows(&[row(1), answered.clone()]),
            rows(&[answered.clone(), row(1)]),
            rows(&[answered]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::F(5));
        assert_eq!(screen.table.selected(), Some(0));
        select(&mut screen, '5');
        assert!(rendered(&mut screen, 132, 27).contains("persisted decision"));
        assert_eq!(worker.join().unwrap().len(), 3);
    }
    #[test]
    fn invalid_parameters_and_runtime_denial_cannot_use_local_objects() {
        let (_root, session, worker) = server(vec![status("CPF0001", "denied")]);
        let mut screen =
            MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG) USER(ROOT)"), session.clone());
        assert!(screen.rows.is_empty());
        assert!(screen.status.contains("Unsupported"));
        assert!(screen.choosing_queue);
        screen = MessageQueue::new(
            Some("DSPMSG MSGQ(QSYS/FIXMSG) MSGQ(QSYS/OTHER)"),
            session.clone(),
        );
        assert!(screen.rows.is_empty());
        screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        assert!(screen.rows.is_empty());
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn missing_runtime_never_reads_a_local_message_queue() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::missing_runtime_never_reads_a_local_message_queue"
            ),
            || {
                let root = tempfile::tempdir().unwrap();
                unsafe {
                    std::env::remove_var("L400_RUNTIME_SOCKET");
                    std::env::remove_var("L400_RUNTIME_FD");
                    std::env::set_var("L400_RUN_DIR", root.path());
                }
                let session = SessionContext::new(999100);
                let screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
                assert!(screen.rows.is_empty());
                assert!(screen.status.contains("not configured"));
            },
        );
    }
    #[test]
    fn mixed_batch_continues_from_detail_to_reply_by_number() {
        let mut answered = row(2);
        answered.state = "ANSWERED".into();
        answered.reply = "second decision".into();
        let (_root, session, worker) = server(vec![
            rows(&[row(1), row(2)]),
            rows(&[row(1)]),
            rows(&[row(2)]),
            rows(&[row(2)]),
            ack(2),
            rows(&[row(1), answered]),
        ]);
        let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
        key(&mut screen, KeyCode::Char('5'));
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::Char('6'));
        key(&mut screen, KeyCode::Enter);
        key(&mut screen, KeyCode::F(12));
        assert!(matches!(&screen.modal,Some(Modal::Reply(r)) if r.number==2));
        type_reply(&mut screen, "second decision");
        key(&mut screen, KeyCode::Enter);
        assert!(screen.modal.is_none());
        let requests = worker.join().unwrap();
        assert_eq!(requests[4].command, "SNDRPY");
        assert!(requests[4].arguments.contains(&"MSGKEY(2)".into()));
    }
    #[test]
    fn invalid_acknowledgement_is_uncertain_without_automatic_retry() {
        for acknowledgement in [ack(99), status("CPF0000", "omitted result")] {
            let (_root, session, worker) = server(vec![
                rows(&[row(1)]),
                rows(&[row(1)]),
                rows(&[row(1)]),
                acknowledgement,
            ]);
            let mut screen = MessageQueue::new(Some("DSPMSG MSGQ(QSYS/FIXMSG)"), session);
            select(&mut screen, '6');
            type_reply(&mut screen, "decision");
            key(&mut screen, KeyCode::Enter);
            assert!(screen.rows.is_empty());
            assert!(screen.status.contains("uncertain"));
            let requests = worker.join().unwrap();
            assert_eq!(requests.iter().filter(|r| r.command == "SNDRPY").count(), 1);
        }
    }
}
