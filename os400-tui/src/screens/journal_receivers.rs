//! Metadata-only receiver and commit-time selection. Never replay on selection.
use super::{Screen, ScreenId, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::STYLE_NORMAL,
    widgets::{
        help_bar::{CpfMessage, HelpAction, HelpBar},
        subfile_table::SubfileTable,
    },
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::ResultTable;
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
};

const INVALID: &str = "CPF9898 Inconsistent journal inventory. Refresh with F5.";

fn name(s: &str) -> bool {
    s.len() <= 63
        && s.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && s.bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}

fn number(s: &str) -> Option<i64> {
    s.parse()
        .ok()
        .filter(|x: &i64| *x > 0 && x.to_string() == s)
}

fn stamp(s: &str) -> bool {
    let mask = b"0000-00-00T00:00:00.000000Z";
    s.len() == mask.len()
        && s.bytes().zip(mask).all(|(c, m)| {
            if *m == b'0' {
                c.is_ascii_digit()
            } else {
                c == *m
            }
        })
}

#[derive(Clone, Debug, PartialEq)]
struct Receiver {
    name: String,
    id: i64,
}

#[derive(Debug)]
struct Query {
    file: String,
    receiver: Option<Receiver>,
    from: i64,
    max: i64,
}

pub(super) fn browsable(command: &str) -> bool {
    Query::parse(command).is_some()
}

impl Query {
    fn parse(command: &str) -> Option<Self> {
        let tokens = crate::cl_parser::checked_command(command).ok()?;
        if !tokens.first()?.eq_ignore_ascii_case("L400JRNRCV") {
            return None;
        }
        let mut f = l400::cl::parse_fields(&tokens[1..].join(" ")).ok()?;
        let file = f.remove("FILE")?.to_ascii_uppercase();
        let (lib, pf) = file.split_once('/')?;
        // F4 supplies LIB(*LIBL) from the command definition. A qualified
        // FILE already fixes the lookup to one library.
        if !name(lib)
            || !name(pf)
            || f.remove("LIB")
                .is_some_and(|v| v != "*LIBL" && !v.eq_ignore_ascii_case(lib))
        {
            return None;
        }
        let from = number(&f.remove("FROMID").unwrap_or_else(|| "1".into()))?;
        let max = number(&f.remove("MAXENT").unwrap_or_else(|| "128".into()))?;
        let receiver = match f.remove("OP")?.as_str() {
            "LIST" => None,
            "POINTS" => {
                let rcv = f.remove("RCV")?.to_ascii_uppercase();
                if !name(&rcv) {
                    return None;
                }
                Some(Receiver {
                    name: rcv,
                    id: number(&f.remove("RCVID")?)?,
                })
            }
            _ => return None,
        };
        (f.is_empty() && max <= 128).then_some(Self {
            file,
            receiver,
            from,
            max,
        })
    }

    fn args(&self) -> Vec<String> {
        let mut args = vec![
            format!("FILE({})", self.file),
            format!("FROMID({})", self.from),
            format!("MAXENT({})", self.max),
        ];
        if let Some(r) = &self.receiver {
            args.extend([
                "OP(POINTS)".into(),
                format!("RCV({})", r.name),
                format!("RCVID({})", r.id),
            ]);
        } else {
            args.push("OP(LIST)".into());
        }
        args
    }

