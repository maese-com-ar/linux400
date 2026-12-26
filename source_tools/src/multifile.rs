//! Multi-file references over sealed build snapshots; no inferred filesystem access.
use crate::{
    build::{Content, Receipt, Revision, Verified},
    native_refs::Error,
};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    widgets::Widget,
};
use std::collections::BTreeMap;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Declaration,
    Call,
    Target,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub file: String,
    pub build: Revision,
    pub revision: Revision,
    pub row: usize,
    pub column: usize,
    pub byte_offset: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Ready,
    Unmapped,
    InvalidPosition,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    External(String),
    Local {
        unit: String,
        name: String,
    },
    Opaque {
        unit: String,
        alias: String,
        line: usize,
        column: usize,
        kind: Kind,
    },
}
impl Identity {
    fn label(&self) -> String {
        match self {
            Self::External(n) => n.clone(),
            Self::Local { unit, name } => format!("{unit}/{name}"),
            Self::Opaque {
                unit, line, column, ..
            } => format!("{unit}/*OPAQUE/{line}:{column}"),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub identity: Identity,
    pub unit: String,
    pub symbol: String,
    pub kind: Kind,
    pub alias: String,
    pub line: usize,
    pub column: usize,
    pub line_only: bool,
    pub availability: Availability,
    target: Option<Target>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Continue,
    Cancel,
    Locate(Target),
}
struct Snapshot {
    text: String,
    starts: Vec<usize>,
    revision: Revision,
}
impl Snapshot {
    fn new(text: &[u8]) -> Result<Self, Error> {
        if text.len() > 2 * 1024 * 1024
            || !text.iter().all(|b| {
                b.is_ascii() && (*b >= 32 && *b <= 126 || matches!(b, b'\n' | b'\r' | b'\t'))
            })
            || text
                .iter()
                .enumerate()
                .any(|(i, b)| *b == b'\r' && text.get(i + 1) != Some(&b'\n'))
        {
            return Err(Error(
                "Navigation snapshots require ASCII with LF/CRLF, within2MiB".into(),
            ));
        }
        let mut starts = vec![0];
        for (i, b) in text.iter().enumerate() {
            if *b == b'\n' {
                starts.push(i + 1);
                if starts.len() > 65536 {
                    return Err(Error("Snapshot exceeds65536lines".into()));
                }
            }
        }
        Ok(Self {
            text: std::str::from_utf8(text).unwrap().into(),
            starts,
            revision: Revision::of(text),
        })
    }
    fn line(&self, row: usize) -> Option<&str> {
        let start = *self.starts.get(row)?;
        let mut end = self.starts.get(row + 1).map_or(self.text.len(), |n| n - 1);
        if end > start && self.text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        self.text.get(start..end)
    }
    fn offset(&self, line: usize, column: usize) -> Option<usize> {
        let row = line.checked_sub(1)?;
        let col = column.checked_sub(1)?;
        let text = self.line(row)?;
        if col > text.len() {
            None
        } else {
            Some(self.starts[row] + col)
        }
    }
}
pub struct References {
    receipt: Receipt,
    build_revision: Revision,
    snapshots: BTreeMap<String, Snapshot>,
    entries: Vec<Entry>,
    visible: Vec<usize>,
    selected: usize,
    page: usize,
    filter: Option<Identity>,
    history: Vec<Target>,
    error: Option<String>,
}
impl References {
    pub fn new(build: &Verified<'_>) -> Result<Self, Error> {
        let receipt = build.receipt().clone();
        let mut snapshots = BTreeMap::new();
        let mut bytes = 0usize;
        let mut lines = 0usize;
        for id in receipt.aliases().values() {
            if !snapshots.contains_key(id) {
                let text = build.content(id)?;
                bytes += text.len();
                if bytes > 8 * 1024 * 1024 {
                    return Err(Error("Snapshot set exceeds8MiB".into()));
                }
                let snapshot = Snapshot::new(text)?;
                lines += snapshot.starts.len();
                if lines > 262144 {
                    return Err(Error("Snapshot set line budget exceeded".into()));
                }
                snapshots.insert(id.clone(), snapshot);
            }
        }
        let build_revision = receipt.revision();
        let mut out = Self {
            receipt,
            build_revision,
            snapshots,
            entries: vec![],
            visible: vec![],
            selected: 0,
            page: 10,
            filter: None,
            history: vec![],
            error: None,
        };
        for unit in build.source_units()? {
            // A defined node is not necessarily static: auxiliary linkage owns identity.
            let mut linkage = BTreeMap::new();
            for d in unit.declarations() {
                if let Some(name) = d.name.as_deref() {
                    linkage
                        .entry(name)
                        .and_modify(|found: &mut Option<bool>| {
                            if *found != Some(d.local) {
                                *found = None;
                            }
                        })
                        .or_insert(Some(d.local));
                }
            }

            for d in unit.declarations() {
                out.push(
                    unit.label(),
                    d.name.as_deref().unwrap_or("*OPAQUE"),
                    Kind::Declaration,
                    &d.file,
                    d.line,
                    1,
                    true,
                    Some(d.local),
                )?;
            }
            for call in unit.calls() {
                let name = unit.nodes()[&call.target]
                    .name
                    .as_deref()
                    .unwrap_or("*INDIRECT");
                out.push(
                    unit.label(),
                    name,
                    Kind::Call,
                    &call.location.file,
                    call.location.line,
                    call.location.column,
                    false,
                    linkage.get(name).copied().flatten(),
                )?;
            }
            for node in unit.nodes().values() {
                if let Some(at) = &node.location {
                    out.push(
                        unit.label(),
                        node.name.as_deref().unwrap_or("*INDIRECT"),
                        Kind::Target,
                        &at.file,
                        at.line,
                        at.column,
                        false,
                        node.name
                            .as_deref()
                            .and_then(|name| linkage.get(name).copied().flatten()),
                    )?;
                }
            }
        }
        out.entries.sort_by(|a, b| {
            (&a.unit, &a.alias, a.line, a.column, a.kind, &a.symbol)
                .cmp(&(&b.unit, &b.alias, b.line, b.column, b.kind, &b.symbol))
        });
        out.visible = (0..out.entries.len()).collect();
        Ok(out)
    }
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        unit: &str,
        symbol: &str,
        kind: Kind,
        alias: &str,
        line: usize,
        column: usize,
        line_only: bool,
        local: Option<bool>,
    ) -> Result<(), Error> {
        if self.entries.len() == 65536 {
            return Err(Error("Reference view exceeds65536rows".into()));
        }
        let id = self.receipt.aliases().get(alias);
        let target = id.and_then(|id| {
            let snapshot = &self.snapshots[id];
            snapshot.offset(line, column).map(|offset| Target {
                file: id.clone(),
                build: self.build_revision,
                revision: snapshot.revision,
                row: line - 1,
                column: column - 1,
                byte_offset: offset,
            })
        });
        let availability = if id.is_none() {
            Availability::Unmapped
        } else if target.is_none() {
            Availability::InvalidPosition
        } else {
            Availability::Ready
        };
        let identity = if symbol.starts_with('*') || local.is_none() {
            Identity::Opaque {
                unit: unit.into(),
                alias: alias.into(),
                line,
                column,
                kind,
            }
        } else if local == Some(true) {
            Identity::Local {
                unit: unit.into(),
                name: symbol.into(),
            }
        } else {
            Identity::External(symbol.into())
        };
        self.entries.push(Entry {
            identity,
            unit: unit.into(),
            symbol: symbol.into(),
            kind,
            alias: alias.into(),
            line,
            column,
            line_only,
            availability,
            target,
        });
        Ok(())
    }
    pub fn receipt(&self) -> &Receipt {
        &self.receipt
    }
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.visible.iter().map(|i| &self.entries[*i])
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.visible.get(self.selected).map(|i| &self.entries[*i])
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn select(&mut self, index: usize) -> Result<(), Error> {
        if index >= self.visible.len() {
            return Err(Error("Reference row out of range".into()));
        }
        self.selected = index;
        Ok(())
    }
    pub fn open(&self, target: &Target) -> Option<&str> {
        let s = self.snapshots.get(&target.file)?;
        if target.build != self.build_revision
            || target.revision != s.revision
            || s.offset(target.row.checked_add(1)?, target.column.checked_add(1)?)
                != Some(target.byte_offset)
        {
            None
        } else {
            Some(&s.text)
        }
    }
    /// The host supplies a fresh complete byte set before each jump; this does not watch disk.
    pub fn locate(&mut self, current: &[Content<'_>]) -> Result<Target, Error> {
        self.receipt.verify(current)?;
        let target = self
            .selected()
            .and_then(|e| e.target.clone())
            .ok_or_else(|| Error("Reference has no mapped valid snapshot position".into()))?;
        if self.history.last() != Some(&target) {
            self.history.push(target.clone());
            if self.history.len() > 128 {
                self.history.remove(0);
            }
        }
        self.error = None;
        Ok(target)
    }
    pub fn back(&mut self, current: &[Content<'_>]) -> Result<Target, Error> {
        self.receipt.verify(current)?;
        if self.history.len() < 2 {
            return Err(Error("No previous source location".into()));
        }
        self.history.pop();
        self.error = None;
        Ok(self.history.last().unwrap().clone())
    }
    pub fn handle(&mut self, key: KeyEvent, current: &[Content<'_>]) -> Action {
        if key.kind == KeyEventKind::Release {
            return Action::Continue;
        }
        if matches!(key.code, KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc) {
            return Action::Cancel;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Action::Continue;
        }
        let last = self.visible.len().saturating_sub(1);
        match key.code {
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = (self.selected + 1).min(last),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = last,
            KeyCode::PageUp => self.selected = self.selected.saturating_sub(self.page),
            KeyCode::PageDown => self.selected = (self.selected + self.page).min(last),
            KeyCode::Tab => {
                let current = self.visible.get(self.selected).copied();
                self.filter = if self.filter.is_none() {
                    self.selected().map(|e| e.identity.clone())
                } else {
                    None
                };
                self.visible = self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| self.filter.as_ref().is_none_or(|s| s == &e.identity))
                    .map(|(i, _)| i)
                    .collect();
                self.selected = self
                    .visible
                    .iter()
                    .position(|id| Some(*id) == current)
                    .unwrap_or(0);
            }
            KeyCode::Enter | KeyCode::Backspace => {
                let result = if key.code == KeyCode::Enter {
                    self.locate(current)
                } else {
                    self.back(current)
                };
                match result {
                    Ok(t) => return Action::Locate(t),
                    Err(e) => self.error = Some(e.to_string()),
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
                buffer.set_stringn(
                    area.x,
                    area.y + row,
                    clean,
                    area.width as usize,
                    if selected {
                        Style::default().fg(Color::Black).bg(Color::Green)
                    } else {
                        base
                    },
                );
            }
        };
        if area.width < 50 || area.height < 10 {
            text(
                buffer,
                0,
                "Build references require50x10; F12 returns",
                false,
            );
            return;
        }
        let revision = self.build_revision.hex();
        text(
            buffer,
            0,
            &format!("Build {} {}", self.receipt.name(), &revision[..12]),
            false,
        );
        text(
            buffer,
            1,
            &format!(
                "References {} / {}  filter={}",
                self.selected + usize::from(!self.visible.is_empty()),
                self.visible.len(),
                self.filter
                    .as_ref()
                    .map(Identity::label)
                    .unwrap_or("ALL".into())
            ),
            false,
        );
        self.page = (area.height as usize - 7).max(1);
        let start = self.selected / self.page * self.page;
        for (n, e) in self.visible.iter().skip(start).take(self.page).enumerate() {
            let row = &self.entries[*e];
            text(
                buffer,
                n as u16 + 2,
                &format!(
                    "{} {:12} {:?} {}:{}:{} {:?}",
                    row.unit,
                    row.symbol,
                    row.kind,
                    row.alias,
                    row.line,
                    row.column,
                    row.availability
                ),
                start + n == self.selected,
            );
        }
        let info = area.height - 4;
        if let Some(entry) = self.selected() {
            if let Some(t) = &entry.target {
                let source = &self.snapshots[&t.file];
                text(
                    buffer,
                    info,
                    &format!(
                        "{} row{} byte-column{}{}",
                        t.file,
                        t.row + 1,
                        t.column + 1,
                        if entry.line_only { " (line only)" } else { "" }
                    ),
                    false,
                );
                text(buffer, info + 1, source.line(t.row).unwrap_or(""), false);
            } else {
                text(
                    buffer,
                    info,
                    "Unmapped or invalid position; no file will be opened",
                    false,
                );
            }
        }
        text(
            buffer,
            area.height - 2,
            self.error
                .as_deref()
                .unwrap_or("Enter=locate  Backspace=back  Tab=exact symbol  Pg=page"),
            false,
        );
        text(
            buffer,
            area.height - 1,
            "F12=return; each jump checks all build bytes",
            false,
        );
    }
}
impl Widget for &mut References {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        self.paint(area, buffer);
    }
}
