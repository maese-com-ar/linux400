use crate::session::SessionContext;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{dtaq::KeyOrder, service::Response};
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
    pub key_hex: Option<String>,
}
#[derive(Debug, Clone)]
struct QueueView {
    spec: String,
    identity: String,
    messages: Vec<DtaqMessage>,
    key_length: Option<usize>,
    entry_maximum: Option<usize>,
    entry_capacity: Option<usize>,
    byte_capacity: Option<usize>,
    key_hex: Option<String>,
    key_order: KeyOrder,
}
impl QueueView {
    fn decode(response: &Response) -> Result<Self, String> {
        let invalid = || "Invalid authenticated data queue display".to_string();
        if !response.succeeded() || response.tables.len() != 2 {
            return Err(invalid());
        }
        let metadata = &response.tables[0];
        let entries = &response.tables[1];
        let byte_bound = metadata.columns.last().map(String::as_str) == Some("MAX_BYTES");
        let without_bytes = &metadata.columns[..metadata
            .columns
            .len()
            .saturating_sub(usize::from(byte_bound))];
        let capacity = without_bytes.last().map(String::as_str) == Some("MAX_ENTRIES");
        let remaining = &without_bytes[..without_bytes.len().saturating_sub(usize::from(capacity))];
        let bounded = remaining.last().map(String::as_str) == Some("MAX_ENTRY_LENGTH");
        let base = &remaining[..remaining.len().saturating_sub(usize::from(bounded))];
        let keyed = base == ["DTAQ", "ID", "COUNT", "KEYLEN", "KEYHEX", "KEYORDER"];
        if (!keyed && base != ["DTAQ", "ID", "COUNT"])
            || metadata.rows.len() != 1
            || metadata.rows[0].len()
                != (if keyed { 6 } else { 3 })
                    + usize::from(bounded)
                    + usize::from(capacity)
                    + usize::from(byte_bound)
        {
            return Err(invalid());
        }
        let field = |index: usize| metadata.rows[0][index].as_deref().ok_or_else(invalid);
        let entry_maximum = if bounded {
            let raw = field(if keyed { 6 } else { 3 })?;
            let n = raw.parse::<usize>().map_err(|_| invalid())?;
            if !(1..=64512).contains(&n) || raw != n.to_string() {
                return Err(invalid());
            }
            Some(n)
        } else {
            None
        };
        let entry_capacity = if capacity {
            let raw = field((if keyed { 6 } else { 3 }) + usize::from(bounded))?;
            let n = raw.parse::<usize>().map_err(|_| invalid())?;
            if !(1..=4096).contains(&n) || raw != n.to_string() {
                return Err(invalid());
            }
            Some(n)
        } else {
            None
        };
        let byte_capacity = if byte_bound {
            if !capacity {
                return Err(invalid());
            }
            let raw =
                field((if keyed { 6 } else { 3 }) + usize::from(bounded) + usize::from(capacity))?;
            let n = raw.parse::<usize>().map_err(|_| invalid())?;
            if !(1..=8388608).contains(&n) || raw != n.to_string() {
                return Err(invalid());
            }
            Some(n)
        } else {
            None
        };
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
        let key_length = if keyed {
            Some(field(3)?.parse::<usize>().map_err(|_| invalid())?)
        } else {
            None
        };
        let key_hex = if keyed && !field(4)?.is_empty() {
            Some(normalize_key(field(4)?).ok_or_else(invalid)?)
        } else {
            None
        };
        let key_order = if keyed {
            field(5)?.parse::<KeyOrder>().map_err(|_| invalid())?
        } else {
            KeyOrder::Eq
        };
        let relational = keyed && key_order != KeyOrder::Eq;
        if entries.columns
            != if relational {
                vec!["KEYHEX", "SEQUENCE", "LENGTH", "DATA_HEX"]
            } else {
                vec!["SEQUENCE", "LENGTH", "DATA_HEX"]
            }
        {
            return Err(invalid());
        }
        if keyed
            && (!key_length.is_some_and(|n| (1..=256).contains(&n))
                || key_hex
                    .as_ref()
                    .is_some_and(|k| Some(k.len() / 2) != key_length))
        {
            return Err(invalid());
        }
        let count = field(2)?.parse::<usize>().map_err(|_| invalid())?;
        if keyed && key_hex.is_none() && count != 0 {
            return Err(invalid());
        }
        if count != entries.rows.len() || count > 1024 || entry_capacity.is_some_and(|n| count > n)
        {
            return Err(invalid());
        }
        let mut messages = vec![];
        let mut total = 0usize;
        let mut payload_total = 0usize;
        let mut previous: Option<(Option<String>, u64)> = None;
        let mut sequences = std::collections::BTreeSet::new();
        for row in &entries.rows {
            let offset = usize::from(relational);
            if row.len() != 3 + offset {
                return Err(invalid());
            }
            let actual = if relational {
                Some(normalize_key(row[0].as_deref().ok_or_else(invalid)?).ok_or_else(invalid)?)
            } else {
                key_hex.clone()
            };
            if let Some(actual) = &actual {
                let search = key_hex.as_ref().ok_or_else(invalid)?;
                if Some(actual.len() / 2) != key_length
                    || !key_order.matches(
                        &decode_hex(actual).ok_or_else(invalid)?,
                        &decode_hex(search).ok_or_else(invalid)?,
                    )
                {
                    return Err(invalid());
                }
            }
            let seq = row[offset]
                .as_deref()
                .ok_or_else(invalid)?
                .parse::<u64>()
                .map_err(|_| invalid())?;
            let tuple = (actual.clone(), seq);
            if !sequences.insert(seq) || previous.as_ref().is_some_and(|old| old >= &tuple) {
                return Err(invalid());
            }
            let length = row[1 + offset]
                .as_deref()
                .ok_or_else(invalid)?
                .parse::<usize>()
                .map_err(|_| invalid())?;
            payload_total = payload_total.checked_add(length).ok_or_else(invalid)?;
            if byte_capacity.is_some_and(|n| payload_total > n) {
                return Err(invalid());
            }
            if entry_maximum.is_some_and(|n| length > n) {
                return Err(invalid());
            }
            total = total
                .checked_add(
                    length
                        + if relational {
                            key_length.unwrap_or(0)
                        } else {
                            0
                        },
                )
                .filter(|n| *n <= 128 * 1024)
                .ok_or_else(invalid)?;
            let hex = row[2 + offset].as_deref().ok_or_else(invalid)?;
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
                key_hex: actual,
            });
            previous = Some(tuple);
        }
        Ok(Self {
            spec,
            identity,
            messages,
            key_length,
            entry_maximum,
            entry_capacity,
            byte_capacity,
            key_hex,
            key_order,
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
    key_mode: bool,
    key_buffer: String,
    key_error: bool,
    order_buffer: KeyOrder,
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
            key_mode: false,
            key_buffer: String::new(),
            key_error: false,
            order_buffer: KeyOrder::Eq,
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
        self.key_mode = false;
        self.key_error = false;
        self.key_buffer.clear();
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
            .and_then(|r| QueueView::decode(&r))
            .and_then(|view| {
                let fields =
                    l400::cl::parse_fields(&self.arguments.join(" ")).map_err(|e| e.to_string())?;
                let requested = fields
                    .get("KEYHEX")
                    .map(|k| normalize_key(k).ok_or_else(|| "Invalid exact key".to_string()))
                    .transpose()?;
                let order = fields
                    .get("KEYORDER")
                    .map(String::as_str)
                    .unwrap_or("EQ")
                    .parse::<KeyOrder>()
                    .map_err(|e| e.to_string())?;
                if requested != view.key_hex || order != view.key_order {
                    return Err("Queue filter mismatch; review exact key.".into());
                }
                Ok(view)
            });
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
                self.key_mode = false;
                self.key_buffer.clear();
                self.status_message = if view.key_length.is_some() && view.key_hex.is_none() {
                    Some("F8 selects an exact key; entries have not been read.".into())
                } else {
                    self.messages
                        .is_empty()
                        .then(|| "View empty. Display does not consume messages.".into())
                };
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
        if view.key_length.is_some() && view.key_hex.is_none() {
            return None;
        }
        let mut args = vec![
            format!("DTAQ({})", l400::cl::quote_value(&view.spec)),
            format!("OBJID({})", l400::cl::quote_value(&view.identity)),
        ];
        if let Some(key) = &view.key_hex {
            args.push(format!("KEYHEX({key})"));
        }
        Some(args)
    }
    fn receive_target(&self) -> String {
        self.view
            .as_ref()
            .and_then(|v| {
                v.key_hex.as_ref().map(|k| {
                    if v.key_order == KeyOrder::Eq {
                        format!("oldest entry matching key {}", key_label(k))
                    } else {
                        format!("first {} {}", v.key_order.as_str(), key_label(k))
                    }
                })
            })
            .unwrap_or_else(|| "current FIFO head".into())
    }
    fn viewed_candidate(&self) -> Option<String> {
        self.messages
            .first()
            .and_then(|m| m.key_hex.as_ref())
            .map(|k| key_label(k))
    }
    fn select_key(&mut self) {
        if self.key_error {
            self.status_message =
                Some("Correct invalid key input with Backspace or cancel with F12.".into());
            return;
        }
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let Some(length) = view.key_length else {
            return;
        };
        let Some(key) = normalize_key(&self.key_buffer).filter(|k| k.len() == length * 2) else {
            self.status_message = Some(format!(
                "Enter exactly {} hex digits for {length} bytes.",
                length * 2
            ));
            return;
        };
        self.arguments = vec![
            format!("DTAQ({})", l400::cl::quote_value(&view.spec)),
            format!("KEYHEX({key})"),
        ];
        if self.order_buffer != KeyOrder::Eq {
            self.arguments
                .push(format!("KEYORDER({})", self.order_buffer.as_str()));
        }
        self.messages.clear();
        self.state.select(None);
        self.view = None;
        self.key_mode = false;
        self.key_error = false;
        self.key_buffer.clear();
        self.send_buffer.clear();
        self.send_mode = false;
        self.receive_confirm = false;
        self.refresh();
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
            && !self.key_mode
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
        if self.key_mode {
            return vec![
                "Enter selects an exact binary key and refreshes without consuming.".into(),
                "Use two hex digits per byte. Tab cycles EQ/NE/LT/LE/GT/GE; F12 cancels.".into(),
            ];
        }
        vec!["F5 revalidates authority, queue identity and exact filter; display never consumes.".into(),"F6 sends UTF-8 text once to the exact search key, irrespective of comparison. F12 cancels.".into(),format!("F7 requires confirmation to consume the {}, never the selected row.",self.receive_target()),"F8 chooses search key and comparison; original threshold stays fixed after receive. Current candidate may change before Enter.".into(),"Failed effect acknowledgements are not retried; errors purge cached content.".into(),"F21 refreshes every five seconds while no modal is active; F3/F12 returns.".into()]
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.key_mode {
            match key.code {
                KeyCode::Enter => self.select_key(),
                KeyCode::Esc | KeyCode::F(12) => {
                    self.key_mode = false;
                    self.key_buffer.clear();
                    self.status_message = None;
                }
                KeyCode::Tab | KeyCode::BackTab => {
                    let values = [
                        KeyOrder::Eq,
                        KeyOrder::Ne,
                        KeyOrder::Lt,
                        KeyOrder::Le,
                        KeyOrder::Gt,
                        KeyOrder::Ge,
                    ];
                    let current = values.iter().position(|v| *v == self.order_buffer).unwrap();
                    self.order_buffer =
                        values[(current + if key.code == KeyCode::Tab { 1 } else { 5 }) % 6];
                    self.status_message = None;
                }
                KeyCode::Backspace => {
                    self.key_buffer.pop();
                    self.key_error = false;
                    self.status_message = None;
                }
                KeyCode::Char(c) if c.is_ascii_hexdigit() && self.key_buffer.len() < 512 => {
                    self.key_buffer.push(c.to_ascii_lowercase())
                }
                KeyCode::Char(_) => {
                    self.key_error = true;
                    self.status_message =
                        Some("Invalid or overlong hex key; correct with Backspace or F12.".into());
                }
                _ => {}
            }
            return ScreenResult::none();
        }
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
                format!("DSPDTAQ {}", self.arguments.join(" ")),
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
                if self.reviewed_arguments().is_some() {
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
            KeyCode::F(8) => {
                if let Some(view) = &self.view
                    && view.key_length.is_some()
                {
                    self.key_mode = true;
                    self.key_error = false;
                    self.order_buffer = view.key_order;
                    self.key_buffer = view.key_hex.clone().unwrap_or_default();
                    self.status_message = None;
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
            .map(|v| {
                if let Some(length) = v.key_length {
                    format!(
                        "Authenticated service; key {} bytes {}={}",
                        length,
                        v.key_order.as_str(),
                        v.key_hex
                            .as_ref()
                            .map(|k| key_label(k))
                            .unwrap_or_else(|| "not selected".into())
                    )
                } else {
                    format!("Authenticated service; ID={}", v.identity)
                }
            })
            .unwrap_or_else(|| "Service unavailable".into());
        let lines: Vec<Line> = vec![
            Line::from(vec![
                format!("Source: {}. Options: 5=Display message.", source_label).into(),
            ]),
            Line::from({
                let bytes = self.view.as_ref().and_then(|v| v.byte_capacity);
                let mut text = if bytes.is_some() {
                    String::new()
                } else {
                    "Opt  Key      Data".to_string()
                };
                if let Some(n) = self.view.as_ref().and_then(|v| v.entry_maximum) {
                    if !text.is_empty() {
                        text.push_str("   ");
                    }
                    text.push_str(&format!("Entry max: {n} bytes"));
                }
                if let Some(n) = self.view.as_ref().and_then(|v| v.entry_capacity) {
                    text.push_str(&format!("   Max entries: {n}"));
                }
                if let Some(n) = bytes {
                    text.push_str(&format!("   Max bytes: {n} bytes"));
                }
                text
            }),
        ];
        let text = Text::from(lines);

        let inner = Rect::new(area.x + 1, area.y + 1, area.width.saturating_sub(2), 2);
        frame.render_widget(Paragraph::new(text).style(STYLE_NORMAL), inner);
    }

    fn render_messages(&mut self, frame: &mut Frame, area: Rect) {
        let keyed = self.view.as_ref().is_some_and(|v| v.key_length.is_some());
        let header = if keyed {
            vec!["", "Key", "Sequence", "Len", "Preview"]
        } else {
            vec!["", "Sequence", "Len", "Preview"]
        };
        let widths = if keyed {
            vec![2u16, 20, 12, 6, 26]
        } else {
            vec![3u16, 20, 8, 40]
        };
        let rows: Vec<Row> = self
            .messages
            .iter()
            .map(|m| {
                let mut values = vec![
                    " ".into(),
                    m.sequence.to_string(),
                    m.data.len().to_string(),
                    preview_bytes(&m.data),
                ];
                if keyed {
                    values.insert(
                        1,
                        m.key_hex
                            .as_ref()
                            .map(|k| {
                                if k.len() > 12 {
                                    format!("{}...{}B", &k[..12], k.len() / 2)
                                } else {
                                    k.clone()
                                }
                            })
                            .unwrap_or_default(),
                    );
                }
                Row::new(values)
            })
            .collect();
        let table = Table::new(rows, widths.iter().map(|w| Constraint::Length(*w)))
            .header(Row::new(header).style(STYLE_TABLE_HEADER).height(1))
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
        let help_text = Line::from(
            "F3=Exit F4=Prompt F5=Refresh F6=Send F7=Read F8=Key F21=Auto F12=Cancel 5=View",
        );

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
            Paragraph::new(if self.key_mode {
                self.status_message.clone().unwrap_or_else(|| {
                    format!(
                        "{} key[{}]: {} Tab=Op Enter=Select F12=Cancel",
                        self.order_buffer.as_str(),
                        self.key_buffer.len(),
                        if self.key_buffer.len() > 40 {
                            format!("...{}", &self.key_buffer[self.key_buffer.len() - 40..])
                        } else {
                            self.key_buffer.clone()
                        }
                    )
                })
            } else if self.receive_confirm {
                if self
                    .view
                    .as_ref()
                    .is_some_and(|v| v.key_order != KeyOrder::Eq)
                {
                    format!(
                        "Enter consumes current {}; candidate {}. F12 cancels",
                        self.receive_target(),
                        self.viewed_candidate().unwrap_or_default()
                    )
                } else {
                    format!(
                        "Enter confirms consuming the {}; F12 cancels.",
                        self.receive_target()
                    )
                }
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
        if let Some(v) = &self.view
            && v.key_order != KeyOrder::Eq
        {
            args.push(format!("KEYORDER({})", v.key_order.as_str()));
        }
        args.push("WAIT(0)".into());
        self.effect("RCVDTAQ", args);
    }
    fn validate_receive(&self, response: &Response) -> Result<(), String> {
        let invalid = || "Invalid receive acknowledgement; outcome uncertain".to_string();
        let view = self.view.as_ref().ok_or_else(invalid)?;
        if response.tables.len() != 1
            || response.tables[0].columns
                != [
                    "DTAQ",
                    "ID",
                    "KEYORDER",
                    "SEARCH_KEYHEX",
                    "KEYHEX",
                    "SEQUENCE",
                    "LENGTH",
                    "DATA_HEX",
                    "PEEK",
                ]
            || response.tables[0].rows.len() != 1
            || response.tables[0].rows[0].len() != 9
        {
            return Err(invalid());
        }
        let row = &response.tables[0].rows[0];
        let field = |n: usize| row[n].as_deref().ok_or_else(invalid);
        let search = view.key_hex.as_ref().ok_or_else(invalid)?;
        let actual = normalize_key(field(4)?).ok_or_else(invalid)?;
        let length = field(6)?.parse::<usize>().map_err(|_| invalid())?;
        let data = decode_hex(field(7)?).ok_or_else(invalid)?;
        if field(0)? != view.spec
            || field(1)? != view.identity
            || field(2)? != view.key_order.as_str()
            || field(3)? != search
            || field(8)? != "*NO"
            || actual.len() != search.len()
            || !view.key_order.matches(
                &decode_hex(&actual).ok_or_else(invalid)?,
                &decode_hex(search).ok_or_else(invalid)?,
            )
            || length != data.len()
            || length > 64512
            || field(5)?.parse::<u64>().is_err()
            || String::from_utf8_lossy(&data) != response.message
        {
            return Err(invalid());
        }
        Ok(())
    }
    fn effect(&mut self, command: &str, args: Vec<String>) {
        let result =
            self.session
                .execute_runtime(command, &args)
                .and_then(|response| {
                    if command == "RCVDTAQ"
                        && self.view.as_ref().is_some_and(|v| {
                            v.key_order != KeyOrder::Eq || !response.tables.is_empty()
                        })
                    {
                        self.validate_receive(&response)?;
                    }
                    Ok(response)
                });
        self.send_mode = false;
        self.receive_confirm = false;
        self.send_buffer.clear();
        match result {
            Ok(response) => {
                let status = if command == "RCVDTAQ" {
                    let chosen = response
                        .tables
                        .first()
                        .and_then(|t| t.rows.first())
                        .and_then(|r| r.get(4))
                        .and_then(|v| v.as_deref())
                        .map(|k| format!(" key {}", key_label(k)))
                        .unwrap_or_default();
                    format!(
                        "Consumed{}; {} (UTF-8): {}",
                        chosen,
                        self.receive_target(),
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

fn decode_hex(raw: &str) -> Option<Vec<u8>> {
    if !raw.len().is_multiple_of(2) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..raw.len())
        .step_by(2)
        .map(|n| u8::from_str_radix(&raw[n..n + 2], 16).ok())
        .collect()
}
fn key_label(key: &str) -> String {
    if key.len() > 24 {
        format!("{}...({} bytes)", &key[..24], key.len() / 2)
    } else {
        key.into()
    }
}
fn normalize_key(raw: &str) -> Option<String> {
    (!raw.is_empty()
        && raw.len() <= 512
        && raw.len().is_multiple_of(2)
        && raw.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| raw.to_ascii_lowercase())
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
    #[test]
    fn byte_capacity_requires_count_and_validates_selected_payload_sum_and_shape() {
        let mut r = response("id", &[(1, b"a"), (2, b"b")]);
        r.tables[0]
            .columns
            .extend(["MAX_ENTRIES".into(), "MAX_BYTES".into()]);
        r.tables[0].rows[0].extend([Some("3".into()), Some("2".into())]);
        assert_eq!(QueueView::decode(&r).unwrap().byte_capacity, Some(2));
        for raw in ["1", "0", "8388609", "02", "+2", ""] {
            *r.tables[0].rows[0].last_mut().unwrap() = Some(raw.into());
            assert!(QueueView::decode(&r).is_err(), "{raw}");
        }
        *r.tables[0].rows[0].last_mut().unwrap() = Some("8388608".into());
        assert_eq!(QueueView::decode(&r).unwrap().byte_capacity, Some(8388608));
        r.tables[0].columns.remove(3);
        r.tables[0].rows[0].remove(3);
        assert!(QueueView::decode(&r).is_err());
        r.tables[0].rows[0].pop();
        assert!(QueueView::decode(&r).is_err());
    }

    #[test]
    fn optional_capacity_is_canonical_complete_and_limits_selected_rows() {
        let mut r = response("id", &[(1, b"a"), (2, b"b")]);
        r.tables[0].columns.push("MAX_ENTRIES".into());
        r.tables[0].rows[0].push(Some("2".into()));
        assert_eq!(QueueView::decode(&r).unwrap().entry_capacity, Some(2));
        for raw in ["1", "0", "4097", "02", "+2", ""] {
            *r.tables[0].rows[0].last_mut().unwrap() = Some(raw.into());
            assert!(QueueView::decode(&r).is_err(), "{raw}");
        }
        *r.tables[0].rows[0].last_mut().unwrap() = Some("2".into());
        r.tables[0].columns.insert(3, "MAX_ENTRY_LENGTH".into());
        r.tables[0].rows[0].insert(3, Some("4".into()));
        assert_eq!(QueueView::decode(&r).unwrap().entry_capacity, Some(2));
        r.tables[0].rows[0].pop();
        assert!(QueueView::decode(&r).is_err());
    }

    #[test]
    fn optional_entry_limit_is_complete_canonical_and_constrains_rows() {
        let mut r = response("id", &[(1, b"1234")]);
        assert_eq!(QueueView::decode(&r).unwrap().entry_maximum, None);
        r.tables[0].columns.push("MAX_ENTRY_LENGTH".into());
        r.tables[0].rows[0].push(Some("4".into()));
        assert_eq!(QueueView::decode(&r).unwrap().entry_maximum, Some(4));
        for value in ["3", "0", "64513", "04", "+4", ""] {
            *r.tables[0].rows[0].last_mut().unwrap() = Some(value.into());
            assert!(QueueView::decode(&r).is_err(), "{value}");
        }
        *r.tables[0].rows[0].last_mut().unwrap() = None;
        assert!(QueueView::decode(&r).is_err());
        r.tables[0].rows[0].pop();
        assert!(QueueView::decode(&r).is_err());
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
    fn keyed_response(id: &str, key: Option<&str>, values: &[(u64, &[u8])]) -> Response {
        let mut r = response(id, values);
        r.tables[0]
            .columns
            .extend(["KEYLEN", "KEYHEX", "KEYORDER"].map(String::from));
        r.tables[0].rows[0].extend([
            Some("2".into()),
            Some(key.unwrap_or("").into()),
            Some("EQ".into()),
        ]);
        r
    }
    #[test]
    fn keyed_selection_refresh_send_and_receive_preserve_reviewed_exact_key() {
        let (_root, session, worker) = server(vec![
            keyed_response("id", None, &[]),
            keyed_response("id", Some("00ff"), &[(3, b"first")]),
            keyed_response("id", Some("00ff"), &[(3, b"first")]),
            status("CPF0000", "sent"),
            keyed_response("id", Some("00ff"), &[(3, b"first"), (4, b"second")]),
            status("CPF0000", "first"),
            keyed_response("id", Some("00ff"), &[(4, b"second")]),
        ]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::F(6));
        assert!(!screen.send_mode);
        key(&mut screen, KeyCode::F(8));
        for c in "00FF".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        key(&mut screen, KeyCode::Enter);
        key(&mut screen, KeyCode::F(5));
        let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert!(prompt.data.as_deref().unwrap().contains("00ff"));
        key(&mut screen, KeyCode::F(6));
        key(&mut screen, KeyCode::Char('✓'));
        key(&mut screen, KeyCode::Enter);
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::F(7));
        assert!(
            screen
                .contextual_help()
                .join(" ")
                .contains("oldest entry matching key 00ff")
        );
        key(&mut screen, KeyCode::Enter);
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 7);
        for r in &requests[1..] {
            let f = l400::cl::parse_fields(&r.arguments.join(" ")).unwrap();
            assert_eq!(f["KEYHEX"], "00ff");
            if r.command != "DSPDTAQ" {
                assert_eq!(f["OBJID"], "id");
            }
        }
        assert_eq!(screen.messages[0].sequence, 4);
    }
    #[test]
    fn invalid_key_and_cancel_do_not_query_or_mutate_and_never_silently_drop_bad_characters() {
        let (_root, session, worker) = server(vec![keyed_response("id", None, &[])]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::F(8));
        for c in "00ggff".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        key(&mut screen, KeyCode::Enter);
        assert!(screen.key_mode && screen.view.is_some() && screen.key_error);
        key(&mut screen, KeyCode::F(12));
        key(&mut screen, KeyCode::F(8));
        key(&mut screen, KeyCode::Char('0'));
        key(&mut screen, KeyCode::Enter);
        assert!(screen.key_mode);
        key(&mut screen, KeyCode::F(12));
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn keyed_decoder_and_filter_echo_fail_closed_without_reusing_cached_data() {
        for change in 0..6 {
            let mut bad = keyed_response("id", Some("00ff"), &[(1, b"secret")]);
            match change {
                0 => bad.tables[0].rows[0][3] = Some("0".into()),
                1 => bad.tables[0].rows[0][4] = Some("ff".into()),
                2 => bad.tables[0].rows[0][5] = Some("BAD".into()),
                3 => bad.tables[0].rows[0][4] = Some("ggff".into()),
                4 => bad.tables[0].rows[0][4] = Some("".into()),
                _ => bad.tables[0].rows[0][4] = None,
            };
            assert!(QueueView::decode(&bad).is_err());
        }
        let (_root, session, worker) = server(vec![
            keyed_response("id", Some("00ff"), &[(1, b"secret")]),
            keyed_response("id", Some("01ff"), &[(2, b"foreign")]),
        ]);
        let mut screen =
            DataQueueViewer::with_session(Some("DSPDTAQ DTAQ(QGPL/Q) KEYHEX(00ff)"), session);
        screen.refresh();
        assert!(screen.view.is_none() && screen.messages.is_empty());
        key(&mut screen, KeyCode::F(6));
        assert!(!screen.send_mode);
        assert_eq!(worker.join().unwrap().len(), 2);
    }
    #[test]
    fn keyed_ack_loss_and_revoked_refresh_purge_payload_without_replay() {
        for bad in [status("CPF2204", "revoked"), status("CPF9898", "lost ACK")] {
            let (_root, session, worker) = server(vec![
                keyed_response("id", Some("00ff"), &[(1, b"secret")]),
                bad,
            ]);
            let mut screen =
                DataQueueViewer::with_session(Some("DSPDTAQ DTAQ(QGPL/Q) KEYHEX(00ff)"), session);
            key(&mut screen, KeyCode::F(7));
            key(&mut screen, KeyCode::Enter);
            assert!(
                screen.view.is_none() && screen.messages.is_empty() && screen.key_buffer.is_empty()
            );
            key(&mut screen, KeyCode::F(7));
            key(&mut screen, KeyCode::Enter);
            assert_eq!(worker.join().unwrap().len(), 2);
        }
    }
    #[test]
    fn keyed_view_keeps_key_and_cancel_help_visible_at_both_console_sizes() {
        let (_root, session, worker) = server(vec![keyed_response("id", None, &[])]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let buffer = terminal.backend().buffer();
            let text = (0..height)
                .map(|y| {
                    (0..width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                text.contains("F8=Key") && text.contains("F12=Cancel") && text.contains("F21=Auto")
            );
            assert!(text.contains("not selected"));
        }
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    fn ordered_response(order: KeyOrder, rows: &[(&str, u64, &[u8])]) -> Response {
        let mut r = keyed_response("id", Some("585858"), &[]);
        r.tables[0].rows[0][2] = Some(rows.len().to_string());
        r.tables[0].rows[0][3] = Some("3".into());
        r.tables[0].rows[0][5] = Some(order.as_str().into());
        r.tables[1].columns = ["KEYHEX", "SEQUENCE", "LENGTH", "DATA_HEX"]
            .map(String::from)
            .into();
        r.tables[1].rows = rows
            .iter()
            .map(|(k, n, d)| {
                vec![
                    Some((*k).into()),
                    Some(n.to_string()),
                    Some(d.len().to_string()),
                    Some(d.iter().map(|b| format!("{b:02x}")).collect()),
                ]
            })
            .collect();
        r
    }
    fn receive_ack(
        order: KeyOrder,
        search: &str,
        actual: &str,
        sequence: u64,
        data: &str,
    ) -> Response {
        Response {
            tables: vec![ResultTable {
                columns: [
                    "DTAQ",
                    "ID",
                    "KEYORDER",
                    "SEARCH_KEYHEX",
                    "KEYHEX",
                    "SEQUENCE",
                    "LENGTH",
                    "DATA_HEX",
                    "PEEK",
                ]
                .map(String::from)
                .into(),
                rows: vec![vec![
                    Some("QGPL/Q".into()),
                    Some("id".into()),
                    Some(order.as_str().into()),
                    Some(search.into()),
                    Some(actual.into()),
                    Some(sequence.to_string()),
                    Some(data.len().to_string()),
                    Some(data.as_bytes().iter().map(|b| format!("{b:02x}")).collect()),
                    Some("*NO".into()),
                ]],
            }],
            ..status("CPF0000", data)
        }
    }
    #[test]
    fn relational_decoder_orders_by_actual_key_then_sequence_and_checks_predicate() {
        let valid = ordered_response(
            KeyOrder::Le,
            &[
                ("414141", 3, b"AAA"),
                ("474747", 1, b"GGG"),
                ("474747", 4, b"GGG"),
            ],
        );
        let v = QueueView::decode(&valid).unwrap();
        assert_eq!(v.messages[0].sequence, 3);
        assert_eq!(v.messages[1].sequence, 1);
        for change in 0..5 {
            let mut bad = ordered_response(
                KeyOrder::Le,
                &[
                    ("414141", 3, b"AAA"),
                    ("474747", 1, b"GGG"),
                    ("474747", 4, b"GGG"),
                ],
            );
            match change {
                0 => bad.tables[1].rows.swap(0, 1),
                1 => bad.tables[1].rows[1][0] = Some("595959".into()),
                2 => bad.tables[1].rows[2][1] = Some("1".into()),
                3 => bad.tables[1].rows[1][0] = Some("47".into()),
                _ => bad.tables[1].columns[0] = "OTHER".into(),
            };
            assert!(QueueView::decode(&bad).is_err());
        }
    }
    #[test]
    fn comparison_selection_preserves_original_threshold_and_confirms_viewed_actual_key() {
        let mut attrs = keyed_response("id", None, &[]);
        attrs.tables[0].rows[0][3] = Some("3".into());
        let (_root, session, worker) = server(vec![
            attrs,
            ordered_response(KeyOrder::Le, &[("414141", 3, b"3"), ("474747", 1, b"1")]),
            receive_ack(KeyOrder::Le, "585858", "414141", 3, "3"),
            ordered_response(KeyOrder::Le, &[("474747", 1, b"1")]),
            receive_ack(KeyOrder::Le, "585858", "474747", 1, "1"),
            ordered_response(KeyOrder::Le, &[]),
        ]);
        let mut screen = DataQueueViewer::with_session(Some("QGPL/Q"), session);
        key(&mut screen, KeyCode::F(8));
        for c in "585858".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        for _ in 0..3 {
            key(&mut screen, KeyCode::Tab);
        }
        key(&mut screen, KeyCode::Enter);
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::F(7));
        assert_eq!(screen.viewed_candidate().as_deref(), Some("414141"));
        key(&mut screen, KeyCode::Enter);
        assert_eq!(
            screen.view.as_ref().unwrap().key_hex.as_deref(),
            Some("585858")
        );
        key(&mut screen, KeyCode::F(7));
        key(&mut screen, KeyCode::Enter);
        let requests = worker.join().unwrap();
        for r in &requests[1..] {
            let fields = l400::cl::parse_fields(&r.arguments.join(" ")).unwrap();
            assert_eq!(fields["KEYHEX"], "585858");
            assert_eq!(fields["KEYORDER"], "LE");
        }
        assert_eq!(requests[2].command, "RCVDTAQ");
        assert_eq!(requests[4].command, "RCVDTAQ");
    }
    #[test]
    fn relational_receipt_mismatch_is_uncertain_and_never_replayed() {
        for change in 0..5 {
            let mut bad = receive_ack(KeyOrder::Le, "585858", "414141", 3, "secret");
            match change {
                0 => bad.tables.clear(),
                1 => bad.tables[0].rows[0][3] = Some("414141".into()),
                2 => bad.tables[0].rows[0][4] = Some("595959".into()),
                3 => bad.tables[0].rows[0][1] = Some("other".into()),
                _ => bad.tables[0].rows[0][8] = Some("*YES".into()),
            };
            let (_root, session, worker) = server(vec![
                ordered_response(KeyOrder::Le, &[("414141", 3, b"secret")]),
                bad,
            ]);
            let mut screen = DataQueueViewer::with_session(
                Some("DSPDTAQ DTAQ(QGPL/Q) KEYHEX(585858) KEYORDER(LE)"),
                session,
            );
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
            assert_eq!(worker.join().unwrap().len(), 2);
        }
    }
    #[test]
    fn changing_comparison_without_applying_and_cancelled_receive_do_not_mutate() {
        let (_root, session, worker) = server(vec![ordered_response(
            KeyOrder::Le,
            &[("414141", 3, b"secret")],
        )]);
        let mut screen = DataQueueViewer::with_session(
            Some("DSPDTAQ DTAQ(QGPL/Q) KEYHEX(585858) KEYORDER(LE)"),
            session,
        );
        key(&mut screen, KeyCode::F(8));
        key(&mut screen, KeyCode::Tab);
        key(&mut screen, KeyCode::F(12));
        assert_eq!(screen.view.as_ref().unwrap().key_order, KeyOrder::Le);
        key(&mut screen, KeyCode::F(7));
        key(&mut screen, KeyCode::F(12));
        assert_eq!(worker.join().unwrap().len(), 1);
    }
    #[test]
    fn relational_send_targets_exact_search_key_without_applying_receive_operator() {
        let (_root, session, worker) = server(vec![
            ordered_response(KeyOrder::Le, &[("414141", 3, b"old")]),
            status("CPF0000", "sent"),
            ordered_response(
                KeyOrder::Le,
                &[("414141", 3, b"old"), ("585858", 4, "✓".as_bytes())],
            ),
        ]);
        let mut screen = DataQueueViewer::with_session(
            Some("DSPDTAQ DTAQ(QGPL/Q) KEYHEX(585858) KEYORDER(LE)"),
            session,
        );
        key(&mut screen, KeyCode::F(6));
        key(&mut screen, KeyCode::Char('✓'));
        key(&mut screen, KeyCode::Enter);
        let requests = worker.join().unwrap();
        let sent = l400::cl::parse_fields(&requests[1].arguments.join(" ")).unwrap();
        assert_eq!(requests[1].command, "SNDDTAQ");
        assert_eq!(sent["KEYHEX"], "585858");
        assert_eq!(sent["OBJID"], "id");
        assert_eq!(sent["MSG"], "✓");
        assert!(!sent.contains_key("KEYORDER"));
        assert_eq!(screen.view.as_ref().unwrap().key_order, KeyOrder::Le);
    }
}