    fn decode(&self, tables: &[ResultTable]) -> Option<Page> {
        let [data, page] = tables else { return None };
        let [control] = page.rows.as_slice() else {
            return None;
        };
        if data.rows.len() > self.max as usize {
            return None;
        }
        let mut rows = Vec::new();
        let mut last = self.from - 1;
        let next = if let Some(receiver) = &self.receiver {
            if data.columns != ["ID", "ATUTC", "ENTRIES", "CUMULATIVE"]
                || page.columns != ["RCVID", "RCV", "NEXT_FROMID"]
            {
                return None;
            }
            let [Some(id), Some(rcv), next] = control.as_slice() else {
                return None;
            };
            if id != &receiver.id.to_string() || rcv != &receiver.name {
                return None;
            }
            let mut total = None;
            let mut previous = "";
            for row in &data.rows {
                let [Some(pos), Some(utc), Some(count), Some(sum)] = row.as_slice() else {
                    return None;
                };
                let n = number(count)?;
                let cumulative = number(sum)?;
                if n > 4096
                    || last.checked_add(1)? != number(pos)?
                    || !stamp(utc)
                    || previous >= utc.as_str()
                    || cumulative > 4096
                    || cumulative < n
                    || (last == 0 && n != cumulative)
                    || total.is_some_and(|t| t + n != cumulative)
                {
                    return None;
                }
                last += 1;
                previous = utc;
                total = Some(cumulative);
                rows.push(vec![
                    String::new(),
                    pos.clone(),
                    utc.clone(),
                    count.clone(),
                    sum.clone(),
                ]);
            }
            next
        } else {
            if data.columns
                != [
                    "RCVID",
                    "RCV",
                    "OBJECT_ID",
                    "CAPTURED_LIBRARY",
                    "CAPTURED_FILE",
                    "ENTRIES",
                    "LOGICAL_BYTES",
                    "FIRST_SEQUENCE",
                    "LAST_SEQUENCE",
                    "CREATED_UID",
                    "CREATED_JOB",
                    "CAPTURED_UTC",
                    "STATE",
                ]
                || page.columns != ["FROMID", "MAXENT", "COUNT", "HAS_MORE", "NEXT_FROMID"]
            {
                return None;
            }
            let [Some(from), Some(max), Some(count), Some(more), next] = control.as_slice() else {
                return None;
            };
            if number(from)? != self.from
                || number(max)? != self.max
                || count != &data.rows.len().to_string()
                || more != if next.is_some() { "YES" } else { "NO" }
            {
                return None;
            }
            let mut object = None;
            for row in &data.rows {
                let [
                    Some(id),
                    Some(rcv),
                    Some(oid),
                    Some(lib),
                    Some(pf),
                    Some(entries),
                    _,
                    _,
                    _,
                    _,
                    _,
                    Some(utc),
                    Some(state),
                ] = row.as_slice()
                else {
                    return None;
                };
                let n = number(id)?;
                let current = number(oid)?;
                if n <= last
                    || !name(rcv)
                    || !name(lib)
                    || !name(pf)
                    || !stamp(utc)
                    || state != "SEALED"
                    || entries.parse::<usize>().ok()? > 4096
                    || object.replace(current).is_some_and(|prev| prev != current)
                {
                    return None;
                }
                last = n;
                // A renamed source remains inspectable, but cannot be replayed under its new name.
                rows.push(vec![
                    String::new(),
                    id.clone(),
                    rcv.clone(),
                    utc.clone(),
                    entries.clone(),
                    if self.file == format!("{lib}/{pf}") {
                        "".into()
                    } else {
                        "*".into()
                    },
                ]);
            }
            next
        };
        let next = match next {
            Some(value)
                if data.rows.len() == self.max as usize
                    && number(value)? == last.checked_add(1)? =>
            {
                Some(number(value)?)
            }
            Some(_) => return None,
            None => None,
        };
        Some(Page { rows, next })
    }
}

struct Page {
    rows: Vec<Vec<String>>,
    next: Option<i64>,
}

pub struct Receivers {
    session: SessionContext,
    query: Option<Query>,
    table: SubfileTable,
    pages: Vec<i64>,
    next: Option<i64>,
    status: String,
}

impl Receivers {
    pub fn new(session: SessionContext, command: &str) -> Self {
        let query = Query::parse(command);
        let table = if query.as_ref().is_some_and(|q| q.receiver.is_some()) {
            SubfileTable::new(
                vec!["Opt", "ID", "Commit UTC", "Entries", "Total"],
                vec![3, 5, 27, 7, 6],
            )
        } else {
            SubfileTable::new(
                vec!["Opt", "Receiver ID", "Name", "Captured UTC", "Entries", ""],
                vec![3, 19, 12, 27, 7, 1],
            )
        };
        Self {
            session,
            query,
            table,
            pages: vec![],
            next: None,
            status: String::new(),
        }
    }

    fn refresh(&mut self) {
        self.table.set_rows(vec![]);
        self.next = None;
        let Some(q) = self.query.as_ref() else {
            self.status = INVALID.into();
            return;
        };
        match self
            .session
            .execute_runtime("L400JRNRCV", &q.args())
            .and_then(|r| {
                if !r.succeeded() {
                    return Err(format!("{} {}", r.code, r.message));
                }
                q.decode(&r.tables).ok_or_else(|| INVALID.to_owned())
            }) {
            Err(e) => self.status = e,
            Ok(page) => {
                self.next = page.next;
                self.table.set_rows(page.rows);
                self.status = if self.table.is_empty() {
                    "No entries in this range."
                } else if self.next.is_some() {
                    "F8 loads the next set."
                } else {
                    "End of list."
                }
                .into();
            }
        }
    }

