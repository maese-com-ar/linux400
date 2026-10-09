use crate::session::SessionContext;
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::Response;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    text::Line,
    text::Text,
    widgets::{Block, Borders, Paragraph, Row, Table, TableState},
};
use std::time::{Duration, Instant};

use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::style::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtaqMessage {
    pub sequence: u64,
    pub data: Vec<u8>,
}
#[derive(Debug, Clone)]
struct QueueView {
    spec: String,
    identity: String,
    messages: Vec<DtaqMessage>,
}
impl QueueView {
    fn decode(response: &Response) -> Result<Self, String> {
        let invalid = || "Invalid authenticated data queue display".to_string();
        if !response.succeeded() || response.tables.len() != 2 {
            return Err(invalid());
        }
        let metadata = &response.tables[0];
        let entries = &response.tables[1];
        if metadata.columns != ["DTAQ", "ID", "COUNT"]
            || entries.columns != ["SEQUENCE", "LENGTH", "DATA_HEX"]
            || metadata.rows.len() != 1
            || metadata.rows[0].len() != 3
        {
            return Err(invalid());
        }
        let field = |index: usize| metadata.rows[0][index].as_deref().ok_or_else(invalid);
        let spec = field(0)?.to_string();
        let identity = field(1)?.to_string();
        if spec.is_empty()
            || spec.len() > 128
            || spec.chars().any(char::is_control)
            || identity.is_empty()
            || identity.len() > 128
            || !identity
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        {
            return Err(invalid());
        }
        let count = field(2)?.parse::<usize>().map_err(|_| invalid())?;
        if count != entries.rows.len() || count > 1024 {
            return Err(invalid());
        }
        let mut messages = vec![];
        let mut total = 0usize;
        let mut previous = None;
        for row in &entries.rows {
            if row.len() != 3 {
                return Err(invalid());
            }
            let seq = row[0]
                .as_deref()
                .ok_or_else(invalid)?
                .parse::<u64>()
                .map_err(|_| invalid())?;
            if previous.is_some_and(|old| old >= seq) {
                return Err(invalid());
            }
            let length = row[1]
                .as_deref()
                .ok_or_else(invalid)?
                .parse::<usize>()
                .map_err(|_| invalid())?;
            total = total
                .checked_add(length)
                .filter(|n| *n <= 128 * 1024)
                .ok_or_else(invalid)?;
            let hex = row[2].as_deref().ok_or_else(invalid)?;
            if hex.len() != length.checked_mul(2).ok_or_else(invalid)? || !hex.is_ascii() {
                return Err(invalid());
            }
            let data = (0..hex.len())
                .step_by(2)
                .map(|offset| {
                    u8::from_str_radix(&hex[offset..offset + 2], 16).map_err(|_| invalid())
                })
                .collect::<Result<Vec<_>, _>>()?;
            messages.push(DtaqMessage {
                sequence: seq,
                data,
            });
            previous = Some(seq);
        }
        Ok(Self {
            spec,
            identity,
            messages,
        })
    }
}

pub struct DataQueueViewer {
    spec: String,
    arguments: Vec<String>,
    session: SessionContext,
    view: Option<QueueView>,
    messages: Vec<DtaqMessage>,
    state: TableState,
    status_message: Option<String>,
    auto_refresh: bool,
    last_refresh: Instant,
    send_mode: bool,
    receive_confirm: bool,
    send_buffer: String,
}

