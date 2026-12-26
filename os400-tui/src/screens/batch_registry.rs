//! Authenticated, read-only pinned subsystem registry. No local fallback.
use super::{Screen, ScreenResult, classic};
use crate::{session::SessionContext, style::*, widgets::SubfileTable};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::ResultTable;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};
use std::collections::BTreeSet;
const SBS: &[&str] = &["SBS", "OBJID", "STATE", "MAXACT", "VISIBLE_JOBQ"];
const QUEUE: &[&str] = &["JOBQ", "OBJID", "STATE", "MAXACT", "SBS", "SBSID"];
fn rows(table: &ResultTable, columns: &[&str]) -> Result<Vec<Vec<String>>, String> {
    if table.columns != columns || table.rows.len() > 4096 {
        return Err("Invalid registry columns/capacity".into());
    }
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    table
        .rows
        .iter()
        .map(|row| {
            if row.len() != columns.len() {
                return Err("Invalid registry row".into());
            }
            let row = row
                .iter()
                .map(|v| v.clone().ok_or("Missing registry value".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            l400::scheduler::registry::QualifiedName::parse(&row[0]).map_err(|e| e.to_string())?;
            if !names.insert(row[0].clone())
                || !ids.insert(row[1].clone())
                || row[1].is_empty()
                || row[1].len() > 128
                || !row[1].bytes().all(|b| b.is_ascii_graphic())
            {
                return Err("Invalid/duplicate registry identity".into());
            }
            if !matches!(row[3].parse::<u32>(), Ok(1..=64))
                || (columns == SBS
                    && (!matches!(row[2].as_str(), "ACTIVE" | "STOPPED")
                        || row[4].parse::<usize>().is_err()))
                || (columns == QUEUE && !matches!(row[2].as_str(), "HELD" | "RELEASED"))
            {
                return Err("Invalid registry settings".into());
            }
            Ok(row)
        })
        .collect()
}
/// Pure boundary shared by the real refresh path and finite console fixtures.
fn detail_queues(
    registry: &[Vec<String>],
    table: &ResultTable,
    fields: &std::collections::BTreeMap<String, String>,
) -> Result<Vec<Vec<String>>, String> {
    if registry.len() != 1 {
        return Err("One reviewed subsystem required".into());
    }
    let r = &registry[0];
    if fields.get("SBS").is_none_or(|name| {
        name != &r[0] && !(r[0].starts_with("QSYS/") && name.to_ascii_uppercase() == r[0])
    }) || fields.get("OBJID").is_some_and(|id| id != &r[1])
    {
        return Err("Reviewed subsystem changed".into());
    }
    let queues = rows(table, QUEUE)?;
    if r[4]
        .parse::<usize>()
        .map_err(|_| "Invalid visible queue count")?
        != queues.len()
        || queues.iter().any(|q| q[4] != r[0] || q[5] != r[1])
    {
        return Err("Invalid subsystem/queue association".into());
    }
    Ok(queues)
}
pub struct BatchRegistry {
    session: SessionContext,
    command: String,
    rows: Vec<Vec<String>>,
    table: SubfileTable,
    detail: Option<Vec<String>>,
    lines: Vec<String>,
    scroll: usize,
    status: String,
    help: bool,
}
impl BatchRegistry {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut view = Self {
            session,
            command: data.unwrap_or("L400WRKSBS").into(),
            rows: vec![],
            table: SubfileTable::new(
                vec!["Subsystem", "State", "Max", "Visible queues"],
                vec![22, 12, 8, 18],
            ),
            detail: None,
            lines: vec![],
            scroll: 0,
            status: String::new(),
            help: false,
        };
        view.refresh();
        view
    }
    fn refresh(&mut self) {
        let selected = self
            .table
            .selected()
            .and_then(|i| self.rows.get(i))
            .map(|r| (r[0].clone(), r[1].clone()));
        self.rows.clear();
        self.table.set_rows(vec![]);
        self.lines.clear();
        self.detail = None;
        self.scroll = 0;
        let result = (|| {
            let tokens =
                crate::cl_parser::checked_command(&self.command).map_err(|e| e.to_string())?;
            let command = tokens[0].to_ascii_uppercase();
            if !matches!(
                command.as_str(),
                "L400WRKSBS" | "L400DSPSBS" | "WRKSBS" | "DSPSBS"
            ) {
                return Err("Read-only registry command required".into());
            }
            let response = self.session.execute_runtime(&command, &tokens[1..])?;
            if !response.succeeded() {
                return Err(format!("{} {}", response.code, response.message));
            }
            let detailed = matches!(command.as_str(), "L400DSPSBS" | "DSPSBS");
            if response.tables.len() != if detailed { 2 } else { 1 } {
                return Err("Invalid registry table count".into());
            }
            let registry = rows(&response.tables[0], SBS)?;
            if detailed {
                let fields =
                    l400::cl::parse_fields(&tokens[1..].join(" ")).map_err(|e| e.to_string())?;
                let queues = detail_queues(&registry, &response.tables[1], &fields)?;
                let r = &registry[0];
                self.lines = vec![
                    format!("SBS: {}", r[0]),
                    format!("OBJID: {}", r[1]),
                    format!(
                        "STATE: {}  MAXACT: {}  Visible queues: {}",
                        r[2], r[3], r[4]
                    ),
                ];
                for q in queues {
                    self.lines.push(String::new());
                    self.lines
                        .push(format!("JOBQ: {}  {}  MAXACT: {}", q[0], q[2], q[3]));
                    self.lines.push(format!("OBJID: {}", q[1]));
                }
                self.command = format!(
                    "L400DSPSBS SBS({}) OBJID({})",
                    l400::cl::quote_value(&r[0]),
                    l400::cl::quote_value(&r[1])
                );
                self.detail = Some(r.clone());
            } else {
                let index = selected.as_ref().and_then(|key| {
                    registry
                        .iter()
                        .position(|r| (&r[0], &r[1]) == (&key.0, &key.1))
                });
                if selected.is_some() && index.is_none() {
                    return Err("Selected identity disappeared or changed; F5 to re-list".into());
                }
                self.table.set_rows(
                    registry
                        .iter()
                        .map(|r| vec![r[0].clone(), r[2].clone(), r[3].clone(), r[4].clone()])
                        .collect(),
                );
                if let Some(i) = index {
                    self.table.select(i);
                }
                self.rows = registry;
            }
            Ok(())
        })();
        self.status = match result {
            Ok(()) => "Registered identities visible with current authority; read-only".into(),
            Err(error) => {
                self.lines.clear();
                self.rows.clear();
                self.table.set_rows(vec![]);
                self.detail = None;
                error
            }
        };
    }
}
impl Screen for BatchRegistry {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        vec![
            "Enter displays a registered subsystem and its authorized queues.".into(),
            "F6 opens active jobs for the same subsystem identity. Job authority still applies."
                .into(),
            "F5 checks current rights and identity. F12 returns and F3 exits.".into(),
            "Unavailable or replaced objects are omitted. Errors clear previous results.".into(),
        ]
    }
    fn render(&mut self, frame: &mut Frame) {
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(4),
                Constraint::Min(1),
                Constraint::Length(2),
                Constraint::Length(2),
            ])
            .split(super::screen_area(frame));
        classic::title(frame, parts[0], "WRKSBS", "Registered Subsystems");
        if self.help {
            frame.render_widget(
                Paragraph::new(self.contextual_help().join("\n"))
                    .style(STYLE_NORMAL)
                    .wrap(Wrap { trim: false }),
                parts[1],
            );
        } else if self.detail.is_some() {
            frame.render_widget(
                Paragraph::new(self.lines.join("\n"))
                    .style(STYLE_NORMAL)
                    .scroll((self.scroll as u16, 0))
                    .wrap(Wrap { trim: false }),
                parts[1],
            );
        } else {
            self.table.render(frame, parts[1]);
        }
        frame.render_widget(
            Paragraph::new(self.status.as_str())
                .style(STYLE_NORMAL)
                .wrap(Wrap { trim: false }),
            parts[2],
        );
        frame.render_widget(
            Paragraph::new("Enter=Detail F1=Help F5=Refresh F6=Active jobs F12=Back F3=Exit")
                .style(STYLE_NORMAL),
            parts[3],
        );
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(1) => self.help = !self.help,
            KeyCode::F(3) | KeyCode::Esc => return ScreenResult::back(),
            KeyCode::F(12) if self.detail.is_some() => {
                self.command = "L400WRKSBS".into();
                self.refresh();
            }
            KeyCode::F(12) => return ScreenResult::back(),
            KeyCode::F(5) => self.refresh(),
            KeyCode::F(6) if !self.help => {
                if let Some(row) = self
                    .detail
                    .as_ref()
                    .or_else(|| self.table.selected().and_then(|i| self.rows.get(i)))
                {
                    return ScreenResult::with_data(
                        super::ScreenId::WorkManagement,
                        format!(
                            "WRKACTJOB SBS({}) OBJID({})",
                            l400::cl::quote_value(&row[0]),
                            l400::cl::quote_value(&row[1])
                        ),
                    );
                }
            }
            KeyCode::Enter if self.detail.is_none() => {
                if let Some(r) = self.table.selected().and_then(|i| self.rows.get(i)) {
                    self.command = format!(
                        "L400DSPSBS SBS({}) OBJID({})",
                        l400::cl::quote_value(&r[0]),
                        l400::cl::quote_value(&r[1])
                    );
                    self.refresh();
                }
            }
            KeyCode::Up if self.detail.is_none() => self.table.select_prev(),
            KeyCode::Down if self.detail.is_none() => self.table.select_next(),
            KeyCode::PageUp if self.detail.is_none() => self.table.page_up(),
            KeyCode::PageDown if self.detail.is_none() => self.table.page_down(),
            KeyCode::Down | KeyCode::PageDown => {
                self.scroll = (self.scroll + 1).min(self.lines.len().saturating_sub(1))
            }
            KeyCode::Up | KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(1),
            _ => {}
        }
        ScreenResult::none()
    }
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, status};
    use super::*;
    use l400::service::Response;
    use ratatui::{Terminal, backend::TestBackend};
    fn list(id: &str) -> Response {
        Response {
            tables: vec![ResultTable {
                columns: SBS.iter().map(|s| (*s).into()).collect(),
                rows: vec![
                    vec!["QSYS/QBATCHSBS", "stable-id", "STOPPED", "2", "1"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, s)| Some(if i == 1 { id.into() } else { s.into() }))
                        .collect(),
                ],
            }],
            ..status("CPF0000", "registry")
        }
    }
    fn detail() -> Response {
        let mut r = list("stable-id");
        r.tables.push(ResultTable {
            columns: QUEUE.iter().map(|s| (*s).into()).collect(),
            rows: vec![
                vec![
                    "QSYS/QBATCH",
                    "queue-id",
                    "HELD",
                    "1",
                    "QSYS/QBATCHSBS",
                    "stable-id",
                ]
                .into_iter()
                .map(|s| Some(s.into()))
                .collect(),
            ],
        });
        r
    }
    fn text(view: &mut BatchRegistry, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| view.render(f)).unwrap();
        let b = t.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| b[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
    #[test]
    fn selected_detail_preserves_identity_and_revocation_clears_both_widths() {
        let (_root, session, worker) = server(vec![
            list("stable-id"),
            detail(),
            status("CPF0001", "Authority insufficient"),
        ]);
        let mut view = BatchRegistry::new(None, session);
        let active = view.handle_key(KeyCode::F(6).into());
        assert_eq!(active.next, Some(super::super::ScreenId::WorkManagement));
        let tokens = l400::cl::tokenize(&active.data.clone().unwrap()).unwrap();
        assert_eq!(tokens[0], "WRKACTJOB");
        let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap();
        assert_eq!(fields["OBJID"], "stable-id");
        assert_eq!(fields["SBS"], "QSYS/QBATCHSBS");
        view.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(view.handle_key(KeyCode::F(6).into()).data, active.data);
        for (w, h) in [(80, 24), (132, 27)] {
            let s = text(&mut view, w, h);
            assert!(
                s.contains("OBJID: stable-id")
                    && s.contains("JOBQ: QSYS/QBATCH")
                    && s.contains("HELD")
            );
        }
        view.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(view.detail.is_none() && view.rows.is_empty() && view.lines.is_empty());
        assert!(view.handle_key(KeyCode::F(6).into()).next.is_none());
        for (w, h) in [(80, 24), (132, 27)] {
            let s = text(&mut view, w, h);
            assert!(!s.contains("stable-id") && !s.contains("queue-id"));
            assert!(s.contains("Authority insufficient"));
        }
        let r = worker.join().unwrap();
        assert_eq!(r[0].command, "L400WRKSBS");
        assert_eq!(r[1].command, "L400DSPSBS");
        assert_eq!(r[2].arguments, r[1].arguments);
        let fields = l400::cl::parse_fields(&r[1].arguments.join(" ")).unwrap();
        assert_eq!(fields["OBJID"], "stable-id");
        assert_eq!(fields["SBS"], "QSYS/QBATCHSBS");
    }
    #[test]
    fn replacement_on_refresh_cannot_retarget_enter_to_same_name() {
        let (_root, session, worker) = server(vec![list("stable-id"), list("new-id")]);
        let mut view = BatchRegistry::new(None, session);
        view.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert!(view.rows.is_empty());
        assert!(view.status.contains("changed"));
        view.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(view.detail.is_none());
        let r = worker.join().unwrap();
        assert_eq!(r.len(), 2);
        assert!(r.iter().all(|r| r.command == "L400WRKSBS"));
    }
    #[test]
    fn malformed_association_does_not_render_foreign_queue_metadata() {
        let mut bad = detail();
        bad.tables[1].rows[0][5] = Some("other-subsystem-id".into());
        let (_root, session, worker) = server(vec![list("stable-id"), bad]);
        let mut view = BatchRegistry::new(None, session);
        view.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(view.lines.is_empty() && view.detail.is_none());
        assert!(view.status.contains("association"));
        assert!(!text(&mut view, 80, 24).contains("queue-id"));
        worker.join().unwrap();
    }
    #[test]
    fn missing_transport_has_no_local_fallback_or_mutating_keys() {
        let mut view = BatchRegistry::new(None, SessionContext::new(777));
        assert!(view.status.contains("not configured"));
        for key in ['1', '2', '4', '7'] {
            view.handle_key(KeyEvent::from(KeyCode::Char(key)));
        }
        assert!(view.rows.is_empty() && view.detail.is_none());
        assert_eq!(
            view.handle_key(KeyEvent::from(KeyCode::F(12))).next,
            Some(super::super::ScreenId::Back)
        );
    }
}

#[cfg(test)]
mod namespace_tests;
