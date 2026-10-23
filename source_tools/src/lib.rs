//! Current-buffer SEU tools. No files, terminal I/O, execution or runtime service.
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::{
    Program,
    xref::{Position, SymbolId},
};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Continue,
    Cancel,
    Locate { row: usize, column: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub symbol: SymbolId,
    pub position: Position,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy)]
enum Format {
    Free,
    Column,
}
impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Free => "RPG-FREE1",
            Self::Column => "RPG-COLUMN1",
        }
    }
}
#[derive(Debug)]
enum Phase {
    Choose,
    Listing(Format),
    Error(String),
}

/// A bounded immutable snapshot. SEU keeps editing suspended while this is open.
/// Selecting a location additionally checks the live buffer against that snapshot.
pub struct RpgReferences {
    source: String,
    phase: Phase,
    entries: Vec<Entry>,
    visible: Vec<usize>,
    selected: usize,
    page_size: usize,
    filter: Option<SymbolId>,
}
impl RpgReferences {
    pub fn new(lines: &[String], source_type: &str) -> Result<Self, String> {
        if !source_type.eq_ignore_ascii_case("RPGLE") {
            return Err("Local symbol references support RPGLE only; RPG/SQL/other languages are not inferred".into());
        }
        let length = lines
            .iter()
            .try_fold(lines.len().saturating_sub(1), |n, s| {
                n.checked_add(s.len()).filter(|n| *n <= 65536)
            });
        if length.is_none_or(|n| n > 65536) {
            return Err("RPG reference buffer exceeds 65536 bytes".into());
        }
        Ok(Self {
            source: lines.join("\n"),
            phase: Phase::Choose,
            entries: vec![],
            visible: vec![],
            selected: 0,
            page_size: 10,
            filter: None,
        })
    }

