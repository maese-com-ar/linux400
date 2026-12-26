use super::{Control, Stop, invalid};
use crate::display_transport::channel::{
    DisplayEvent as Event, DisplayFrame as Frame, DisplayInput as Input,
};
use l400_rpg_frontend::native::inspection::{MAX_CELLS, MAX_POINTS, MAX_VALUES, PROTOCOL};
use std::{collections::BTreeSet, io};

pub(super) const HELP: &str = "Native RPG inspection. The arrow marks the next statement in the captured source. F6 runs one statement. F5 continues to the next breakpoint or return. F9 toggles a breakpoint on the current line for this invocation. PgUp and PgDn review the current lexical scope. Values are read-only. F12 stops this invocation. The CALL time limit continues to apply while stopped.";
const ROWS: usize = 12;

pub(super) struct Panel<'a> {
    program: &'a str,
    job: &'a str,
    stop: &'a Stop,
    context: [String; 3],
    rows: Vec<String>,
}

fn ascii(s: &str) -> String {
    s.chars().flat_map(char::escape_default).collect()
}

fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 65
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
}

fn screen_line(text: impl AsRef<str>) -> String {
    let mut row: String = text
        .as_ref()
        .chars()
        .map(|c| {
            if c == ' ' || c.is_ascii_graphic() {
                c
            } else {
                '?'
            }
        })
        .take(80)
        .collect();
    row.extend(std::iter::repeat_n(' ', 80 - row.len()));
    row
}