impl DataQueueViewer {
    pub fn with_session(data: Option<&str>, session: SessionContext) -> Self {
        let raw = data.unwrap_or("QUSRSYS/QEZJOBLOG");
        let mut tokens = l400::cl::tokenize(raw).unwrap_or_else(|_| vec![raw.into()]);
        if tokens
            .first()
            .is_some_and(|v| v.eq_ignore_ascii_case("DSPDTAQ"))
        {
            tokens.remove(0);
        }
        let arguments = if tokens.is_empty() {
            vec!["DTAQ(QUSRSYS/QEZJOBLOG)".into()]
        } else if tokens.len() == 1 && !tokens[0].contains('(') {
            vec![format!("DTAQ({})", l400::cl::quote_value(&tokens[0]))]
        } else {
            tokens
        };
        let mut screen = Self {
            spec: raw.into(),
            arguments,
            session,
            view: None,
            messages: vec![],
            state: TableState::default(),
            status_message: None,
            auto_refresh: false,
            last_refresh: Instant::now(),
            send_mode: false,
            receive_confirm: false,
            send_buffer: String::new(),
        };
        screen.refresh();
        screen
    }
    pub fn new() -> Self {
        Self::with_session(None, SessionContext::new(0))
    }
    fn clear(&mut self) {
        self.view = None;
        self.messages.clear();
        self.state.select(None);
        self.send_mode = false;
        self.receive_confirm = false;
        self.send_buffer.clear();
        self.auto_refresh = false;
    }
    fn refresh(&mut self) {
        let selected = self
            .state
            .selected()
            .and_then(|i| self.messages.get(i))
            .map(|m| m.sequence);
        let old_id = self.view.as_ref().map(|v| v.identity.clone());
        let result = self
            .session
            .execute_runtime("DSPDTAQ", &self.arguments)
            .and_then(|r| QueueView::decode(&r));
        self.last_refresh = Instant::now();
        match result {
            Ok(view) => {
                if old_id.as_deref() != Some(&view.identity) {
                    self.send_mode = false;
                    self.receive_confirm = false;
                    self.send_buffer.clear();
                }
                self.spec = view.spec.clone();
                self.messages = view.messages.clone();
                self.state.select(
                    selected
                        .and_then(|seq| self.messages.iter().position(|m| m.sequence == seq))
                        .or_else(|| {
                            selected
                                .is_none()
                                .then_some(0)
                                .filter(|_| !self.messages.is_empty())
                        }),
                );
                self.status_message = self
                    .messages
                    .is_empty()
                    .then(|| "Queue empty. Display does not consume messages.".into());
                self.session
                    .set_last_message("Authenticated non-consuming data queue display.");
                self.view = Some(view);
            }
            Err(error) => {
                self.clear();
                self.status_message = Some(error);
                self.session
                    .set_last_message("Data queue display unavailable.");
            }
        }
    }
    fn reviewed_arguments(&self) -> Option<Vec<String>> {
        let view = self.view.as_ref()?;
        Some(vec![
            format!("DTAQ({})", l400::cl::quote_value(&view.spec)),
            format!("OBJID({})", l400::cl::quote_value(&view.identity)),
        ])
    }
    fn show_selected(&mut self) {
        self.status_message = self
            .state
            .selected()
            .and_then(|index| self.messages.get(index))
            .map(|m| {
                format!(
                    "Sequence {}: {} bytes, {}",
                    m.sequence,
                    m.data.len(),
                    preview_bytes(&m.data)
                )
            })
            .or_else(|| Some("No message selected.".into()));
    }
}

