//! Operator inquiry UI. Every operation uses the shared authenticated connection.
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
}
impl Inquiry {
    fn same_origin(&self, other: &Self) -> bool {
        self.number == other.number
            && self.uid == other.uid
            && self.profile == other.profile
            && self.job == other.job
            && self.text == other.text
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
                };
                if inquiry.number == 0
                    || !numbers.insert(inquiry.number)
                    || inquiry.profile.is_empty()
                    || inquiry.job.is_empty()
                    || !matches!(
                        inquiry.state.as_str(),
                        "PENDING" | "ANSWERED" | "INFO" | "DIAGNOSTIC"
                    )
                    || inquiry.text.len() > 4096
                    || inquiry.reply.len() > 2048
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
}

pub struct MessageQueue {
    session: SessionContext,
    queue: String,
    filter: Option<u64>,
    queue_input: InputField,
    reply_input: InputField,
    choosing_queue: bool,
    rows: Vec<Inquiry>,
    table: SubfileTable,
    queued: VecDeque<(Inquiry, String)>,
    modal: Option<Modal>,
    scroll: u16,
    status: String,
}
impl MessageQueue {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut screen = Self {
            session,
            queue: String::new(),
            filter: None,
            queue_input: InputField::new("Queue", 511).uppercase(),
            reply_input: InputField::new("Reply", 2048),
            choosing_queue: true,
            rows: vec![],
            table: SubfileTable::new(
                vec!["Opt", "Number", "State", "Sender", "Text"],
                vec![4, 10, 10, 16, 80],
            ),
            queued: VecDeque::new(),
            modal: None,
            scroll: 0,
            status: "Specify one message queue. Authenticated runtime required.".into(),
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
        if fields
            .keys()
            .any(|k| !matches!(k.as_str(), "MSGQ" | "MSGKEY"))
        {
            return Err("Unsupported DSPMSG parameter".into());
        }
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
        Ok(())
    }
    fn read(&self, number: Option<u64>) -> Result<Vec<Inquiry>, String> {
        let mut args = vec![format!("MSGQ({})", l400::cl::quote_value(&self.queue))];
        if let Some(number) = number {
            args.push(format!("MSGKEY({number})"));
        }
        Inquiry::decode(&self.session.execute_runtime("DSPMSG", &args)?)
    }
    fn fail(&mut self, error: impl Into<String>) {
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
                        r.state.clone(),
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
                self.rows = rows;
                self.sync();
                if let Some(index) = self.rows.iter().position(|r| Some(r.number) == selected) {
                    self.table.select(index);
                }
                self.status = format!("{} inquiries loaded. 5=Display 6=Reply", self.rows.len());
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
        if let Some((selected, option)) = self.queued.pop_front() {
            let result = self
                .current(&selected)
                .and_then(|row| match option.as_str() {
                    "5" => Ok(Modal::Detail(row)),
                    "6" if row.state == "PENDING" => Ok(Modal::Reply(row)),
                    "6" => Err("Inquiry already answered; refresh before another action".into()),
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
        self.queued.clear();
        self.modal = None;
        self.reply_input.clear();
        self.status = "Inquiry batch cancelled; no reply sent.".into();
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
fn token() -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    format!(
        "ui-reply-{}-{}-{}",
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
    fn contextual_help(&self) -> Vec<String> {
        let mode = match &self.modal {
            Some(Modal::Confirm(..)) => {
                "Enter sends this exact reply after revalidating the inquiry. F12 cancels the entire batch."
            }
            Some(Modal::Reply(_)) => {
                "Type a nonempty UTF-8 reply (maximum 2048 bytes); Enter reviews it, F12 cancels the batch."
            }
            Some(Modal::Detail(_)) => {
                "Page Up/Down scrolls text. F5 revalidates and reloads. F12 continues, Esc cancels the batch."
            }
            None => {
                "5=Display, 6=Reply. Enter processes options in row order. F5 reloads with current authority."
            }
        };
        vec![mode.into(), "Read and reply authorities are separate; the service revalidates both. No local fallback or automatic retry after transport failure.".into(), "A new authenticated session may inspect a persisted answer after restart; this UI does not adopt or resume the sender job.".into()]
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
                            self.modal = Some(Modal::Confirm(row, text, token(), dialog));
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
                    KeyCode::F(5) => match self.current(&row) {
                        Ok(row) => self.modal = Some(Modal::Detail(row)),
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
            KeyCode::F(5) => self.refresh(),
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
        classic::title(frame, parts[0], "DSPMSG", "Message queue inquiries");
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
            4,
            1,
            "5=Display  6=Reply   Type options, press Enter",
            STYLE_NORMAL,
        );
        if self.choosing_queue {
            self.queue_input.active = true;
            render_input(&self.queue_input, frame, parts[1]);
        } else if let Some(modal) = &self.modal {
            let row = match modal {
                Modal::Detail(r) | Modal::Reply(r) | Modal::Confirm(r, ..) => r,
            };
            let mut text = format!(
                "Number: {}   {}   Sender: {} UID {}\nSource job: {}\n\n{}\n\nReply: {}",
                row.number, row.state, row.profile, row.uid, row.job, row.text, row.reply
            );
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
            if let Modal::Confirm(_, _, _, dialog) = modal {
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
                HelpAction::new("F5", "Reload"),
                HelpAction::new("PgUp/Dn", "Scroll"),
                HelpAction::new("F12", "Continue"),
                HelpAction::new("Esc", "Cancel batch"),
            ],
            None => vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F12", "Cancel"),
            ],
        };
        HelpBar::new().actions(actions).render(frame, parts[3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::job_test_support::{server, status};
    use l400::service::{PROTOCOL_VERSION, ResultTable};
    use ratatui::{Terminal, backend::TestBackend};
    fn row(number: u64) -> Inquiry {
        Inquiry {
            number,
            state: "PENDING".into(),
            uid: 1001,
            profile: "SENDER".into(),
            job: "original-job".into(),
            text: format!("Inquiry {number}"),
            reply: String::new(),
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