impl<'a> Panel<'a> {
    pub(super) fn new(
        program: &'a str,
        job: &'a str,
        source: &str,
        stop: &'a Stop,
    ) -> io::Result<Self> {
        if stop.version != PROTOCOL
            || stop.line == 0
            || stop.column == 0
            || stop.variables.len() > MAX_CELLS
            || (stop.procedure != "*MAIN" && !name(&stop.procedure))
        {
            return Err(invalid("Invalid native source position or lexical scope"));
        }
        let lines = source.lines().collect::<Vec<_>>();
        let next = lines
            .get(stop.line - 1)
            .ok_or_else(|| invalid("Invalid native source line"))?;
        if stop.column > next.len().saturating_add(1) {
            return Err(invalid("Invalid native source column"));
        }
        let context = std::array::from_fn(|i| {
            let line = stop.line - 1 + i;
            let Some(text) = line.checked_sub(1).and_then(|n| lines.get(n)) else {
                return String::new();
            };
            let mark = if i == 1 { "->" } else { "  " };
            let shift = if i == 1 {
                stop.column.saturating_sub(45)
            } else {
                0
            };
            let start = shift.min(text.len());
            let fragment = &text[text.floor_char_boundary(start)..];
            let more = if shift == 0 { " " } else { "<" };
            let mut visible = ascii(fragment);
            if visible.len() > 68 {
                visible.truncate(67);
                visible.push('>');
            }
            format!("{mark} {line:5} {more}{visible}")
        });
        let mut rows = Vec::new();
        let mut bytes = 0;
        let mut names = BTreeSet::new();
        for cell in &stop.variables {
            bytes += cell.value.len();
            if !name(&cell.name)
                || !names.insert(&cell.name)
                || cell.kind.is_empty()
                || cell.kind.len() > 24
                || !cell
                    .kind
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"(),".contains(&b))
                || cell.value.len() > 4096
                || bytes > MAX_VALUES
            {
                return Err(invalid("Unexpected or oversized RPG cell"));
            }
            let value = ascii(&cell.value);
            let value = if cell.kind.starts_with("CHAR(") {
                format!("'{value}'")
            } else {
                value
            };
            let text = format!("{:<19} {:<16} {}", cell.name, cell.kind, value);
            for (part, chunk) in text.as_bytes().chunks(74).enumerate() {
                rows.push(format!(
                    "{}{}",
                    if part == 0 { "  " } else { "  + " },
                    std::str::from_utf8(chunk).map_err(invalid)?
                ));
            }
        }
        if rows.is_empty() {
            rows.push("  No variables in scope.".into());
        }
        Ok(Self {
            program,
            job,
            stop,
            context,
            rows,
        })
    }

    fn pages(&self) -> usize {
        self.rows.len().div_ceil(ROWS)
    }

    pub(super) fn frame(&self, page: usize, control: &Control, status: &str) -> Frame {
        let mut lines = vec![" ".repeat(80); 24];
        lines[0] = screen_line("                            Native RPG Debug");
        lines[1] = screen_line(format!(" Program  {:<23} Job  {} ", self.program, self.job));
        lines[2] = screen_line(format!(" Scope    {}", self.stop.procedure));
        lines[3] = screen_line(format!(
            " Stop {:3}    Line {:5}    Column {:5}    Breakpoint {}     Page {}/{}",
            self.stop.sequence,
            self.stop.line,
            self.stop.column,
            if control.points.contains(&self.stop.line) {
                "YES"
            } else {
                "NO "
            },
            page + 1,
            self.pages()
        ));
        for (idx, text) in self.context.iter().enumerate() {
            lines[5 + idx] = screen_line(text);
        }
        lines[8] = screen_line("  Variable            Type             Value before execution");
        for (idx, text) in self.rows.iter().skip(page * ROWS).take(ROWS).enumerate() {
            lines[9 + idx] = screen_line(text);
        }
        lines[21] = screen_line(if status.is_empty() {
            " Read only. The CALL time limit applies while stopped."
        } else {
            status
        });
        lines[22] =
            screen_line(" F1=Help   F5=Continue   F6=Step   F9=Toggle breakpoint   F12=Stop");
        lines[23] = screen_line(" PgUp/PgDn=Variables   F3=Stop");
        Frame {
            lines,
            regions: vec![],
            cursor: None,
            selected_id: None,
            page: page + 1,
            pages: self.pages(),
            errors: vec![],
            closed: false,
        }
    }

    pub(super) fn input(
        &self,
        event: Input,
        page: &mut usize,
        status: &mut String,
        control: &mut Control,
    ) -> Option<bool> {
        status.clear();
        match event {
            Input::Cancel | Input::EndOfInput | Input::Event(Event::Function(3 | 12)) => {
                return Some(false);
            }
            Input::Event(Event::Function(key @ (5 | 6))) => {
                control.step = key == 6;
                return Some(true);
            }
            Input::Event(Event::PageDown) => *page = (*page + 1).min(self.pages() - 1),
            Input::Event(Event::PageUp) => *page = page.saturating_sub(1),
            Input::Event(Event::Function(9)) => {
                let points = &mut control.points;
                if let Some(i) = points.iter().position(|p| *p == self.stop.line) {
                    points.remove(i);
                    *status = " Breakpoint removed for this CALL.".into();
                } else if points.len() < MAX_POINTS {
                    points.push(self.stop.line);
                    *status = " Breakpoint set for this CALL.".into();
                } else {
                    *status = " At most 16 breakpoints are allowed.".into();
                }
            }
            _ => *status = " Use F5 to continue, F6 to step or F12 to stop.".into(),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l400_rpg_frontend::native::inspection::Variable;
    fn snapshot() -> Stop {
        Stop {
            version: PROTOCOL.into(),
            sequence: 1,
            procedure: "*MAIN".into(),
            line: 2,
            column: 2,
            variables: vec![
                Variable {
                    name: "TOTAL".into(),
                    kind: "PACKED(9,2)".into(),
                    value: "-37.00".into(),
                },
                Variable {
                    name: "TEXT".into(),
                    kind: "CHAR(4096)".into(),
                    value: format!("{}\x1b\t\n界", "X".repeat(2000)),
                },
            ],
        }
    }
    #[test]
    fn control_keys_keep_an_ascii_read_only_snapshot_and_breakpoints_are_local() {
        let stop = snapshot();
        let panel = Panel::new("APP/REPORT", "job", "one\ntwo\nthree", &stop).unwrap();
        let mut control = Control::start("*ENTRY").unwrap();
        let mut page = 0;
        let mut message = String::new();
        let first = panel.frame(0, &control, "");
        assert!(
            first.lines[6].starts_with("->")
                && first.lines[6].contains("two")
                && first.lines[9].contains("-37.00")
        );
        assert_eq!(first.lines.len(), 24);
        for i in 0..first.pages {
            let frame = panel.frame(i, &control, "");
            assert!(
                frame
                    .lines
                    .iter()
                    .all(|s| s.len() == 80 && s.bytes().all(|c| (32..=126).contains(&c)))
            );
            assert!(frame.regions.is_empty() && frame.cursor.is_none());
        }
        assert_eq!(
            panel.input(
                Input::Event(Event::PageDown),
                &mut page,
                &mut message,
                &mut control
            ),
            None
        );
        assert_eq!(page, 1);
        let mut handle = |key| {
            panel.input(
                Input::Event(Event::Function(key)),
                &mut page,
                &mut message,
                &mut control,
            )
        };
        assert_eq!(handle(9), None);
        assert_eq!(handle(5), Some(true));
        assert_eq!(handle(12), Some(false));
        assert_eq!(control.points, [2]);
        assert!(!control.step);
        assert_eq!(
            panel.input(
                Input::Event(Event::Function(9)),
                &mut page,
                &mut message,
                &mut control
            ),
            None
        );
        assert!(control.points.is_empty());
    }
    #[test]
    fn invalid_positions_and_repeated_cells_are_never_presented() {
        let mut stop = snapshot();
        assert!(Panel::new("APP/X", "job", "one", &stop).is_err());
        stop.variables[1].name = "TOTAL".into();
        assert!(Panel::new("APP/X", "job", "one\ntwo", &stop).is_err());
        stop.line = usize::MAX;
        assert!(Panel::new("APP/X", "job", "one\ntwo", &stop).is_err());
    }
}