    fn select(&mut self, times: bool) -> ScreenResult {
        let (Some(i), Some(before)) = (self.table.selected(), self.table.selected_row().cloned())
        else {
            return ScreenResult::none();
        };
        self.refresh();
        if self.table.is_empty() {
            return ScreenResult::none();
        }
        self.table.select(i);
        if self.table.selected_row() != Some(&before) {
            self.status = "CPF9898 Selection changed. Review the refreshed list.".into();
            return ScreenResult::none();
        }
        let Some(q) = &self.query else {
            return ScreenResult::none();
        };
        match selection(q, &before, times) {
            Some(result) => result,
            None => {
                self.status = "CPF0006 Check the captured file and the selected option.".into();
                ScreenResult::none()
            }
        }
    }
}

fn selection(q: &Query, row: &[String], times: bool) -> Option<ScreenResult> {
    let (id, name, at) = match &q.receiver {
        Some(r) if !times => (r.id, &r.name, format!(" ATUTC({})", row.get(2)?)),
        None if row.get(5)?.is_empty() => (number(row.get(1)?)?, row.get(2)?, String::new()),
        _ => return None,
    };
    let (target, op) = if times {
        (ScreenId::JournalReceivers, "POINTS")
    } else {
        (ScreenId::JournalRecovery, "RECOVER")
    };
    Some(ScreenResult::with_data(
        target,
        format!(
            "L400JRNRCV FILE({}) OP({op}) RCV({name}) RCVID({id}){at}",
            q.file
        ),
    ))
}

impl Screen for Receivers {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        Some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn activate(&mut self) -> ScreenResult {
        // Also runs after leaving a child prompt. A grant may have been
        // revoked, or the receipt may have been retired while it was open.
        self.refresh();
        ScreenResult::none()
    }

