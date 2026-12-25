//! Publish exactly the displayed table through the authenticated spool service.
//! Recheck both the session and destination at confirmation. A repeated
//! request for the same table, job and destination uses the same admission key.
use crate::{
    screens::{classic, screen_area, spool::sql_receipt},
    session::SessionContext,
    style::*,
    widgets::{
        InputField,
        help_bar::{HelpAction, HelpBar},
    },
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::{cl::quote_value, service::Response};
use ratatui::{Frame, layout::Rect};

pub(super) struct Prompt {
    job: String,
    text: String,
    queue: InputField,
    target: Option<String>,
    status: String,
}

fn queue_id(reply: &Response, target: &str) -> Result<String, String> {
    if reply.succeeded()
        && let [table] = reply.tables.as_slice()
        && table.columns == ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"]
        && let [row] = table.rows.as_slice()
        && let [Some(queue), Some(id), Some(held), Some(count)] = row.as_slice()
        && queue == target
        && !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|c| c.is_ascii_graphic())
        && matches!(held.as_str(), "YES" | "NO")
        && count.parse::<u64>().is_ok()
    {
        return Ok(id.clone());
    }
    Err("Unexpected queue identity. Check the destination and try again.".into())
}

impl Prompt {
    pub(super) fn new(session: &SessionContext, text: String) -> Result<Self, String> {
        let job = session
            .snapshot()
            .runtime_job_id
            .ok_or("Authenticated job required.")?;
        if text.is_empty() {
            return Err("Run a query before exporting its results.".into());
        }
        if text.len() > 65536
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(
                "Result contains control codes or exceeds 65536 bytes. Narrow the query.".into(),
            );
        }
        let mut queue = InputField::new("OUTQ (LIB/QUEUE)", 52).uppercase();
        queue.active = true;
        Ok(Self {
            job,
            text,
            queue,
            target: None,
            status: "Enter an authorized output queue to review the destination.".into(),
        })
    }

    fn review(&mut self, session: &SessionContext) -> Result<(), String> {
        let target = self.queue.value.as_str();
        if !target.split_once('/').is_some_and(|(lib, name)| {
            [lib, name]
                .into_iter()
                .all(|s| l400::object::validate_object_name(s).is_ok())
        }) {
            return Err("Enter a qualified LIB/QUEUE name.".into());
        }
        let response =
            session.execute_runtime("DSPOUTQ", &[format!("OUTQ({})", quote_value(target))])?;
        self.target = Some(queue_id(&response, target)?);
        self.queue.active = false;
        self.status = "Anyone authorized to manage this queue may read the output.".into();
        Ok(())
    }

    fn publish(&self, session: &SessionContext, id: &str) -> Result<String, String> {
        if session.snapshot().runtime_job_id.as_ref() != Some(&self.job) {
            return Err("Job changed. Run the query again.".into());
        }
        let key =
            l400::spool::digest(format!("STRSQL\0{}\0{id}\0{}", self.job, self.text).as_bytes());
        let response = session.execute_runtime(
            "L400SPOOL",
            &[
                format!("OUTQ({})", quote_value(&self.queue.value)),
                format!("OUTQID({})", quote_value(id)),
                format!("KEY({key})"),
                "NAME(STRSQL)".into(),
                format!("TEXT({})", quote_value(&self.text)),
            ],
        )?;
        sql_receipt(&response, &self.job, &self.queue.value, id, &self.text)
    }

    pub(super) fn handle(&mut self, key: KeyEvent, session: &SessionContext) -> Option<String> {
        match key.code {
            KeyCode::F(12) | KeyCode::Esc | KeyCode::F(3) => {
                return Some("SQL output cancelled.".into());
            }
            KeyCode::F(10) if self.target.is_some() => {
                return Some(
                    self.publish(session, self.target.as_deref()?)
                        .unwrap_or_else(|e| e),
                );
            }
            _ if self.target.is_some() => {}
            KeyCode::Enter => {
                if let Err(e) = self.review(session) {
                    self.status = e;
                }
            }
            KeyCode::Backspace => self.queue.delete_back(),
            KeyCode::Delete => self.queue.delete_forward(),
            KeyCode::Left => self.queue.move_left(),
            KeyCode::Right => self.queue.move_right(),
            KeyCode::Home => self.queue.move_home(),
            KeyCode::End => self.queue.move_end(),
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL) && c.is_ascii_graphic() =>
            {
                self.queue.insert_char(c)
            }
            _ => {}
        }
        None
    }

    pub(super) fn render(&self, frame: &mut Frame) {
        let area = screen_area(frame);
        classic::title(frame, area, "STRSQL", "Send query result to output queue");
        classic::line(
            frame,
            area,
            3,
            2,
            format!(
                "STRSQL   {} bytes   Tab-separated table with headings",
                self.text.len()
            ),
            STYLE_NORMAL,
        );
        self.queue.render(
            frame,
            Rect::new(area.x + 2, area.y + 5, area.width.saturating_sub(4), 1),
        );
        classic::line(frame, area, 8, 2, &self.status, STYLE_NORMAL);
        classic::line(
            frame,
            area,
            10,
            2,
            "Sending the same result again in this job reuses its spool number.",
            STYLE_NORMAL,
        );
        let action = if self.target.is_some() {
            HelpAction::new("F10", "Send")
        } else {
            HelpAction::new("Enter", "Review")
        };
        HelpBar::new()
            .actions(vec![action, HelpAction::new("F12", "Cancel")])
            .render(
                frame,
                Rect::new(
                    area.x + 2,
                    area.bottom().saturating_sub(2),
                    area.width.saturating_sub(4),
                    2,
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use l400::service::{PROTOCOL_VERSION, ResultTable};

    #[test]
    fn admission_requires_the_reviewed_queue_not_just_any_valid_table() {
        let mut reply = Response {
            version: PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![ResultTable {
                columns: ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"]
                    .map(String::from)
                    .into(),
                rows: vec![
                    ["LIB/PRINT", "object-id", "YES", "3"]
                        .map(|s| Some(s.into()))
                        .into(),
                ],
            }],
        };
        assert_eq!(queue_id(&reply, "LIB/PRINT").unwrap(), "object-id");
        assert!(queue_id(&reply, "LIB/OTHER").is_err());
        reply.tables[0].rows[0][1] = None;
        assert!(queue_id(&reply, "LIB/PRINT").is_err());
        reply.tables.clear();
        assert!(queue_id(&reply, "LIB/PRINT").is_err());
    }
}