impl Screen for DataQueueViewer {
    fn render(&mut self, frame: &mut Frame) {
        if self.auto_refresh
            && !self.send_mode
            && !self.receive_confirm
            && self.last_refresh.elapsed() >= Duration::from_secs(5)
        {
            self.refresh();
        }
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(0),
                Constraint::Length(3),
                Constraint::Length(3),
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.render_messages(frame, chunks[1]);
        self.render_status(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
    }

    fn contextual_help(&self) -> Vec<String> {
        ["F5 revalidates peer authority and queue identity through the service; display never consumes.","F6 sends bounded UTF-8 text once; F12 discards the draft without sending.","F7 requires Enter confirmation to consume the current FIFO head, not the selected row.","Send/receive use the reviewed queue ID and current authority. Failed acknowledgements are not retried.","F21 refreshes at most once per five seconds while no modal is active; F3/F12 returns."].map(String::from).into()
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.receive_confirm {
            match key.code {
                KeyCode::Enter => self.receive_message(),
                KeyCode::Esc | KeyCode::F(12) => {
                    self.receive_confirm = false;
                    self.status_message = None;
                }
                _ => {}
            }
            return ScreenResult::none();
        }
        if self.send_mode {
            return match key.code {
                KeyCode::Enter => {
                    self.send_message();
                    ScreenResult::none()
                }
                KeyCode::Esc | KeyCode::F(12) => {
                    self.send_mode = false;
                    self.send_buffer.clear();
                    ScreenResult::none()
                }
                KeyCode::Backspace => {
                    self.send_buffer.pop();
                    ScreenResult::none()
                }
                KeyCode::Char(c) => {
                    if !c.is_control() && self.send_buffer.len() + c.len_utf8() <= 2048 {
                        self.send_buffer.push(c);
                    }
                    ScreenResult::none()
                }
                _ => ScreenResult::none(),
            };
        }
        match key.code {
            KeyCode::F(3) => ScreenResult::back(),
            KeyCode::F(4) => ScreenResult::with_data(
                ScreenId::CommandPrompt,
                format!("DSPDTAQ DTAQ({})", l400::cl::quote_value(&self.spec)),
            ),
            KeyCode::F(12) => ScreenResult::back(),
            KeyCode::Up => {
                self.state
                    .select(Some(self.state.selected().unwrap_or(0).saturating_sub(1)));
                ScreenResult::none()
            }
            KeyCode::Down => {
                let max = self.messages.len().saturating_sub(1);
                let current = self.state.selected().unwrap_or(0);
                self.state.select(Some(current.saturating_add(1).min(max)));
                ScreenResult::none()
            }
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(6) => {
                if self.view.is_some() {
                    self.send_mode = true;
                    self.send_buffer.clear();
                }
                ScreenResult::none()
            }
            KeyCode::F(7) => {
                if self.view.is_some() && !self.messages.is_empty() {
                    self.receive_confirm = true;
                }
                ScreenResult::none()
            }
            KeyCode::F(21) => {
                self.auto_refresh = !self.auto_refresh;
                self.status_message = Some(format!(
                    "Auto-refresh {}.",
                    if self.auto_refresh { "on" } else { "off" }
                ));
                ScreenResult::none()
            }
            KeyCode::Enter | KeyCode::Char('5') => {
                self.show_selected();
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl DataQueueViewer {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let title = Line::from(vec![
            format!(" Data Queue Viewer  DTAQ: {} ", self.spec).into(),
        ]);

        let block = Block::default()
            .title(title)
            .style(STYLE_HEADER)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);

        frame.render_widget(block, area);

        let source_label = self
            .view
            .as_ref()
            .map(|v| format!("Authenticated service; ID={}", v.identity))
            .unwrap_or_else(|| "Service unavailable".into());
        let lines: Vec<Line> = vec![
            Line::from(vec![
                format!("Source: {}. Options: 5=Display message.", source_label).into(),
            ]),
            Line::from(vec!["Opt  Key      Data".into()]),
        ];
        let text = Text::from(lines);

        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 2);
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), inner);
    }

    fn render_messages(&mut self, frame: &mut Frame, area: Rect) {
        let header = ["", "Sequence", "Len", "Preview"];
        let widths = [3u16, 20, 8, 40];

        let rows: Vec<Row> = self
            .messages
            .iter()
            .map(|msg| {
                Row::new(vec![
                    " ".to_string(),
                    msg.sequence.to_string(),
                    msg.data.len().to_string(),
                    preview_bytes(&msg.data),
                ])
            })
            .collect();

        let table = Table::new(rows, widths.iter().map(|w| Constraint::Length(*w)))
            .header(
                Row::new(header.to_vec())
                    .style(STYLE_TABLE_HEADER)
                    .height(1),
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(STYLE_BORDER),
            )
            .style(STYLE_NORMAL)
            .row_highlight_style(STYLE_SELECTION);

        frame.render_stateful_widget(table, area, &mut self.state);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let help_text = Line::from(vec![
            "F3=Exit   ".into(),
            "F4=Prompt   ".into(),
            "F5=Refresh   ".into(),
            "F6=Send   ".into(),
            "F7=Receive   ".into(),
            "F21=Auto   ".into(),
            "F12=Cancel   ".into(),
            "5/Enter=Display".into(),
        ]);

        let block = Block::default()
            .style(STYLE_HELP)
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);