    pub fn help(&self) -> Vec<String> {
        [
            "F21: local RPGLE symbols from the current buffer, including unsaved edits.",
            "Choose 1=RPG-FREE1 or 2=RPG-COLUMN1 explicitly; F4 chooses again.",
            "Arrows/Home/End/Page Up/Down select a declaration or direct occurrence.",
            "Tab toggles the selected exact lexical symbol / all symbols. Enter locates it.",
            "F3/F12/Esc return without changing or saving source; read-only browsing is allowed.",
            "Positions are physical source line/column. SQL and file I/O are rejected.",
            "Static direct references include unreachable code, not runtime effects or transitive aliases.",
            "F7 recorded saved-build references are separate; no installed program is queried here.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    /// Rows in source order, restricted to the exact lexical symbol when filtered.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.visible.iter().map(|i| &self.entries[*i])
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.visible.get(self.selected).map(|i| &self.entries[*i])
    }
    pub fn error(&self) -> Option<&str> {
        match &self.phase {
            Phase::Error(message) => Some(message),
            _ => None,
        }
    }
    fn analyze(&mut self, format: Format) {
        let result = match format {
            Format::Free => Program::compile(&self.source),
            Format::Column => Program::compile_fixed(&self.source),
        }
        .and_then(|p| p.cross_reference());
        self.entries.clear();
        self.visible.clear();
        self.filter = None;
        self.selected = 0;
        match result {
            Err(error) => self.phase = Phase::Error(error.to_string()),
            Ok(index) => {
                for (symbol, definition) in index.definitions {
                    self.entries.push(Entry {
                        symbol,
                        position: definition.position,
                        kind: format!("DEF/{:?}", definition.declaration),
                        detail: format!(
                            "{} {}",
                            definition.data_type.as_deref().unwrap_or("-"),
                            definition
                                .parameter_mode
                                .map_or("-".into(), |m| format!("{m:?}"))
                        ),
                    });
                }
                for reference in index.references {
                    self.entries.push(Entry {
                        symbol: reference.symbol,
                        position: reference.position,
                        kind: format!("{:?}", reference.usage),
                        detail: format!(
                            "caller={} parameter={}",
                            reference.caller.as_deref().unwrap_or("*GLOBAL"),
                            reference.parameter.as_ref().map_or("-".into(), label)
                        ),
                    });
                }
                self.entries.sort_by(|a, b| {
                    (&a.position, &a.symbol, &a.kind).cmp(&(&b.position, &b.symbol, &b.kind))
                });
                self.visible = (0..self.entries.len()).collect();
                self.phase = Phase::Listing(format);
            }
        }
    }

    pub fn handle(&mut self, key: KeyEvent, current_lines: &[String]) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Continue;
        }
        if matches!(key.code, KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc) {
            return Action::Cancel;
        }
        if key.code == KeyCode::F(4) {
            self.phase = Phase::Choose;
            self.entries.clear();
            self.visible.clear();
            self.filter = None;
            self.selected = 0;
            return Action::Continue;
        }
        if matches!(self.phase, Phase::Choose) {
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                match key.code {
                    KeyCode::Char('1') => self.analyze(Format::Free),
                    KeyCode::Char('2') => self.analyze(Format::Column),
                    _ => {}
                }
            }
            return Action::Continue;
        }
        if !matches!(self.phase, Phase::Listing(_)) {
            return Action::Continue;
        }
        let last = self.visible.len().saturating_sub(1);
        match key.code {
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = self.selected.saturating_add(1).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(self.page_size),
            KeyCode::PageDown => {
                self.selected = self.selected.saturating_add(self.page_size).min(last)
            }
            KeyCode::Tab => {
                if let Some(entry) = self.selected() {
                    let selected = self.visible[self.selected];
                    self.filter = if self.filter.is_some() {
                        None
                    } else {
                        Some(entry.symbol.clone())
                    };
                    self.visible = self
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| self.filter.as_ref().is_none_or(|f| &e.symbol == f))
                        .map(|(i, _)| i)
                        .collect();
                    self.selected = self
                        .visible
                        .iter()
                        .position(|i| *i == selected)
                        .unwrap_or(0);
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = self.selected() {
                    // Compare without allocating a second source or accepting stale coordinates.
                    let equal = self
                        .source
                        .split('\n')
                        .eq(current_lines.iter().map(String::as_str));
                    let row = entry.position.line.checked_sub(1);
                    let column = entry.position.column.checked_sub(1);
                    if equal
                        && let (Some(row), Some(column)) = (row, column)
                        && current_lines.get(row).is_some_and(|line| {
                            column <= line.len() && line.is_char_boundary(column)
                        })
                    {
                        return Action::Locate { row, column };
                    }
                    self.phase = Phase::Error(
                        "Buffer changed or position invalid; close and reopen F21".into(),
                    );
                    self.entries.clear();
                    self.visible.clear();
                }
            }
            _ => {}
        }
        Action::Continue
    }

    fn paint(&mut self, area: Rect, buffer: &mut Buffer) {
        let area = area.intersection(buffer.area);
        if area.is_empty() {
            return;
        }
        let base = Style::default().fg(Color::Green).bg(Color::Black);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                buffer[(x, y)].reset();
                buffer[(x, y)].set_style(base);
            }
        }
        let text = |buffer: &mut Buffer, row: u16, value: &str, selected: bool| {
            if row < area.height {
                let clean = value
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>();
                let style = if selected {
                    Style::default().fg(Color::Black).bg(Color::Green)
                } else {
                    base
                };
                buffer.set_stringn(area.x, area.y + row, clean, area.width as usize, style);
            }
        };
        if area.width < 40 || area.height < 10 {
            text(
                buffer,
                0,
                "RPG references require 40x10; F12 returns",
                false,
            );
            return;
        }
        text(
            buffer,
            0,
            "SEU RPG symbols - current buffer (not saved build)",
            false,
        );
        match &self.phase {
            Phase::Choose => {
                text(
                    buffer,
                    2,
                    "Choose format: 1=RPG-FREE1   2=RPG-COLUMN1",
                    false,
                );
                text(
                    buffer,
                    4,
                    "Pure typed RPG subset only. No execution or save.",
                    false,
                );
            }
            Phase::Error(message) => {
                text(buffer, 2, "No reference listing: analysis failed", false);
                text(buffer, 3, message, false);
            }
            Phase::Listing(format) => {
                self.page_size = usize::from(area.height - 7);
                text(
                    buffer,
                    1,
                    &format!(
                        "{} | {} | {}/{}",
                        format.name(),
                        self.filter.as_ref().map_or("ALL symbols".into(), label),
                        if self.visible.is_empty() {
                            0
                        } else {
                            self.selected + 1
                        },
                        self.visible.len()
                    ),
                    false,
                );
                text(
                    buffer,
                    2,
                    "Static direct references; no runtime effects",
                    false,
                );
                if let Some(e) = self.selected() {
                    text(
                        buffer,
                        3,
                        &format!("{} {}", label(&e.symbol), e.detail),
                        false,
                    );
                }
                text(buffer, 4, "Line:Col Kind             Lexical symbol", false);
                let start = self.selected / self.page_size * self.page_size;
                for (offset, e) in self.entries().skip(start).take(self.page_size).enumerate() {
                    text(
                        buffer,
                        5 + offset as u16,
                        &format!(
                            "{:>4}:{:<3} {:<16} {}",
                            e.position.line,
                            e.position.column,
                            e.kind,
                            label(&e.symbol)
                        ),
                        start + offset == self.selected,
                    );
                }
                if self.visible.is_empty() {
                    text(
                        buffer,
                        5,
                        "No declared symbols or direct occurrences",
                        false,
                    );
                }
            }
        }
        text(
            buffer,
            area.height - 1,
            "Enter=Locate Tab=Symbol/all PgUp/Dn F4=Format F12=Back",
            false,
        );
    }
}
impl Widget for &mut RpgReferences {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        self.paint(area, buffer);
    }
}
fn label(symbol: &SymbolId) -> String {
    format!(
        "{}/{}",
        symbol.procedure.as_deref().unwrap_or("*GLOBAL"),
        symbol.name
    )
}
