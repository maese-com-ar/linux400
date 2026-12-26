//! Present the source before sending it to the authenticated job. F14 never
//! executes SQL by itself. The results panel cannot issue another statement.
use super::StrSeu;
use crate::screens::{Screen, str_sql::StrSql};
use crate::session::SourceDocument;
use crossterm::event::{KeyCode, KeyEvent};

pub(super) enum MemberSql {
    Confirm,
    Results(Box<StrSql>),
}

pub(super) fn help() -> Vec<String> {
    [
        "STRSEU - SQL source in the current job",
        "F3 saves and returns. F5 reloads. F6 opens line commands.",
        "F14 asks for confirmation. F12 keeps editing without running or saving.",
        "F10 saves changes, checks the member revision and submits SQL once.",
        "The whole member runs with your current authority and transaction.",
        "Changing data may take effect immediately. Review all lines first.",
        "Use Up/Down and F7/F8 to inspect the result. F19 sends it to an output queue.",
        "Enter reviews the queue. F10 sends once. F12 cancels or returns to the editor.",
    ]
    .map(String::from)
    .into()
}

fn checked_statement(
    source: SourceDocument,
    revision: Option<&str>,
    lines: &[String],
) -> Result<String, String> {
    if !source.source_type.eq_ignore_ascii_case("SQL")
        || Some(source.revision.as_str()) != revision
        || source.content != lines.join("\n")
        || source.content.trim().is_empty()
    {
        return Err("CPF0006 Source changed or empty. Reload before running SQL.".into());
    }
    Ok(source.content)
}

impl StrSeu {
    pub(super) fn confirm_sql(&mut self) {
        if !self
            .runtime
            .as_ref()
            .is_some_and(|session| session.uses_runtime())
            || self.revision.is_none()
        {
            self.status_msg = Some("CPF0006 SQL source requires an authenticated session.".into());
        } else if self.lines.iter().all(|line| line.trim().is_empty()) {
            self.status_msg = Some("CPF0006 Enter SQL before running this member.".into());
        } else {
            self.status_msg =
                Some("Run entire SQL member in this job? Data may change immediately.".into());
            self.sql = Some(MemberSql::Confirm);
        }
    }

    pub(super) fn sql_key(&mut self, key: KeyEvent) {
        match &mut self.sql {
            Some(MemberSql::Results(view)) if view.output_prompt_active() => {
                view.handle_key(key);
            }
            Some(MemberSql::Results(view)) => match key.code {
                KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => {
                    self.sql = None;
                    self.status_msg = Some("Returned from SQL results.".into());
                }
                KeyCode::F(7) | KeyCode::F(8) | KeyCode::F(19) | KeyCode::Up | KeyCode::Down => {
                    view.handle_key(key);
                }
                _ => {}
            },
            Some(MemberSql::Confirm) => match key.code {
                KeyCode::F(12) | KeyCode::F(3) | KeyCode::Esc => {
                    self.sql = None;
                    self.status_msg = Some("SQL cancelled. Continue editing.".into());
                }
                KeyCode::F(10) => {
                    self.sql = None;
                    if self.read_only || self.refuse_failed_load() || self.modified && !self.save()
                    {
                        return;
                    }
                    let result = self.sql_results();
                    match result {
                        Ok(view) => self.sql = Some(MemberSql::Results(Box::new(view))),
                        Err(error) => self.status_msg = Some(error),
                    }
                }
                _ => {}
            },
            None => {}
        }
    }

    fn sql_results(&self) -> Result<StrSql, String> {
        let session = self
            .runtime
            .as_ref()
            .ok_or("Authenticated runtime required")?;
        let (library, file, member) = self.member_parts().ok_or("Invalid member")?;
        let document = session.source_document(&format!("{library}/{file}"), member, None)?;
        let statement = checked_statement(document, self.revision.as_deref(), &self.lines)?;
        Ok(StrSql::from_member(session.clone(), statement))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::ScreenId;

    #[test]
    fn exact_text_only_and_no_implicit_statement_translation() {
        let sql = "select 'x''y' -- comment\n  as value\n";
        let lines: Vec<_> = sql.split('\n').map(String::from).collect();
        let document = |kind: &str| SourceDocument {
            content: sql.into(),
            revision: "abc".into(),
            source_type: kind.into(),
        };
        assert_eq!(
            checked_statement(document("SQL"), Some("abc"), &lines).unwrap(),
            sql
        );
        for revision in [None, Some("old")] {
            assert!(checked_statement(document("SQL"), revision, &lines).is_err());
        }
        assert!(checked_statement(document("SQL"), Some("abc"), &[]).is_err());
        assert!(checked_statement(document("C"), Some("abc"), &lines).is_err());
    }

    #[test]
    fn offline_readonly_and_cancel_never_publish_sql_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("TEST.SQL");
        std::fs::write(&path, "SELECT 1").unwrap();
        let mut editor = StrSeu::new(path.clone(), "QGPL/S/TEST.SQL".into(), ScreenId::Back, None);
        editor.lines = vec!["SELECT 2".into()];
        editor.modified = true;
        editor.handle_key(KeyCode::F(14).into());
        assert!(editor.sql.is_none());
        assert!(
            editor
                .status_msg
                .as_deref()
                .unwrap()
                .contains("authenticated")
        );
        editor.sql = Some(MemberSql::Confirm);
        for key in [KeyCode::Enter, KeyCode::Char('x'), KeyCode::F(14)] {
            editor.handle_key(key.into());
            assert!(matches!(editor.sql, Some(MemberSql::Confirm)));
        }
        editor.handle_key(KeyCode::F(12).into());
        assert!(editor.sql.is_none() && editor.modified);
        editor.read_only = true;
        editor.handle_key(KeyCode::F(14).into());
        assert!(editor.sql.is_none());
        assert_eq!(editor.lines, ["SELECT 2"]);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "SELECT 1");
    }
}