        frame.render_widget(block, area);

        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 1);
        frame.render_widget(Paragraph::new(help_text).style(STYLE_HELP), inner);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(STYLE_BORDER);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        frame.render_widget(
            Paragraph::new(if self.receive_confirm {
                "Enter confirms consuming the current FIFO head; F12 cancels.".into()
            } else if self.send_mode {
                format!("SNDDTAQ MSG: {}", self.send_buffer)
            } else {
                self.status_message.clone().unwrap_or_default()
            })
            .style(STYLE_NORMAL),
            inner,
        );
    }

    fn send_message(&mut self) {
        if self.send_buffer.is_empty() {
            self.status_message = Some("Enter message text or F12 to cancel.".into());
            return;
        }
        let Some(mut args) = self.reviewed_arguments() else {
            self.clear();
            return;
        };
        args.push(format!("MSG({})", l400::cl::quote_value(&self.send_buffer)));
        self.effect("SNDDTAQ", args);
    }
    fn receive_message(&mut self) {
        let Some(mut args) = self.reviewed_arguments() else {
            self.clear();
            return;
        };
        args.push("WAIT(0)".into());
        self.effect("RCVDTAQ", args);
    }
    fn effect(&mut self, command: &str, args: Vec<String>) {
        let result = self.session.execute_runtime(command, &args);
        self.send_mode = false;
        self.receive_confirm = false;
        self.send_buffer.clear();
        match result {
            Ok(response) => {
                let status = if command == "RCVDTAQ" {
                    format!(
                        "Consumed FIFO message (UTF-8 text): {}",
                        preview_bytes(response.message.as_bytes())
                    )
                } else {
                    "Message sent; service acknowledged.".into()
                };
                self.refresh();
                if self.view.is_some() {
                    self.status_message = Some(status);
                }
            }
            Err(error) => {
                self.clear();
                self.status_message = Some(format!(
                    "Effect not confirmed: {error}. Review with F5; no automatic retry."
                ));
            }
        }
    }
}

fn preview_bytes(data: &[u8]) -> String {
    let text = String::from_utf8_lossy(data)
        .chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect::<String>();
    if text.chars().count() > 64 {
        format!("{}...", text.chars().take(64).collect::<String>())
    } else {
        text
    }
}

