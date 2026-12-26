//! A queue has a catalog identity even if it has never had a spooled file.
use super::{Screen, ScreenId, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::STYLE_NORMAL,
    widgets::{
        SubfileTable,
        help_bar::{CpfMessage, HelpAction, HelpBar},
    },
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::{cl, scheduler::registry::Reference, service::Response};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
};
use std::collections::BTreeSet;

const INVALID: &str = "CPF9898 Invalid output queue response. Refresh with F5.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Queue {
    target: Reference,
    held: bool,
    count: usize,
}

impl Queue {
    fn args(&self) -> Vec<String> {
        vec![
            format!("OUTQ({})", cl::quote_value(self.target.name.as_str())),
            format!("OUTQID({})", cl::quote_value(&self.target.object_id)),
        ]
    }
}

fn decode(response: Response) -> Result<Vec<Queue>, String> {
    if !response.succeeded() {
        return Err(format!("{} {}", response.code, response.message));
    }
    let [table] = response.tables.as_slice() else {
        return Err(INVALID.into());
    };
    if table.columns != ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"] || table.rows.len() > 256 {
        return Err(INVALID.into());
    }
    let mut previous = "";
    let mut seen = BTreeSet::new();
    let mut queues = Vec::new();
    for row in &table.rows {
        let [Some(name), Some(id), Some(held), Some(count)] = row.as_slice() else {
            return Err(INVALID.into());
        };
        if name.as_str() <= previous || !seen.insert(id) {
            return Err(INVALID.into());
        }
        previous = name;
        let target = Reference::new(name, id).map_err(|_| INVALID)?;
        let held = match held.as_str() {
            "YES" => true,
            "NO" => false,
            _ => return Err(INVALID.into()),
        };
        let count = count
            .parse::<usize>()
            .ok()
            .filter(|n| n.to_string() == *count)
            .ok_or(INVALID)?;
        queues.push(Queue {
            target,
            held,
            count,
        });
    }
    Ok(queues)
}

pub struct OutputQueues {
    session: SessionContext,
    command: String,
    table: SubfileTable,
    queues: Vec<Queue>,
    pending: Option<Queue>,
    status: String,
}
impl OutputQueues {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut screen = Self {
            session,
            command: data.unwrap_or("WRKOUTQ").to_string(),
            table: SubfileTable::new(
                vec!["Opt", "Output queue", "Held", "Visible files"],
                vec![3, 40, 5, 14],
            ),
            queues: vec![],
            pending: None,
            status: String::new(),
        };
        screen.refresh();
        screen
    }

    fn list(&self) -> Result<Vec<Queue>, String> {
        let tokens = cl::tokenize(&self.command).map_err(|e| e.to_string())?;
        let Some((command, arguments)) = tokens.split_first() else {
            return Err(INVALID.into());
        };
        if !command.eq_ignore_ascii_case("WRKOUTQ") {
            return Err(INVALID.into());
        }
        let fields = cl::parse_fields(&arguments.join(" ")).map_err(|e| e.to_string())?;
        let queues = decode(self.session.execute_runtime("WRKOUTQ", arguments)?)?;
        let scope = fields.get("OUTQ").map(String::as_str).unwrap_or("*ALL");
        for q in &queues {
            let name = q.target.name.as_str();
            let selected = if let Some(lib) = scope.strip_suffix("/*ALL") {
                name.split_once('/').is_some_and(|(l, _)| l == lib)
            } else if scope.contains('/') {
                name == scope
            } else {
                scope == "*ALL" || name.split_once('/').is_some_and(|(_, n)| n == scope)
            };
            if !selected
                || fields
                    .get("OUTQID")
                    .is_some_and(|id| *id != q.target.object_id)
            {
                return Err(INVALID.into());
            }
        }
        Ok(queues)
    }

    fn clear(&mut self) {
        self.pending = None;
        self.table.set_rows(vec![]);
        self.queues.clear();
    }
    fn refresh(&mut self) {
        self.clear();
        match self.list() {
            Ok(queues) => {
                self.table.set_rows(
                    queues
                        .iter()
                        .map(|q| {
                            vec![
                                String::new(),
                                q.target.name.as_str().into(),
                                if q.held { "YES".into() } else { "NO".into() },
                                q.count.to_string(),
                            ]
                        })
                        .collect(),
                );
                self.status = format!(
                    "{} authorized output queue(s). Counts reflect your authority.",
                    queues.len()
                );
                self.queues = queues;
            }
            Err(error) => self.status = error,
        }
    }

    fn apply(&mut self, queue: Queue) {
        self.clear();
        let command = if queue.held { "RLSOUTQ" } else { "HLDOUTQ" };
        match self
            .session
            .execute_runtime(command, &queue.args())
            .and_then(decode)
        {
            Ok(rows) if matches!(rows.as_slice(),[q] if q.target==queue.target && q.held!=queue.held) => {
                self.refresh()
            }
            Ok(_) => self.status = INVALID.into(),
            Err(error) => self.status = error,
        }
    }
    fn select(&mut self, option: char) -> ScreenResult {
        let Some(queue) = self.table.selected().and_then(|n| self.queues.get(n)) else {
            self.status = "CPF0006 Select an output queue.".into();
            return ScreenResult::none();
        };
        let name = queue.target.name.as_str();
        match option {
            '5' => {
                return ScreenResult::with_data(
                    ScreenId::SpoolOutq,
                    format!("WRKSPLF {}", queue.args().join(" ")),
                );
            }
            '3' | '6' if name.len() > 40 => {
                self.status = "CPF0006 Use a fully qualified command for a long queue name.".into()
            }
            '3' | '6' if (option == '6') == queue.held => {
                let verb = if queue.held { "release" } else { "hold" };
                self.status = format!("F10 to {verb} {name}. F12 to cancel.");
                self.pending = Some(queue.clone());
            }
            '3' | '6' => {
                self.status = "CPF0006 Queue is already in that state. Refresh with F5.".into()
            }
            _ => self.status = "CPF0006 Use 3, 5 or 6.".into(),
        }
        ScreenResult::none()
    }
}

