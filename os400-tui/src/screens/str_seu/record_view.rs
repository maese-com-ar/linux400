//! Read-only observations of the existing authenticated source record format.
use crate::{
    session::SessionContext,
    style::*,
    widgets::{
        help_bar::{CpfMessage, HelpAction, HelpBar},
        sanitize_runtime_message,
    },
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::service::{Response, ResultTable};
use ratatui::{
    Frame,
    layout::Rect,
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthChar;
#[derive(Debug, PartialEq)]
struct DateSpan {
    last: usize,
    date: Option<String>,
}
struct Snapshot {
    lines: Vec<String>,
    spans: Vec<DateSpan>,
    tracked: bool,
    max_width: usize,
}
fn date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
    {
        return false;
    }
    let (year, month, day) = (
        value[..4].parse::<u32>().unwrap(),
        value[5..7].parse::<u32>().unwrap(),
        value[8..].parse::<u32>().unwrap(),
    );
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    (1970..=9999).contains(&year) && day > 0 && day <= days
}
fn number(value: &str) -> Result<usize, String> {
    let n = value
        .parse::<usize>()
        .map_err(|_| "Invalid source record sequence")?;
    if n == 0 || n.to_string() != value {
        return Err("Noncanonical source record sequence".into());
    }
    Ok(n)
}
fn one<'a>(table: &'a ResultTable, columns: &[&str]) -> Result<&'a [Option<String>], String> {
    if table.columns != columns
        || table.rows.len() != 1
        || table.rows[0].len() != columns.len()
        || table.rows[0].iter().any(Option::is_none)
    {
        return Err("Source record document schema differs".into());
    }
    Ok(&table.rows[0])
}
fn width(text: &str) -> usize {
    let mut column = 0;
    for c in text.chars() {
        column += if c == '\t' {
            8 - column % 8
        } else if c.is_control() {
            1
        } else {
            c.width().unwrap_or(0)
        };
    }
    column
}
fn clipped(text: &str, offset: usize, limit: usize) -> String {
    let mut result = String::new();
    let mut column = 0;
    let mut previous_visible = false;
    for raw in text.chars() {
        let c = if raw.is_control() && raw != '\t' {
            '�'
        } else {
            raw
        };
        let w = if c == '\t' {
            8 - column % 8
        } else {
            c.width().unwrap_or(0)
        };
        if w == 0 {
            if previous_visible {
                result.push(c);
            }
            continue;
        }
        let end = column + w;
        if column >= offset + limit {
            break;
        }
        if end > offset {
            let overlap = end.min(offset + limit) - column.max(offset);
            previous_visible = c != '\t' && column >= offset && end <= offset + limit;
            if previous_visible {
                result.push(c);
            } else {
                result.extend(std::iter::repeat_n(' ', overlap));
            }
        } else {
            previous_visible = false;
        }
        column = end;
    }
    result
}
fn parse(response: &Response, revision: &str) -> Result<Snapshot, String> {
    if response.tables.len() != 3 {
        return Err("Source record metadata unavailable or unsupported".into());
    }
    let row = one(
        &response.tables[0],
        &["CONTENT", "REVISION", "SRCTYPE", "TEXT"],
    )?;
    let content = row[0].as_deref().unwrap();
    let observed = row[1].as_deref().unwrap();
    if observed != revision {
        return Err("Source changed; close, reload SEU and reopen records".into());
    }
    if observed.len() != 64
        || !observed
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || content.len() > 65536
        || content.contains('\0')
    {
        return Err("Invalid source record document".into());
    }
    let info = one(
        &response.tables[1],
        &[
            "RECORD_FORMAT",
            "TRACKING",
            "RECORD_COUNT",
            "SEQUENCE_POLICY",
            "DATE_ZONE",
        ],
    )?;
    let tracked = match (info[0].as_deref(), info[1].as_deref()) {
        (Some("L4SRC1"), Some("TRACKED")) => true,
        (Some("LEGACY_UTF8"), Some("LEGACY_UNKNOWN")) => false,
        _ => return Err("Unsupported source record tracking format".into()),
    };
    let count = number(info[2].as_deref().unwrap())?;
    if count > 65537
        || count != content.split('\n').count()
        || info[3].as_deref() != Some("ORDINAL_1_BASED")
        || info[4].as_deref() != Some("UTC")
    {
        return Err("Source record count or policy differs".into());
    }
    let ranges = &response.tables[2];
    if ranges.columns != ["FROM_SEQUENCE", "TO_SEQUENCE", "CHANGE_DATE"]
        || ranges.rows.is_empty()
        || ranges.rows.len() > 2042
    {
        return Err("Unsupported source date spans".into());
    }
    let mut spans: Vec<DateSpan> = Vec::new();
    let mut last = 0;
    for row in &ranges.rows {
        if row.len() != 3 {
            return Err("Incomplete source date span".into());
        }
        let first = number(row[0].as_deref().ok_or("Source sequence omitted")?)?;
        let end = number(row[1].as_deref().ok_or("Source sequence omitted")?)?;
        if first != last + 1
            || end < first
            || end > count
            || row[2].as_deref().is_some_and(|s| !date(s))
            || (!tracked && row[2].is_some())
            || spans.last().is_some_and(|s| s.date == row[2])
        {
            return Err("Invalid or noncanonical source date span".into());
        }
        spans.push(DateSpan {
            last: end,
            date: row[2].clone(),
        });
        last = end;
    }
    if last != count {
        return Err("Incomplete source record observations".into());
    }
    let lines: Vec<_> = content.split('\n').map(str::to_string).collect();
    let max_width = lines.iter().map(|s| width(s)).max().unwrap_or(0);
    Ok(Snapshot {
        lines,
        spans,
        tracked,
        max_width,
    })
}
impl Snapshot {
    fn date_at(&self, row: usize) -> &str {
        self.spans[self.spans.partition_point(|s| s.last < row + 1)]
            .date
            .as_deref()
            .unwrap_or("Unknown")
    }
}
pub(super) enum RecordAction {
    Continue,
    Cancel,
    Locate(usize),
}
pub(super) struct RecordView {
    session: SessionContext,
    file: String,
    member: String,
    revision: String,
    snapshot: Option<Snapshot>,
    row: usize,
    top: usize,
    horizontal: usize,
    visible: usize,
    goto: Option<String>,
    status: String,
}
impl RecordView {
    pub(super) fn new(
        session: SessionContext,
        file: String,
        member: String,
        revision: String,
        row: usize,
    ) -> Result<Self, String> {
        if !session.uses_runtime() {
            return Err("Source record dates require an authenticated runtime".into());
        }
        let (lib, name) = file
            .split_once('/')
            .ok_or("Explicit source LIB/FILE required")?;
        for name in [lib, name, member.as_str()] {
            l400::object::validate_object_name(name).map_err(|e| e.to_string())?;
        }
        let mut view = Self {
            session,
            file,
            member,
            revision,
            snapshot: None,
            row,
            top: 0,
            horizontal: 0,
            visible: 14,
            goto: None,
            status: String::new(),
        };
        view.refresh();
        Ok(view)
    }
    fn read(&self) -> Result<Response, String> {
        self.session.execute_runtime(
            "L400SRC",
            &[
                "OP(READ)".into(),
                format!("FILE({})", l400::cl::quote_value(&self.file)),
                format!("MBR({})", l400::cl::quote_value(&self.member)),
            ],
        )
    }
    fn query(&self) -> Result<Snapshot, String> {
        let first = self.read()?;
        let snapshot = parse(&first, &self.revision)?;
        let second = self.read()?;
        if first.tables.len() != second.tables.len()
            || first
                .tables
                .iter()
                .zip(&second.tables)
                .any(|(a, b)| a.columns != b.columns || a.rows != b.rows)
        {
            return Err("Source changed during record query; close and reload SEU".into());
        }
        Ok(snapshot)
    }
    fn refresh(&mut self) {
        self.snapshot = None;
        self.goto = None;
        match self.query() {
            Ok(snapshot) => {
                self.row = self.row.min(snapshot.lines.len() - 1);
                self.snapshot = Some(snapshot);
                self.status =
                    "Observed source records. Enter locates the selected line in SEU.".into();
            }
            Err(error) => {
                self.status = if error.starts_with("CPF") {
                    error
                } else {
                    format!("CPF0001 {error}")
                }
            }
        }
    }
    pub(super) fn help(&self) -> Vec<String> {
        vec!["Source Records is a read-only observation of the loaded source revision.".into(),"Dates are UTC observations; Unknown is preserved history, including legacy source.".into(),"Sequence is the current 1-based ordinal and changes with line order.".into(),"Arrows/Page/Home/End navigate; Left/Right pans source; F13 selects an ordinal.".into(),"F5 rechecks source/access; source changes require closing, reloading SEU and reopening.".into(),"Enter revalidates and locates the row. F3/F12 returns without saving or compiling.".into()]
    }
    pub(super) fn render(&mut self, f: &mut Frame) {
        let area = crate::screens::screen_area(f);
        super::classic::title(f, area, "STRSEU", "Source Records");
        super::classic::line(
            f,
            area,
            2,
            2,
            format!("{}({})", self.file, self.member),
            STYLE_NORMAL,
        );
        self.visible = usize::from(area.height.saturating_sub(10)).max(1);
        if let Some(snapshot) = &self.snapshot {
            super::classic::line(
                f,
                area,
                3,
                2,
                if snapshot.tracked {
                    "TRACKED | UTC observed dates | ordinal sequences"
                } else {
                    "LEGACY: dates unknown | UTC | ordinal sequences"
                },
                STYLE_NORMAL,
            );
            super::classic::line(
                f,
                area,
                4,
                2,
                format!(
                    "  Seq.  Change date   Source (column {})",
                    self.horizontal + 1
                ),
                STYLE_NORMAL,
            );
            if self.row < self.top {
                self.top = self.row;
            } else if self.row >= self.top + self.visible {
                self.top = self.row + 1 - self.visible;
            }
            for (i, line) in snapshot
                .lines
                .iter()
                .enumerate()
                .skip(self.top)
                .take(self.visible)
            {
                let text = format!(
                    "{:>6}  {:10}  {}",
                    i + 1,
                    snapshot.date_at(i),
                    clipped(
                        line,
                        self.horizontal,
                        usize::from(area.width.saturating_sub(24))
                    )
                );
                f.render_widget(
                    Paragraph::new(text).style(if i == self.row {
                        STYLE_INPUT_ACTIVE
                    } else {
                        STYLE_NORMAL
                    }),
                    Rect::new(
                        area.x + 2,
                        area.y + 5 + (i - self.top) as u16,
                        area.width.saturating_sub(4),
                        1,
                    ),
                );
            }
            if let Some(input) = &self.goto {
                super::classic::line(
                    f,
                    area,
                    area.height.saturating_sub(5),
                    2,
                    format!("Sequence> {input}"),
                    STYLE_INPUT_ACTIVE,
                );
                f.set_cursor_position((
                    area.x + 12 + input.len() as u16,
                    area.y + area.height.saturating_sub(5),
                ));
            } else {
                super::classic::line(
                    f,
                    area,
                    area.height.saturating_sub(5),
                    2,
                    format!(
                        "Record {}/{} | Unknown means no recorded date",
                        self.row + 1,
                        snapshot.lines.len()
                    ),
                    STYLE_NORMAL,
                );
            }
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
                HelpAction::new("Enter", "Locate"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F13", "Sequence"),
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
    pub(super) fn handle(&mut self, key: KeyEvent) -> RecordAction {
        if let Some(input) = &mut self.goto {
            match key.code {
                KeyCode::F(3) => return RecordAction::Cancel,
                KeyCode::F(12) | KeyCode::Esc => self.goto = None,
                KeyCode::Backspace => {
                    input.pop();
                }
                KeyCode::Char(c)
                    if c.is_ascii_digit()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && input.len() < 6 =>
                {
                    input.push(c)
                }
                KeyCode::Enter => {
                    let count = self.snapshot.as_ref().map_or(0, |s| s.lines.len());
                    match input.parse::<usize>() {
                        Ok(n) if n > 0 && n <= count => {
                            self.row = n - 1;
                            self.goto = None;
                            self.status = "Observed source records.".into();
                        }
                        _ => self.status = format!("CPF0006 Sequence must be 1..{count}"),
                    }
                }
                _ => {}
            }
            return RecordAction::Continue;
        }
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return RecordAction::Cancel,
            KeyCode::F(5) => self.refresh(),
            KeyCode::Enter if self.snapshot.is_some() => {
                self.refresh();
                if self.snapshot.is_some() {
                    return RecordAction::Locate(self.row);
                }
            }
            _ => {
                if let Some(snapshot) = &self.snapshot {
                    let last = snapshot.lines.len() - 1;
                    match key.code {
                        KeyCode::Up => self.row = self.row.saturating_sub(1),
                        KeyCode::Down => self.row = (self.row + 1).min(last),
                        KeyCode::PageUp => self.row = self.row.saturating_sub(self.visible),
                        KeyCode::PageDown => self.row = (self.row + self.visible).min(last),
                        KeyCode::Home => self.row = 0,
                        KeyCode::End => self.row = last,
                        KeyCode::Left => self.horizontal = self.horizontal.saturating_sub(8),
                        KeyCode::Right => {
                            self.horizontal =
                                (self.horizontal + 8).min(snapshot.max_width.saturating_sub(1))
                        }
                        KeyCode::F(13) => self.goto = Some(String::new()),
                        _ => {}
                    }
                }
            }
        }
        RecordAction::Continue
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn response() -> Response {
        Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![
                ResultTable {
                    columns: ["CONTENT", "REVISION", "SRCTYPE", "TEXT"]
                        .map(str::to_string)
                        .to_vec(),
                    rows: vec![vec![
                        Some("a\nb\n".into()),
                        Some("a".repeat(64)),
                        Some("C".into()),
                        Some("".into()),
                    ]],
                },
                ResultTable {
                    columns: [
                        "RECORD_FORMAT",
                        "TRACKING",
                        "RECORD_COUNT",
                        "SEQUENCE_POLICY",
                        "DATE_ZONE",
                    ]
                    .map(str::to_string)
                    .to_vec(),
                    rows: vec![
                        vec!["L4SRC1", "TRACKED", "3", "ORDINAL_1_BASED", "UTC"]
                            .into_iter()
                            .map(|v| Some(v.into()))
                            .collect(),
                    ],
                },
                ResultTable {
                    columns: ["FROM_SEQUENCE", "TO_SEQUENCE", "CHANGE_DATE"]
                        .map(str::to_string)
                        .to_vec(),
                    rows: vec![
                        vec![
                            Some("1".into()),
                            Some("2".into()),
                            Some("2024-02-29".into()),
                        ],
                        vec![Some("3".into()), Some("3".into()), None],
                    ],
                },
            ],
        }
    }
    #[test]
    fn tracked_and_legacy_observations_preserve_unknowns_and_index_spans() {
        let mut r = response();
        let s = parse(&r, &"a".repeat(64)).unwrap();
        assert!(s.tracked);
        assert_eq!(s.date_at(1), "2024-02-29");
        assert_eq!(s.date_at(2), "Unknown");
        r.tables[1].rows[0][0] = Some("LEGACY_UTF8".into());
        r.tables[1].rows[0][1] = Some("LEGACY_UNKNOWN".into());
        assert!(parse(&r, &"a".repeat(64)).is_err());
        r.tables[2].rows = vec![vec![Some("1".into()), Some("3".into()), None]];
        assert!(!parse(&r, &"a".repeat(64)).unwrap().tracked);
    }
    #[test]
    fn stale_missing_unsupported_and_noncanonical_data_are_refused() {
        let r = response();
        assert!(parse(&r, &"b".repeat(64)).is_err());
        for i in 0..3 {
            let mut bad = response();
            bad.tables.remove(i);
            assert!(parse(&bad, &"a".repeat(64)).is_err());
        }
        for (value, col) in [
            ("04", 2),
            ("4", 2),
            ("LOCAL", 4),
            ("STABLE", 3),
            ("FUTURE", 0),
        ] {
            let mut bad = response();
            bad.tables[1].rows[0][col] = Some(value.into());
            assert!(parse(&bad, &"a".repeat(64)).is_err());
        }
        for d in [
            "2023-02-29",
            "2024-13-01",
            "1969-12-31",
            "2024-02-3",
            "",
            "２０２４-02-29",
        ] {
            let mut bad = response();
            bad.tables[2].rows[0][2] = Some(d.into());
            assert!(parse(&bad, &"a".repeat(64)).is_err(), "{d}");
        }
    }
    #[test]
    fn gaps_overlaps_null_sequences_and_duplicate_runs_are_not_inferred() {
        for value in [None, Some("0"), Some("2"), Some("4"), Some("01")] {
            let mut bad = response();
            bad.tables[2].rows[1][0] = value.map(str::to_string);
            assert!(parse(&bad, &"a".repeat(64)).is_err());
        }
        let mut bad = response();
        bad.tables[2].rows[1][2] = Some("2024-02-29".into());
        assert!(parse(&bad, &"a".repeat(64)).is_err());
        let mut bad = response();
        bad.tables[2].rows.pop();
        assert!(parse(&bad, &"a".repeat(64)).is_err());
    }
    #[test]
    fn display_clipping_expands_tabs_and_cannot_emit_control_sequences() {
        assert_eq!(clipped("a\tb", 0, 9), "a       b");
        assert_eq!(clipped("a界b", 2, 2), " b");
        assert_eq!(clipped("e\u{301}x", 0, 1), "e\u{301}");
        let text = clipped("\x1b[2J\r", 0, 20);
        assert_eq!(text, "�[2J�");
        assert!(!text.chars().any(char::is_control));
        assert_eq!(width("a\tb"), 9);
    }
}