impl Default for DataQueueViewer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::job_test_support::{server, status};
    use l400::service::ResultTable;
    fn response(id: &str, values: &[(u64, &[u8])]) -> Response {
        Response {
            tables: vec![
                ResultTable {
                    columns: ["DTAQ", "ID", "COUNT"].map(String::from).into(),
                    rows: vec![vec![
                        Some("QGPL/Q".into()),
                        Some(id.into()),
                        Some(values.len().to_string()),
                    ]],
                },
                ResultTable {
                    columns: ["SEQUENCE", "LENGTH", "DATA_HEX"].map(String::from).into(),
                    rows: values
                        .iter()
                        .map(|(seq, bytes)| {
                            vec![
                                Some(seq.to_string()),
                                Some(bytes.len().to_string()),
                                Some(bytes.iter().map(|b| format!("{b:02x}")).collect()),
                            ]
                        })
                        .collect(),
                },
            ],
            ..status("CPF0000", "queue")
        }
    }
    fn key(screen: &mut DataQueueViewer, code: KeyCode) {
        screen.handle_key(KeyEvent::from(code));
    }
    #[test]
    fn strict_binary_decoder_rejects_corrupt_shapes_counts_order_and_hex() {
        let valid = response("id", &[(0, b"\x00\xff\n"), (3, b"unicode")]);
        assert_eq!(
            QueueView::decode(&valid).unwrap().messages[0].data,
            b"\x00\xff\n"
        );
        for mode in 0..7 {
            let mut bad = response("id", &[(0, b"\x00\xff\n"), (3, b"unicode")]);
            match mode {
                0 => bad.tables[0].rows[0][1] = None,
                1 => bad.tables[0].rows[0][2] = Some("3".into()),
                2 => bad.tables[1].rows[1][0] = Some("0".into()),
                3 => bad.tables[1].rows[0][2] = Some("zzzzzz".into()),
                4 => bad.tables[1].rows[0][1] = Some("2".into()),
                5 => bad.tables[1].columns[2] = "TEXT".into(),
                _ => bad.tables[0].rows[0][1] = Some("id\nspoof".into()),
            }
            assert!(QueueView::decode(&bad).is_err());
        }
        assert!(
            QueueView::decode(&response("id", &[]))
                .unwrap()
                .messages
                .is_empty()
        );
        assert_eq!(preview_bytes(b"\x1b[2J\n"), "\\u{1b}[2J\\n");
    }
    #[test]
    fn display_and_cancelled_send_or_receive_never_mutate() {
        let (_root, session, worker) = server(vec![response("id", &[(1, b"kept")])]);
        let mut screen = DataQueueViewer::with_session(Some("dspdtaq DTAQ(QGPL/Q)"), session);
        key(&mut screen, KeyCode::F(6));
        key(&mut screen, KeyCode::Char('x'));
        key(&mut screen, KeyCode::F(12));
        key(&mut screen, KeyCode::F(7));
        assert!(screen.receive_confirm);
        key(&mut screen, KeyCode::F(12));
        assert_eq!(screen.messages.len(), 1);
        assert_eq!(
            worker
                .join()
                .unwrap()
                .iter()
                .map(|r| r.command.as_str())
                .collect::<Vec<_>>(),
            ["DSPDTAQ"]
        );
    }
    #[test]
    fn send_and_receive_are_reviewed_once_with_safe_quoting_and_fifo_confirmation() {
        let (_root, session, worker) = server(vec![
            response("id", &[(1, b"head")]),
            status("CPF0000", "Message sent"),
            response("id", &[(1, b"head"), (2, b"O'k")]),
            status("CPF0000", "head"),
            response("id", &[(2, b"O'k")]),
        ]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::F(6));
        for c in "O'k".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        key(&mut screen, KeyCode::Enter);
        key(&mut screen, KeyCode::F(7));
        assert!(screen.receive_confirm);
        key(&mut screen, KeyCode::Enter);
        let requests = worker.join().unwrap();
        assert_eq!(requests[1].command, "SNDDTAQ");
        let fields = l400::cl::parse_fields(&requests[1].arguments.join(" ")).unwrap();
        assert_eq!(fields["MSG"], "O'k");
        assert_eq!(fields["OBJID"], "id");
        assert_eq!(requests[3].command, "RCVDTAQ");
        assert!(requests[3].arguments.contains(&"WAIT(0)".into()));
        assert_eq!(screen.messages[0].sequence, 2);
    }
    #[test]
    fn revocation_or_bad_refresh_clears_cached_data_identity_and_drafts() {
        for bad in [
            status("CPF2204", "Authority insufficient"),
            status("CPF0000", "malformed"),
        ] {
            let (_root, session, worker) = server(vec![response("id", &[(1, b"secret")]), bad]);
            let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
            screen.refresh();
            assert!(
                screen.view.is_none()
                    && screen.messages.is_empty()
                    && screen.send_buffer.is_empty()
            );
            key(&mut screen, KeyCode::F(6));
            key(&mut screen, KeyCode::F(7));
            assert!(!screen.send_mode && !screen.receive_confirm);
            worker.join().unwrap();
        }
    }
    #[test]
    fn failed_effect_ack_never_replays_or_retains_payload() {
        let (_root, session, worker) = server(vec![
            response("id", &[(1, b"private")]),
            status("CPF0001", "Identity changed"),
        ]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::F(7));
        key(&mut screen, KeyCode::Enter);
        assert!(screen.view.is_none() && screen.messages.is_empty());
        assert!(
            screen
                .status_message
                .as_ref()
                .unwrap()
                .contains("not confirmed")
        );
        key(&mut screen, KeyCode::F(7));
        key(&mut screen, KeyCode::Enter);
        assert_eq!(worker.join().unwrap().len(), 2);
    }
    #[test]
    fn selection_tracks_sequence_and_replacement_discards_modal_context() {
        let (_root, session, worker) = server(vec![
            response("id", &[(1, b"a"), (2, b"b")]),
            response("id", &[(2, b"b"), (3, b"c")]),
            response("new-id", &[(9, b"new")]),
        ]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::Down);
        screen.refresh();
        assert_eq!(screen.state.selected(), Some(0));
        screen.send_mode = true;
        screen.send_buffer = "draft".into();
        screen.refresh();
        assert!(!screen.send_mode && screen.send_buffer.is_empty());
        worker.join().unwrap();
    }
}
