//! Configure only; no automatic activation or identity/destination override.
use super::{Screen, ScreenResult, classic};
use crate::{
    session::SessionContext,
    style::*,
    widgets::{ConfirmDialog, InputField},
};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    widgets::{Paragraph, Wrap},
};
pub struct WriterConfig {
    session: SessionContext,
    fields: [InputField; 3],
    focus: usize,
    review: Option<(String, ConfirmDialog)>,
    status: String,
}
impl WriterConfig {
    pub fn new(session: SessionContext) -> Self {
        Self {
            session,
            fields: [
                InputField::new("Writer", 10).uppercase(),
                InputField::new("OUTQ LIB/NAME", 21).uppercase(),
                InputField::new("Synthetic destination label", 10).uppercase(),
            ],
            focus: 0,
            review: None,
            status: String::new(),
        }
    }
    fn queue_id(&self) -> Result<String, String> {
        let q = self.fields[1].value.trim();
        let names: Vec<_> = q.split('/').collect();
        if names.len() != 2
            || names
                .iter()
                .any(|n| l400::object::validate_object_name(n).is_err())
        {
            return Err("Qualified OUTQ required".into());
        }
        let r = self
            .session
            .execute_runtime("DSPOUTQ", &[format!("OUTQ({q})")])?;
        if r.tables.len() != 1 {
            return Err("Invalid OUTQ response".into());
        }
        let t = &r.tables[0];
        let columns = ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"];
        if t.columns.len() != 4
            || columns
                .iter()
                .any(|n| t.columns.iter().filter(|c| c.as_str() == *n).count() != 1)
            || t.rows.len() != 1
            || t.rows[0].len() != 4
        {
            return Err("Invalid OUTQ columns/rows".into());
        }
        let get = |n: &str| {
            t.rows[0][t.columns.iter().position(|c| c == n).unwrap()]
                .as_deref()
                .ok_or("Missing OUTQ value")
        };
        if get("OUTQ")? != q {
            return Err("OUTQ response target changed".into());
        }
        let id = get("QUEUE_ID")?;
        if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("Invalid OUTQ identity".into());
        }
        Ok(id.into())
    }
    fn fail(&mut self, e: String) {
        self.review = None;
        self.status = e;
    }
}
impl Screen for WriterConfig {
    fn contextual_help(&self) -> Vec<String> {
        vec!["Enter reviews writer, OUTQ identity and synthetic label; confirmation revalidates the queue before configuration. Tab changes field. F12 cancels review.".into(),"Owner comes only from authenticated peer. Configuration never starts output; private synthetic fixture and current OUTQ *ALL are required. No paths, real destination or automatic retry.".into()]
    }
    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some((id, mut dialog)) = self.review.take() {
            dialog.handle_key(key);
            match dialog.result() {
                Some(true) => {
                    let result = (|| {
                        if self.queue_id()? != id {
                            return Err("OUTQ changed; review again".into());
                        }
                        let args = vec![
                            format!("WTR({})", self.fields[0].value.trim()),
                            format!("OUTQ({})", self.fields[1].value.trim()),
                            format!("DEST({})", self.fields[2].value.trim()),
                            format!("OBJID({})", l400::cl::quote_value(&id)),
                        ];
                        self.session.execute_runtime("L400CRTWTR", &args)?;
                        Ok(())
                    })();
                    match result {
                        Ok(()) => return ScreenResult::back(),
                        Err(e) => self.fail(e),
                    }
                }
                Some(false) => self.status = "Review cancelled; nothing configured".into(),
                None => self.review = Some((id, dialog)),
            };
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::Enter => {
                let result = (|| {
                    for i in [0, 2] {
                        l400::object::validate_object_name(self.fields[i].value.trim())
                            .map_err(|e| e.to_string())?;
                    }
                    self.queue_id()
                })();
                match result {
                    Ok(id) => {
                        self.review = Some((
                            id.clone(),
                            ConfirmDialog::new(
                                "Configure synthetic writer",
                                format!(
                                    "WTR {} OUTQ {}\nID {}\nDEST {}\nConfigure stopped; no output.",
                                    self.fields[0].value.trim(),
                                    self.fields[1].value.trim(),
                                    id,
                                    self.fields[2].value.trim()
                                ),
                            ),
                        ))
                    }
                    Err(e) => self.fail(e),
                }
            }
            KeyCode::Tab => self.focus = (self.focus + 1) % 3,
            KeyCode::BackTab => self.focus = (self.focus + 2) % 3,
            KeyCode::Char(c) => self.fields[self.focus].insert_char(c),
            KeyCode::Backspace => self.fields[self.focus].delete_back(),
            KeyCode::Esc | KeyCode::F(3) | KeyCode::F(12) => return ScreenResult::back(),
            _ => {}
        }
        ScreenResult::none()
    }
    fn render(&mut self, f: &mut Frame) {
        let area = super::screen_area(f);
        let p = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Length(3),
                Constraint::Length(3),
                Constraint::Length(3),
                Constraint::Min(1),
                Constraint::Length(2),
            ])
            .split(area);
        classic::title(f, p[0], "L400CRTWTR", "Configure Synthetic Writer");
        for i in 0..3 {
            self.fields[i].active = i == self.focus;
            self.fields[i].render(f, p[i + 1]);
        }
        f.render_widget(
            Paragraph::new(self.status.clone())
                .style(STYLE_NORMAL)
                .wrap(Wrap { trim: false }),
            p[4],
        );
        classic::line(
            f,
            p[5],
            1,
            1,
            "F1=Help Enter=Review Tab=Next F12=Back",
            STYLE_NORMAL,
        );
        if let Some((_, dialog)) = &self.review {
            dialog.render(f, area);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::job_test_support::{server, status};
    use super::*;
    use l400::service::{Response, ResultTable};
    fn queue(id: &str) -> Response {
        Response {
            tables: vec![ResultTable {
                columns: ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"]
                    .map(String::from)
                    .to_vec(),
                rows: vec![vec![
                    Some("QSYS/TESTQ".into()),
                    Some(id.into()),
                    Some("false".into()),
                    Some("0".into()),
                ]],
            }],
            ..status("CPF0000", "queue")
        }
    }
    fn form(session: SessionContext) -> WriterConfig {
        let mut form = WriterConfig::new(session);
        for (field, value) in form.fields.iter_mut().zip(["TESTW", "QSYS/TESTQ", "SINK"]) {
            field.value = value.into();
        }
        form
    }
    fn enter(form: &mut WriterConfig) {
        form.handle_key(KeyEvent::new(
            KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ));
    }
    #[test]
    fn reviewed_identity_is_revalidated_and_sent_without_starting() {
        let (_root, session, worker) = server(vec![
            queue("identity1"),
            queue("identity1"),
            status("CPF0000", "configured"),
        ]);
        let mut form = form(session);
        enter(&mut form);
        assert!(form.review.is_some());
        enter(&mut form);
        let requests = worker.join().unwrap();
        let text = format!("{requests:?}");
        assert_eq!(requests.len(), 3);
        assert!(text.contains("L400CRTWTR"));
        assert!(
            requests[2]
                .arguments
                .iter()
                .any(|arg| arg == "OBJID('identity1')")
        );
        assert!(!text.contains("STRWTR"));
    }
    #[test]
    fn replacement_or_revocation_discards_review_without_configuration() {
        for response in [queue("replacement"), status("CPF9802", "revoked")] {
            let (_root, session, worker) = server(vec![queue("identity1"), response]);
            let mut form = form(session);
            enter(&mut form);
            enter(&mut form);
            assert!(form.review.is_none());
            assert!(!form.status.is_empty());
            assert_eq!(worker.join().unwrap().len(), 2);
        }
    }
    #[test]
    fn cancel_and_malformed_identity_never_configure() {
        let (_root, session, worker) = server(vec![queue("identity1")]);
        let mut form = form(session);
        enter(&mut form);
        form.handle_key(KeyEvent::new(
            KeyCode::F(12),
            crossterm::event::KeyModifiers::NONE,
        ));
        assert!(form.review.is_none());
        assert_eq!(worker.join().unwrap().len(), 1);
        let (_root, session, worker) = server(vec![queue("invalid identity")]);
        let mut form = self::form(session);
        enter(&mut form);
        assert!(form.review.is_none());
        assert_eq!(worker.join().unwrap().len(), 1);
    }
}
