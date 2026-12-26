//! Writer operator view. Runtime is authoritative; captured targets are reviewed again.
use super::{Screen, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::*,
    widgets::{ConfirmDialog, SubfileTable},
};
use crossterm::event::{KeyCode, KeyEvent};
use l400::service::Response;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};
use std::collections::{BTreeSet, VecDeque};
const COLUMNS: [&str; 12] = [
    "WTR",
    "OUTQ",
    "QUEUE_ID",
    "UID",
    "USER",
    "SESSION_ID",
    "DEST",
    "STATE",
    "SPLF",
    "CLAIM",
    "WORKER_SESSION",
    "LOOP",
];
#[derive(Clone, Debug, PartialEq, Eq)]
struct Row(Vec<Option<String>>);
impl Row {
    fn value(&self, i: usize) -> &str {
        self.0[i].as_deref().unwrap_or("-")
    }
    fn origin(&self, other: &Self) -> bool {
        self.0[..7] == other.0[..7]
    }
    fn decode(r: &Response) -> Result<Vec<Self>, String> {
        if !r.succeeded() || r.tables.len() != 1 {
            return Err("Invalid writer response".into());
        }
        let t = &r.tables[0];
        if t.columns.len() != 12
            || t.rows.len() > 64
            || COLUMNS
                .iter()
                .any(|n| t.columns.iter().filter(|c| c.as_str() == *n).count() != 1)
        {
            return Err("Invalid writer columns/capacity".into());
        }
        let mut names = BTreeSet::new();
        t.rows
            .iter()
            .map(|raw| {
                if raw.len() != 12 {
                    return Err("Invalid writer row".into());
                }
                let values: Vec<_> = COLUMNS
                    .iter()
                    .map(|n| raw[t.columns.iter().position(|c| c == n).unwrap()].clone())
                    .collect();
                let row = Self(values);
                if row.0[..8].iter().any(Option::is_none) || !names.insert(row.value(0).to_string())
                {
                    return Err("Missing/duplicate writer identity".into());
                }
                for i in [0, 4, 6] {
                    l400::object::validate_object_name(row.value(i)).map_err(|e| e.to_string())?;
                }
                let q: Vec<_> = row.value(1).split('/').collect();
                if q.len() != 2 {
                    return Err("Qualified OUTQ required".into());
                }
                for n in q {
                    l400::object::validate_object_name(n).map_err(|e| e.to_string())?;
                }
                if row.value(2).is_empty()
                    || row.value(2).len() > 128
                    || row.value(3).parse::<u32>().is_err()
                    || l400::scheduler::SessionId::try_from(row.value(5).to_string()).is_err()
                    || !matches!(row.value(7), "Stopped" | "Running" | "Interrupted")
                {
                    return Err("Invalid writer identity/state".into());
                }
                if row.0[8].is_some() != row.0[9].is_some()
                    || row.0[10].is_some() != row.0[11].is_some()
                {
                    return Err("Incomplete claim/worker".into());
                }
                for i in [8, 9] {
                    if row.0[i].is_some() && row.value(i).parse::<u64>().map_or(true, |n| n == 0) {
                        return Err("Positive durable claim required".into());
                    }
                }
                if row.0[10].is_some()
                    && (l400::scheduler::SessionId::try_from(row.value(10).to_string()).is_err()
                        || !matches!(row.value(11), "ACTIVE" | "STOPPING" | "FINISHED"))
                {
                    return Err("Invalid worker observation".into());
                }
                Ok(row)
            })
            .collect()
    }
}
#[derive(Clone)]
enum Modal {
    Detail(Row),
    Confirm(Row, String, ConfirmDialog),
}
pub struct WriterView {
    session: SessionContext,
    args: Vec<String>,
    rows: Vec<Row>,
    table: SubfileTable,
    pending: VecDeque<(Row, String)>,
    modal: Option<Modal>,
    status: String,
}
impl WriterView {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let mut s = Self {
            session,
            args: vec![],
            rows: vec![],
            table: SubfileTable::new(
                vec!["Opt", "Writer", "OUTQ", "Owner", "State", "Loop"],
                vec![4, 12, 22, 12, 13, 11],
            ),
            pending: VecDeque::new(),
            modal: None,
            status: String::new(),
        };
        let parsed = (|| {
            if let Some(data) = data {
                let (cmd, raw) = data.split_once(' ').unwrap_or((data, ""));
                if !matches!(cmd, "WRKWTR" | "L400DSPWTR") {
                    return Err("Unsupported writer view".to_string());
                }
                let fields = l400::cl::parse_fields(raw).map_err(|e| e.to_string())?;
                if fields.keys().any(|k| !matches!(k.as_str(), "WTR" | "OUTQ")) {
                    return Err("Unsupported writer filter".into());
                }
                s.args = fields
                    .iter()
                    .map(|(k, v)| format!("{k}({})", l400::cl::quote_value(v)))
                    .collect();
            }
            Ok(())
        })();
        match parsed {
            Ok(()) => s.refresh(),
            Err(e) => s.fail(e),
        }
        s
    }
    fn fail(&mut self, e: String) {
        self.rows.clear();
        self.table.set_rows(vec![]);
        self.pending.clear();
        self.modal = None;
        self.status = e;
    }
    fn refresh(&mut self) {
        self.modal = None;
        self.pending.clear();
        match self
            .session
            .execute_runtime("L400DSPWTR", &self.args)
            .and_then(|r| Row::decode(&r))
        {
            Ok(rows) => {
                self.rows = rows;
                self.table.set_rows(
                    self.rows
                        .iter()
                        .map(|r| {
                            vec![
                                String::new(),
                                r.value(0).into(),
                                r.value(1).into(),
                                r.value(4).into(),
                                r.value(7).into(),
                                r.value(11).into(),
                            ]
                        })
                        .collect(),
                );
                self.status = format!("{} authorized writers; F5 revalidates.", self.rows.len());
            }
            Err(e) => self.fail(e),
        }
    }
    fn current(&self, row: &Row, mutation: bool) -> Result<Row, String> {
        let rows = Row::decode(
            &self
                .session
                .execute_runtime("L400DSPWTR", &[format!("WTR({})", row.value(0))])?,
        )?;
        if rows.len() != 1 || !row.origin(&rows[0]) || mutation && row != &rows[0] {
            return Err("Writer changed; refresh and review again".into());
        }
        Ok(rows[0].clone())
    }
    fn mutate(&self, row: &Row, action: &str) -> Result<(), String> {
        self.current(row, true)?;
        let (command, extra) = match action {
            "1" => ("L400STARTWTR", vec![]),
            "2" => ("L400ENDWTR", vec![]),
            "3" => ("L400RUNWTR", vec![]),
            "6" => (
                "L400RECONWTR",
                vec!["ACTION(DELIVERED)".into(), "CONFIRM(*YES)".into()],
            ),
            "7" => (
                "L400RECONWTR",
                vec!["ACTION(CANCEL)".into(), "CONFIRM(*YES)".into()],
            ),
            _ => return Err("Unknown writer action".into()),
        };
        let mut args = vec![format!("WTR({})", row.value(0))];
        args.extend(extra);
        self.session.execute_runtime(command, &args)?;
        Ok(())
    }
    fn advance(&mut self) {
        while let Some((row, option)) = self.pending.pop_front() {
            let result = match option.as_str() {
                "5" => self
                    .current(&row, false)
                    .map(|r| self.modal = Some(Modal::Detail(r))),
                "1" | "2" | "3" => self.mutate(&row, &option),
                "6" | "7" => self.current(&row, true).and_then(|r| {
                    if r.value(7) != "Interrupted" {
                        return Err("Reconciliation requires Interrupted; no replay".into());
                    }
                    self.modal = Some(Modal::Confirm(
                        r.clone(),
                        option.clone(),
                        ConfirmDialog::new(
                            "Reconcile synthetic writer",
                            format!(
                                "Writer {} OUTQ {} SPLF {} claim {}\n{}",
                                r.value(0),
                                r.value(1),
                                r.value(8),
                                r.value(9),
                                if option == "6" {
                                    "Confirm delivery only with exact private effect proof?"
                                } else {
                                    "Cancel claim? Existing output is not undone."
                                }
                            ),
                        ),
                    ));
                    Ok(())
                }),
                _ => Err(format!("Unknown writer option {option}; batch cancelled")),
            };
            if let Err(e) = result {
                self.fail(e);
                return;
            }
            if self.modal.is_some() {
                return;
            }
        }
        self.refresh();
    }
    pub fn cached_count(&self) -> usize {
        self.rows.len()
    }
}
impl Screen for WriterView {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (self.modal.is_none()).then_some(&mut self.table)
    }

    fn activate(&mut self) -> ScreenResult {
        if self.modal.is_none() && !self.table.has_options() {
            self.refresh();
        }
        ScreenResult::none()
    }
    fn contextual_help(&self) -> Vec<String> {
        vec![match &self.modal{Some(Modal::Confirm(..))=>"Enter confirms after fresh identity/state check; F12 cancels batch.",Some(Modal::Detail(..))=>"F5 revalidates metadata; F12 continues queued options.",None=>"1=Start continuous 2=Stop 3=One dispatch 5=Detail 6=Delivered proof 7=Cancel claim. Multiple row options execute in order."}.into(),"Control requires immutable owner and current OUTQ *ALL. Continuous worker belongs to the initiating live session and stops on disconnect/shutdown. Restart never adopts it. Only explicit synthetic fixtures; errors purge cached metadata and remaining actions.".into()]
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some(modal) = self.modal.clone() {
            match modal {
                Modal::Detail(row) => match key.code {
                    KeyCode::F(5) => match self.current(&row, false) {
                        Ok(r) => self.modal = Some(Modal::Detail(r)),
                        Err(e) => self.fail(e),
                    },
                    KeyCode::F(12) => {
                        self.modal = None;
                        self.advance();
                    }
                    KeyCode::Esc | KeyCode::F(3) => self.refresh(),
                    _ => {}
                },
                Modal::Confirm(row, action, mut dialog) => {
                    dialog.handle_key(key);
                    match dialog.result() {
                        Some(true) => match self.mutate(&row, &action) {
                            Ok(()) => {
                                self.modal = None;
                                self.advance();
                            }
                            Err(e) => self.fail(e),
                        },
                        Some(false) => self.refresh(),
                        None => self.modal = Some(Modal::Confirm(row, action, dialog)),
                    }
                }
            }
            return ScreenResult::none();
        }
        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::Enter => {
                self.pending = self
                    .table
                    .take_options()
                    .into_iter()
                    .filter_map(|(i, o)| self.rows.get(i).cloned().map(|r| (r, o)))
                    .collect();
                self.advance();
            }
            KeyCode::F(6) => return ScreenResult::goto(super::ScreenId::WriterConfigure),
            KeyCode::F(5) => self.refresh(),
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => return ScreenResult::back(),
            KeyCode::Up => self.table.select_prev(),
            KeyCode::Down => self.table.select_next(),
            KeyCode::PageUp => self.table.page_up(),
            KeyCode::PageDown => self.table.page_down(),
            _ => {}
        }
        ScreenResult::none()
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = super::screen_area(frame);
        let parts = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Min(1),
                Constraint::Length(2),
                Constraint::Length(2),
            ])
            .split(area);
        classic::title(frame, parts[0], "WRKWTR", "Synthetic Writers");
        classic::line(
            frame,
            parts[0],
            3,
            1,
            "1=Start 2=Stop 3=One 5=Detail 6=Proof 7=Cancel claim",
            STYLE_NORMAL,
        );
        match &self.modal {
            Some(Modal::Detail(r)) => frame.render_widget(
                Paragraph::new(
                    COLUMNS
                        .iter()
                        .enumerate()
                        .map(|(i, n)| format!("{n}: {}", r.value(i)))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
                .style(STYLE_NORMAL)
                .wrap(Wrap { trim: false }),
                parts[1],
            ),
            Some(Modal::Confirm(_, _, dialog)) => dialog.render(frame, area),
            None => self.table.render(frame, parts[1]),
        };
        frame.render_widget(
            Paragraph::new(self.status.clone())
                .style(STYLE_NORMAL)
                .wrap(Wrap { trim: false }),
            parts[2],
        );
        classic::line(
            frame,
            parts[3],
            1,
            1,
            "F1=Help F3=Back F5=Refresh F6=Configure F12=Continue/cancel",
            STYLE_NORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, status};
    use super::*;
    fn copy(r: &Response) -> Response {
        serde_json::from_value(serde_json::to_value(r).unwrap()).unwrap()
    }
    fn response(state: &str) -> Response {
        Response {
            tables: vec![l400::service::ResultTable {
                columns: COLUMNS.map(String::from).to_vec(),
                rows: vec![vec![
                    Some("WTR1".into()),
                    Some("QSYS/Q1".into()),
                    Some("queue-1".into()),
                    Some("1001".into()),
                    Some("USER".into()),
                    Some("a".repeat(32)),
                    Some("SINK".into()),
                    Some(state.into()),
                    None,
                    None,
                    None,
                    None,
                ]],
            }],
            ..status("CPF0000", "writers")
        }
    }
    fn key(s: &mut WriterView, k: KeyCode) {
        s.handle_key(KeyEvent::from(k));
    }
    #[test]
    fn decoder_rejects_aliases_duplicate_identity_and_incomplete_claim() {
        let r = response("Stopped");
        assert_eq!(Row::decode(&r).unwrap().len(), 1);
        let mut bad = copy(&r);
        bad.tables[0].columns[11] = "WTR".into();
        assert!(Row::decode(&bad).is_err());
        let mut bad = copy(&r);
        let duplicate = bad.tables[0].rows[0].clone();
        bad.tables[0].rows.push(duplicate);
        assert!(Row::decode(&bad).is_err());
        let mut bad = copy(&r);
        bad.tables[0].rows[0][8] = Some("1".into());
        assert!(Row::decode(&bad).is_err());
        let mut bad = r;
        bad.tables[0].rows[0][0] = Some("../WTR".into());
        assert!(Row::decode(&bad).is_err());
    }
    #[test]
    fn start_requeries_captured_writer_before_command_then_refreshes() {
        let r = response("Stopped");
        let (_root, session, worker) = server(vec![
            copy(&r),
            copy(&r),
            status("CPF0000", "started"),
            response("Running"),
        ]);
        let mut s = WriterView::new(None, session);
        key(&mut s, KeyCode::Char('1'));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.rows[0].value(7), "Running");
        let requests = worker.join().unwrap();
        assert_eq!(
            requests
                .iter()
                .map(|r| r.command.as_str())
                .collect::<Vec<_>>(),
            ["L400DSPWTR", "L400DSPWTR", "L400STARTWTR", "L400DSPWTR"]
        );
        assert_eq!(requests[2].arguments, ["WTR(WTR1)"]);
    }
    #[test]
    fn detail_refresh_revocation_purges_metadata_and_batch_without_fallback() {
        let r = response("Running");
        let (_root, session, worker) = server(vec![copy(&r), r, status("CPF0001", "revoked")]);
        let mut s = WriterView::new(None, session);
        key(&mut s, KeyCode::Char('5'));
        key(&mut s, KeyCode::Enter);
        assert!(s.modal.is_some());
        key(&mut s, KeyCode::F(5));
        assert_eq!(s.cached_count(), 0);
        assert!(s.modal.is_none() && s.pending.is_empty());
        assert_eq!(worker.join().unwrap().len(), 3);
    }
    #[test]
    fn reconciliation_confirmation_rejects_changed_claim_without_mutation() {
        let mut r = response("Interrupted");
        r.tables[0].rows[0][8] = Some("1".into());
        r.tables[0].rows[0][9] = Some("1".into());
        let mut changed = copy(&r);
        changed.tables[0].rows[0][9] = Some("2".into());
        let (_root, session, worker) = server(vec![copy(&r), r, changed]);
        let mut s = WriterView::new(None, session);
        key(&mut s, KeyCode::Char('6'));
        key(&mut s, KeyCode::Enter);
        assert!(matches!(s.modal, Some(Modal::Confirm(..))));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.cached_count(), 0);
        assert!(
            worker
                .join()
                .unwrap()
                .iter()
                .all(|r| r.command == "L400DSPWTR")
        );
    }
    #[test]
    fn substitution_and_idle_revocation_purge_cached_writers() {
        let mut other = response("Stopped");
        other.tables[0].rows[0][2] = Some("substituted".into());
        let (_root, session, worker) = server(vec![response("Stopped"), other]);
        let mut s = WriterView::new(None, session);
        key(&mut s, KeyCode::Char('3'));
        key(&mut s, KeyCode::Enter);
        assert_eq!(s.cached_count(), 0);
        assert_eq!(worker.join().unwrap().len(), 2);
        let (_root, session, worker) =
            server(vec![response("Stopped"), status("CPF0001", "revoked")]);
        let mut s = WriterView::new(None, session);
        s.activate();
        assert_eq!(s.cached_count(), 0);
        assert_eq!(worker.join().unwrap().len(), 2);
    }
}
