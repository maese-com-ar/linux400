//! Current-buffer SEU tools and cooperative pure-RPG debugger.
//! No files, terminal I/O or installed runtime service.
pub mod build;
pub mod compiler;
pub mod debugger;
pub mod multifile;
pub mod native_refs;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::{
    Program,
    xref::{Position, ResourceId, ResourceKind, SymbolId, Usage},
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

/// A source symbol and a file/cursor never share a navigation/filter identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntryIdentity {
    Symbol(SymbolId),
    Resource(ResourceId),
}
impl EntryIdentity {
    pub fn label(&self) -> String {
        match self {
            Self::Symbol(symbol) => symbol_label(symbol),
            Self::Resource(resource) => format!(
                "{}/{}",
                match resource.kind {
                    ResourceKind::File => "FILE",
                    ResourceKind::Cursor => "CURSOR",
                },
                resource.name
            ),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub identity: EntryIdentity,
    pub position: Position,
    pub kind: String,
    pub detail: String,
}

impl Entry {
    pub fn symbol(&self) -> Option<&SymbolId> {
        match &self.identity {
            EntryIdentity::Symbol(s) => Some(s),
            _ => None,
        }
    }
    pub fn resource(&self) -> Option<&ResourceId> {
        match &self.identity {
            EntryIdentity::Resource(r) => Some(r),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy)]
enum Format {
    Free,
    Column,
    Sql,
    RecordIo,
    SqlRecordIo,
}
impl Format {
    fn name(self) -> &'static str {
        match self {
            Self::Free => "RPG-FREE1",
            Self::Column => "RPG-COLUMN1",
            Self::Sql => "RPG SQL",
            Self::RecordIo => "RPG record I/O",
            Self::SqlRecordIo => "RPG SQL + I/O",
        }
    }
}
#[derive(Debug)]
enum Phase {
    Choose,
    Listing(Format),
    Error {
        message: String,
        position: Option<(usize, usize)>,
    },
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
    filter: Option<EntryIdentity>,
}
impl RpgReferences {
    pub fn new(lines: &[String], source_type: &str) -> Result<Self, String> {
        if !["RPGLE", "SQLRPGLE"]
            .iter()
            .any(|kind| source_type.eq_ignore_ascii_case(kind))
        {
            return Err(
                "Local RPG source references support RPGLE/SQLRPGLE; choose a profile explicitly"
                    .into(),
            );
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
            "F21: RPGLE/SQLRPGLE references from the current buffer, including unsaved edits.",
            "Choose explicitly: 1=RPG free, 2=RPG columns, 3=RPG SQL, 4=RPG record I/O, 5=RPG SQL + I/O.",
            "F4 chooses again. Member type never selects a profile or starts execution.",
            "Arrows/Home/End/Page Up/Down select a declaration or direct occurrence.",
            "Tab toggles exact symbol/resource identity / all references. Enter locates the source token.",
            "F3/F12/Esc return without changing or saving source; read-only browsing is allowed.",
            "Positions are physical source line/column; wrong profiles fail without partial rows.",
            "On an analysis error, Enter locates its source line after checking the current buffer.",
            "Error columns on Unicode/tab lines are line-only, matching the installed diagnostic policy.",
            "FILE/name, CURSOR/name and scope/name are different filter identities.",
            "Cursor parameters bind at DECLARE; SQL outputs are conditional, not runtime effects.",
            "Static direct references include unreachable code, not runtime effects or transitive aliases.",
            "F7 recorded saved-build references are separate; no installed program is queried here.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    /// Rows in source order, restricted to the exact symbol/resource when filtered.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.visible.iter().map(|i| &self.entries[*i])
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.visible.get(self.selected).map(|i| &self.entries[*i])
    }
    pub fn error(&self) -> Option<&str> {
        match &self.phase {
            Phase::Error { message, .. } => Some(message),
            _ => None,
        }
    }
    fn analyze(&mut self, format: Format) {
        let result = match format {
            Format::Free => Program::compile(&self.source).and_then(|p| p.cross_reference()),
            Format::Column => {
                Program::compile_fixed(&self.source).and_then(|p| p.cross_reference())
            }
            Format::Sql => l400_rpg_frontend::sql::SqlProgram::precompile(&self.source)
                .and_then(|p| p.cross_reference()),
            Format::RecordIo => l400_rpg_frontend::io::IoProgram::compile(&self.source)
                .and_then(|p| p.cross_reference()),
            Format::SqlRecordIo => {
                l400_rpg_frontend::sql::SqlProgram::precompile_with_records(&self.source)
                    .and_then(|p| p.cross_reference())
            }
        };
        self.entries.clear();
        self.visible.clear();
        self.filter = None;
        self.selected = 0;
        match result {
            Err(error) => {
                self.phase = Phase::Error {
                    message: error.to_string(),
                    position: Some((error.line, error.column)),
                }
            }
            Ok(index) => {
                for (symbol, definition) in index.definitions {
                    self.entries.push(Entry {
                        identity: EntryIdentity::Symbol(symbol),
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
                        identity: EntryIdentity::Symbol(reference.symbol),
                        position: reference.position,
                        kind: format!("{:?}", reference.usage),
                        detail: format!(
                            "caller={} parameter={}{}",
                            reference.caller.as_deref().unwrap_or("*GLOBAL"),
                            reference
                                .parameter
                                .as_ref()
                                .map_or("-".into(), symbol_label),
                            match reference.usage {
                                Usage::CursorInput | Usage::CursorNullInput =>
                                    " | DECLARE binding, read at OPEN",
                                Usage::SqlOutput | Usage::SqlNullOutput =>
                                    " | conditional SQL output",
                                Usage::RecordInput => " | whole DS record source",
                                Usage::RecordOutput => " | whole DS record destination",
                                _ => "",
                            }
                        ),
                    });
                }
                for (resource, definition) in index.resources {
                    let kind = format!("DEF/{:?}", resource.kind);
                    self.entries.push(Entry {
                        identity: EntryIdentity::Resource(resource),
                        position: definition.position,
                        kind,
                        detail: "source resource, not installed object".into(),
                    });
                }
                for reference in index.resource_references {
                    self.entries.push(Entry {
                        identity: EntryIdentity::Resource(reference.resource),
                        position: reference.position,
                        kind: format!("RES/{:?}", reference.usage),
                        detail: format!(
                            "caller={} | source resource occurrence",
                            reference.caller.as_deref().unwrap_or("*GLOBAL")
                        ),
                    });
                }
                self.entries.sort_by(|a, b| {
                    (&a.position, &a.identity, &a.kind).cmp(&(&b.position, &b.identity, &b.kind))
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
                    KeyCode::Char('3') => self.analyze(Format::Sql),
                    KeyCode::Char('4') => self.analyze(Format::RecordIo),
                    KeyCode::Char('5') => self.analyze(Format::SqlRecordIo),
                    _ => {}
                }
            }
            return Action::Continue;
        }
        if let Phase::Error {
            position: Some((line, column)),
            ..
        } = &self.phase
        {
            if key.code == KeyCode::Enter {
                return self.locate_error(current_lines, *line, *column);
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
                        Some(entry.identity.clone())
                    };
                    self.visible = self
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| self.filter.as_ref().is_none_or(|f| &e.identity == f))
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
                    self.phase = Phase::Error {
                        message: "Buffer changed or position invalid; close and reopen F21".into(),
                        position: None,
                    };
                    self.entries.clear();
                    self.visible.clear();
                }
            }
            _ => {}
        }
        Action::Continue
    }

    fn locate_error(&mut self, current: &[String], line: usize, column: usize) -> Action {
        if self
            .source
            .split('\n')
            .eq(current.iter().map(String::as_str))
            && let Some(row) = line.checked_sub(1)
            && let Some(text) = current.get(row)
        {
            // Same conservative rule as STRSEU's installed compiler diagnostics.
            // Never guess a compiler/display column on Unicode or tabbed lines.
            let column = column
                .checked_sub(1)
                .filter(|c| text.is_ascii() && !text.contains('\t') && *c <= text.len())
                .unwrap_or(0);
            return Action::Locate { row, column };
        }
        self.phase = Phase::Error {
            message: "Buffer changed or position invalid; close and reopen F21".into(),
            position: None,
        };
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
        text(buffer, 0, "SEU RPG references - current buffer", false);
        match &self.phase {
            Phase::Choose => {
                text(buffer, 1, "Choose format / profile:", false);
                text(buffer, 2, "1=RPG free    2=RPG columns", false);
                text(buffer, 3, "3=RPG SQL     4=RPG record I/O", false);
                text(buffer, 4, "5=RPG SQL + record I/O", false);
                text(buffer, 6, "Choose profile; source is never run.", false);
            }
            Phase::Error { message, position } => {
                text(buffer, 2, "No reference listing: analysis failed", false);
                text(buffer, 3, message, false);
                if position.is_some() {
                    text(
                        buffer,
                        5,
                        "Enter locates the error; F4 chooses again",
                        false,
                    );
                }
            }
            Phase::Listing(format) => {
                self.page_size = usize::from(area.height - 7);
                text(
                    buffer,
                    1,
                    &format!(
                        "{} | {} | {}/{}",
                        format.name(),
                        self.filter
                            .as_ref()
                            .map_or("ALL references".into(), EntryIdentity::label),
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
                        &format!("{} {}", e.identity.label(), e.detail),
                        false,
                    );
                }
                text(buffer, 4, "Line:Col Kind             Reference", false);
                let start = self.selected / self.page_size * self.page_size;
                for (offset, e) in self.entries().skip(start).take(self.page_size).enumerate() {
                    text(
                        buffer,
                        5 + offset as u16,
                        &format!(
                            "{:>4}:{:<3} {:<16.16} {}",
                            e.position.line,
                            e.position.column,
                            e.kind,
                            e.identity.label()
                        ),
                        start + offset == self.selected,
                    );
                }
                if self.visible.is_empty() {
                    text(
                        buffer,
                        5,
                        "No declared symbols/resources or occurrences",
                        false,
                    );
                }
            }
        }
        text(
            buffer,
            area.height - 1,
            "Enter=Locate Tab=Filter F4=Pick F12=Back",
            false,
        );
    }
}
impl Widget for &mut RpgReferences {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        self.paint(area, buffer);
    }
}
fn symbol_label(symbol: &SymbolId) -> String {
    format!(
        "{}/{}",
        symbol.procedure.as_deref().unwrap_or("*GLOBAL"),
        symbol.name
    )
}

pub mod source_refs;