impl Screen for OutputQueues {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (self.pending.is_none()).then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        [
            "WRKOUTQ - Work with Output Queues",
            "All authorized queues are included, even if no files were admitted.",
            "Use F4 to select a library with OUTQ(LIB/*ALL) or a specific queue.",
            "5 opens the files for the selected queue. F12 returns to this list.",
            "3 holds dispatch. 6 releases the queue without releasing held files.",
            "Check the selected name before F10. The service checks authority and ID.",
            "If a reply is lost, refresh and review before trying again.",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        classic::title(frame, area, "WRKOUTQ", "Work with Output Queues");
        let [_, table, message, help] = Layout::vertical([
            Constraint::Length(5),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(2),
        ])
        .areas(area);
        classic::line(
            frame,
            area,
            2,
            1,
            "Type an option and press Enter.",
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            3,
            1,
            "3=Hold   5=Work with files   6=Release",
            STYLE_NORMAL,
        );
        self.table.render(frame, table);
        CpfMessage::from_status(self.status.clone()).render(frame, message);
        let actions = if self.pending.is_some() {
            vec![
                HelpAction::new("F10", "Confirm"),
                HelpAction::new("F12", "Cancel"),
            ]
        } else {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Exit"),
                HelpAction::new("F4", "Prompt"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F12", "Back"),
            ]
        };
        HelpBar::new().actions(actions).render(frame, help);
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.pending.is_some() {
            match key.code {
                KeyCode::F(10) => {
                    let queue = self.pending.take().unwrap();
                    self.apply(queue)
                }
                KeyCode::Esc | KeyCode::F(12) => {
                    self.pending = None;
                    self.status = "Cancelled.".into()
                }
                KeyCode::F(3) => return ScreenResult::back(),
                KeyCode::F(5) => self.refresh(),
                _ => {}
            }
            return ScreenResult::none();
        }
        let Some(key) = self.table.confirm_option(key) else {
            return ScreenResult::none();
        };
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => return ScreenResult::back(),
            KeyCode::F(4) => {
                return ScreenResult::with_data(ScreenId::CommandPrompt, self.command.clone());
            }
            KeyCode::F(5) => self.refresh(),
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            KeyCode::Char(c) => return self.select(c),
            KeyCode::Null => self.status = "CPF0006 Use 3, 5 or 6.".into(),
            _ => {}
        }
        ScreenResult::none()
    }
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, status};
    use super::*;
    use l400::service::ResultTable;
    use ratatui::{Terminal, backend::TestBackend};

    fn reply(id: &str, held: &str) -> Response {
        Response {
            tables: vec![ResultTable {
                columns: ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"]
                    .map(String::from)
                    .into(),
                rows: vec![
                    ["QSYS/FIXOUTQ", id, held, "0"]
                        .map(|s| Some(String::from(s)))
                        .into(),
                ],
            }],
            ..status("CPF0000", "inventory")
        }
    }

    fn choose(screen: &mut OutputQueues, c: char) -> ScreenResult {
        assert!(screen.handle_key(KeyCode::Char(c).into()).next.is_none());
        screen.handle_key(KeyCode::Enter.into())
    }

    #[test]
    fn controls_require_confirmation_and_revalidate_the_selected_identity() {
        let queue = reply("original", "NO");
        let held = reply("original", "YES");
        let (_dir, session, worker) = server(vec![
            queue,
            reply("original", "YES"),
            held,
            reply("replacement", "NO"),
        ]);
        let mut screen = OutputQueues::new(Some("WRKOUTQ OUTQ(QSYS/*ALL)"), session);
        for (width, height) in [(80, 24), (132, 27)] {
            let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
            term.draw(|frame| screen.render(frame)).unwrap();
            let text = term
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            for item in [
                "WRKOUTQ",
                "QSYS/FIXOUTQ",
                "Visible files",
                "5=Work with files",
                "F5",
            ] {
                assert!(text.contains(item), "{item}");
            }
        }
        assert_eq!(
            screen.handle_key(KeyCode::F(4).into()).data.as_deref(),
            Some("WRKOUTQ OUTQ(QSYS/*ALL)")
        );
        let files = choose(&mut screen, '5');
        assert_eq!(files.next, Some(ScreenId::SpoolOutq));
        assert_eq!(
            files.data.as_deref(),
            Some("WRKSPLF OUTQ('QSYS/FIXOUTQ') OUTQID('original')")
        );
        choose(&mut screen, '3');
        screen.handle_key(KeyCode::F(12).into());
        assert!(screen.pending.is_none());
        screen.handle_key(KeyCode::F(10).into());
        assert!(!screen.queues[0].held);
        choose(&mut screen, '3');
        assert!(screen.pending.is_some());
        screen.handle_key(KeyCode::F(10).into());
        assert!(screen.queues[0].held);
        choose(&mut screen, '6');
        screen.handle_key(KeyCode::F(10).into());
        assert!(screen.queues.is_empty() && screen.table.is_empty() && screen.pending.is_none());
        assert_eq!(screen.status, INVALID);
        let requests = worker.join().unwrap();
        assert_eq!(
            requests
                .iter()
                .map(|r| r.command.as_str())
                .collect::<Vec<_>>(),
            ["WRKOUTQ", "HLDOUTQ", "WRKOUTQ", "RLSOUTQ"]
        );
        for i in [1, 3] {
            assert_eq!(
                requests[i].arguments,
                ["OUTQ('QSYS/FIXOUTQ')", "OUTQID('original')"]
            );
        }
    }

    #[test]
    fn unknown_states_ambiguous_targets_and_lost_authority_clear_the_list() {
        for (id, held) in [("id", "MAYBE"), ("", "YES"), ("with space", "NO")] {
            assert!(decode(reply(id, held)).is_err());
        }
        let mut twice = reply("id", "NO");
        let row = twice.tables[0].rows[0].clone();
        twice.tables[0].rows.push(row);
        assert!(decode(twice).is_err());
        let (_dir, session, worker) = server(vec![reply("id", "NO"), status("CPF2204", "Revoked")]);
        let mut screen = OutputQueues::new(None, session);
        choose(&mut screen, '3');
        screen.handle_key(KeyCode::F(5).into());
        assert!(
            screen.pending.is_none()
                && screen.queues.is_empty()
                && screen.status.contains("CPF2204")
        );
        screen.handle_key(KeyCode::F(10).into());
        assert_eq!(worker.join().unwrap().len(), 2);
        let (_dir, session, worker) = server(vec![reply("id", "NO"), reply("id", "NO")]);
        let mut screen = OutputQueues::new(Some("WRKOUTQ OUTQ(HIDDEN/*ALL)"), session);
        assert!(screen.queues.is_empty());
        screen.command = "WRKOUTQ OUTQ(QSYS/FIXOUTQ) OUTQID(wrong)".into();
        screen.refresh();
        assert!(screen.queues.is_empty());
        worker.join().unwrap();
    }
}