    fn contextual_help(&self) -> Vec<String> {
        [
            "L400JRNRCV - Review a physical file journal",
            "5 shows available commit times. 6 opens a private recovery prompt.",
            "A star on a receiver marks a capture under a different file name.",
            "The source requires *ALL. Commit time history may have expired.",
            "Each time includes all commits through the displayed UTC instant.",
            "Use a new QTEMP name and review it before confirming separately.",
            "F5 refreshes. PgUp and PgDn scroll. F7 and F8 fetch adjacent sets.",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let q = self.query.as_ref();
        let receiver = q.and_then(|q| q.receiver.as_ref());
        classic::title(
            frame,
            area,
            "L400JRNRCV",
            if receiver.is_some() {
                "Journal Recovery Times"
            } else {
                "Work with Journal Receivers"
            },
        );
        let [_, table, message, help] = Layout::vertical([
            Constraint::Length(7),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .areas(area);
        let rcv = receiver
            .map(|r| r.name.as_str())
            .or_else(|| self.table.selected_row().map(|row| row[2].as_str()))
            .unwrap_or("");
        let (library, file) = q.and_then(|q| q.file.split_once('/')).unwrap_or_default();
        classic::line(
            frame,
            area,
            1,
            1,
            format!("Library . . : {library}"),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            3,
            1,
            format!("File . . . : {file}"),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            4,
            1,
            format!("Receiver . : {rcv}"),
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            5,
            1,
            if receiver.is_some() {
                "6=Prompt recovery through this time in QTEMP"
            } else {
                "5=View commit times   6=Prompt sealed recovery in QTEMP   *=Renamed"
            },
            STYLE_NORMAL,
        );
        self.table.render(frame, table);
        CpfMessage::from_status(self.status.clone()).render(frame, message);
        let mut actions = vec![
            HelpAction::new("F1", "Help"),
            HelpAction::new("F4", "Prompt"),
            HelpAction::new("F5", "Refresh"),
        ];
        if !self.pages.is_empty() {
            actions.push(HelpAction::new("F7", "Previous"));
        }
        if self.next.is_some() {
            actions.push(HelpAction::new("F8", "More"));
        }
        actions.push(HelpAction::new("F12", "Back"));
        HelpBar::new().actions(actions).render(frame, help);
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        let Some(key) = self.table.confirm_option(key) else {
            return ScreenResult::none();
        };
        let Some(q) = self.query.as_mut() else {
            return ScreenResult::back();
        };
        match key.code {
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => return ScreenResult::back(),
            KeyCode::F(4) => {
                return ScreenResult::with_data(
                    ScreenId::CommandPrompt,
                    format!("L400JRNRCV {}", q.args().join(" ")),
                );
            }
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(7) if !self.pages.is_empty() => {
                q.from = self.pages.pop().unwrap();
                self.refresh();
            }
            KeyCode::F(8) if self.next.is_some() => {
                self.pages.push(q.from);
                q.from = self.next.take().unwrap();
                self.refresh();
            }
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            KeyCode::Char('5') if q.receiver.is_none() => return self.select(true),
            KeyCode::Char('6') => return self.select(false),
            KeyCode::Null | KeyCode::Char(_) => {
                self.status = "CPF0006 Use one of the listed options.".into()
            }
            _ => {}
        }
        ScreenResult::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    const LIST: &str = "L400JRNRCV FILE(QGPL/ORDERS) OP(LIST) MAXENT(1)";
    const UTC: &str = "2026-12-25T20:25:00.123456Z";
    fn table(names: &str, values: &[&str]) -> ResultTable {
        ResultTable {
            columns: names.split_whitespace().map(String::from).collect(),
            rows: vec![
                values
                    .iter()
                    .map(|s| (!s.is_empty()).then(|| s.to_string()))
                    .collect(),
            ],
        }
    }

    #[test]
    fn only_read_only_qualified_requests_are_routed() {
        for bad in [
            "OP(DELETE)",
            "OP(RECOVER)",
            "OP(CREATE)",
            "OP(LIST) OP(POINTS)",
            "OP(LIST) EXTRA(YES)",
            "OP(POINTS) RCVID(1)",
            "OP(LIST) FROMID(0)",
            "OP(LIST) MAXENT(129)",
        ] {
            assert!(!browsable(&format!("L400JRNRCV FILE(QGPL/ORDERS) {bad}")));
        }
        assert!(!browsable("L400JRNRCV FILE(ORDERS) OP(LIST)"));
        assert!(browsable(LIST));
        assert!(browsable(&format!("{LIST} LIB(*LIBL)")));
        assert!(!browsable(&format!("{LIST} LIB(OTHER)")));
    }

    #[test]
    fn list_and_time_selection_bind_the_review_without_confirming() {
        let mut tables = [
            table(
                "RCVID RCV OBJECT_ID CAPTURED_LIBRARY CAPTURED_FILE ENTRIES LOGICAL_BYTES FIRST_SEQUENCE LAST_SEQUENCE CREATED_UID CREATED_JOB CAPTURED_UTC STATE",
                &[
                    "8", "ENDDAY", "17", "QGPL", "ORDERS", "2", "511", "4", "8", "500", "job", UTC,
                    "SEALED",
                ],
            ),
            table(
                "FROMID MAXENT COUNT HAS_MORE NEXT_FROMID",
                &["1", "1", "1", "YES", "9"],
            ),
        ];
        let q = Query::parse(LIST).unwrap();
        let page = q.decode(&tables).unwrap();
        assert_eq!(page.next, Some(9));
        let sealed = selection(&q, &page.rows[0], false).unwrap();
        assert_eq!(
            sealed.data.unwrap(),
            "L400JRNRCV FILE(QGPL/ORDERS) OP(RECOVER) RCV(ENDDAY) RCVID(8)"
        );
        let times = selection(&q, &page.rows[0], true).unwrap();
        assert_eq!(times.next, Some(ScreenId::JournalReceivers));
        let cmd = times.data.unwrap();
        let query = Query::parse(&cmd).unwrap();
        tables[0].rows[0][4] = Some("OLDNAME".into());
        assert!(selection(&q, &q.decode(&tables).unwrap().rows[0], false).is_none());
        tables[0].rows[0][1] = Some("A) OP(DELETE".into());
        assert!(q.decode(&tables).is_none());
        let mut points = [
            table("ID ATUTC ENTRIES CUMULATIVE", &["1", UTC, "2", "2"]),
            table("RCVID RCV NEXT_FROMID", &["8", "ENDDAY", ""]),
        ];
        let rows = query.decode(&points).unwrap().rows;
        let result = selection(&query, &rows[0], false).unwrap();
        assert_eq!(result.next, Some(ScreenId::JournalRecovery));
        assert_eq!(
            result.data.unwrap(),
            format!("L400JRNRCV FILE(QGPL/ORDERS) OP(RECOVER) RCV(ENDDAY) RCVID(8) ATUTC({UTC})")
        );
        points[1].rows[0][0] = Some("9".into());
        assert!(query.decode(&points).is_none());
        points[1].rows[0][0] = Some("8".into());
        points[0].rows[0][1] = Some("not a timestamp".into());
        assert!(query.decode(&points).is_none());
        let mut screen = Receivers::new(SessionContext::new(65), &cmd);
        screen.table.set_rows(rows);
        for (width, height) in [(80, 24), (132, 27)] {
            let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
            term.draw(|frame| screen.render(frame)).unwrap();
            let content = term
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(
                content.contains(UTC) && content.contains("ENDDAY") && content.contains("F12=Back")
            );
        }
        screen.handle_key(KeyCode::Char('6').into());
        assert_eq!(screen.handle_key(KeyCode::Enter.into()).next, None);
        assert!(screen.table.is_empty());
    }
}
