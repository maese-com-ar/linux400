use crate::screens::classic;
use crate::widgets::confirm_dialog::ConfirmDialog;
use crossterm::event::{KeyCode, KeyEvent};
use l400::auth::{
    L400Authority, get_object_authorities, grant_object_authority, revoke_object_authority,
};
use l400::{describe_object, read_string_attr, resolve_l400_root};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};
use std::collections::VecDeque;
use std::path::PathBuf;

use crate::cl_parser::{extract_command_arg, tokenize_cl_command};
use crate::screens::{Screen, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone, Debug, PartialEq, Eq)]
struct AuthRow {
    user: String,
    id: Option<String>,
    authority: String,
    origin: String,
}

pub struct ObjectAuthority {
    object_spec: String,
    object_type: String,
    session: SessionContext,
    object_path: PathBuf,
    table: SubfileTable,
    rows: Vec<AuthRow>,
    status: String,
    grant_prompt: bool,
    grant_buffer: String,
    queued: VecDeque<(AuthRow, String)>,
    active: Option<AuthRow>,
    object_id: Option<String>,
    active_object_id: Option<String>,
    confirmation: Option<ConfirmDialog>,
}

impl ObjectAuthority {
    pub fn new(data: Option<&str>, session: SessionContext) -> Self {
        let object_spec = data
            .and_then(extract_object_spec)
            .unwrap_or_else(|| format!("{}/{}", session.snapshot().current_library, "*ALL"));
        let object_path = object_path(&object_spec, &session);
        let mut screen = Self {
            session,
            object_spec,
            object_type: "*FILE".into(),
            object_path,
            table: SubfileTable::new(
                vec!["Opt", "Profile", "Authority", "Origin", "ID"],
                vec![4, 18, 14, 14, 12],
            )
            .with_title("Object authorities"),
            rows: Vec::new(),
            status: String::new(),
            grant_prompt: false,
            grant_buffer: String::new(),
            queued: VecDeque::new(),
            active: None,
            object_id: None,
            active_object_id: None,
            confirmation: None,
        };
        screen.refresh();
        screen
    }

    fn refresh(&mut self) {
        let selected = self
            .table
            .selected()
            .and_then(|index| self.rows.get(index))
            .cloned();
        self.rows.clear();
        self.object_id = None;
        if self.session.uses_runtime() {
            match self.session.catalog_objects(
                "DSPOBJD",
                &[format!("OBJ({})", l400::cl::quote_value(&self.object_spec))],
            ) {
                Ok(rows) if rows.len() == 1 => {
                    self.object_id = rows[0].get("ID").cloned();
                    self.object_type = rows[0].get("TYPE").cloned().unwrap_or_default()
                }
                Ok(_) => {
                    self.status = "Select one object.".into();
                    self.sync_table();
                    return;
                }
                Err(error) => {
                    self.status = error;
                    self.sync_table();
                    return;
                }
            }
            match self.session.catalog_objects(
                "DSPOBJAUT",
                &[
                    format!("OBJ({})", l400::cl::quote_value(&self.object_spec)),
                    format!("OBJTYPE({})", self.object_type),
                ],
            ) {
                Ok(rows) => {
                    self.rows = rows
                        .into_iter()
                        .map(|row| AuthRow {
                            user: row.get("PROFILE").cloned().unwrap_or_default(),
                            id: row.get("ID").cloned(),
                            authority: row.get("AUTHORITY").cloned().unwrap_or_default(),
                            origin: row
                                .get("TYPE")
                                .cloned()
                                .unwrap_or_default()
                                .to_ascii_lowercase(),
                        })
                        .collect();
                    self.status = format!("{} authority entries loaded.", self.rows.len());
                }
                Err(error) => {
                    self.queued.clear();
                    self.status = error;
                }
            }
            self.sync_table();
            self.restore_selection(selected.as_ref());
            return;
        }
        self.object_id = read_string_attr(&self.object_path, l400::object::L400_ID_ATTR)
            .ok()
            .flatten();
        match get_object_authorities(&self.object_path) {
            Ok(auths) => {
                let manifest =
                    read_string_attr(&self.object_path, l400::auth::L400_AUTH_MANIFEST_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                self.rows = auths
                    .into_iter()
                    .map(|(user, authority)| AuthRow {
                        id: None,
                        origin: manifest_origin(&manifest, &user),
                        user,
                        authority: authority.to_string(),
                    })
                    .collect();
                if let Ok(object) = describe_object(&self.object_path)
                    && let Some(owner) = object.owner
                    && !owner.is_empty()
                    && !self.rows.iter().any(|row| row.user == owner)
                {
                    self.rows.push(AuthRow {
                        id: None,
                        user: owner,
                        authority: "*ALL".to_string(),
                        origin: "owner".to_string(),
                    });
                }
                self.rows.sort_by(|left, right| left.user.cmp(&right.user));
                self.sync_table();
                self.status = format!("{} authority entries loaded.", self.rows.len());
            }
            Err(error) => {
                self.rows.clear();
                self.sync_table();
                self.status = format!("Error loading authorities: {error}");
            }
        }
        self.restore_selection(selected.as_ref());
    }

    fn restore_selection(&mut self, target: Option<&AuthRow>) {
        if let Some(target) = target
            && let Some(index) = self.rows.iter().position(|row| {
                row.user == target.user && row.origin == target.origin && row.id == target.id
            })
        {
            self.table.select(index);
        }
    }

    fn sync_table(&mut self) {
        self.table.set_rows(
            self.rows
                .iter()
                .map(|row| {
                    vec![
                        " ".to_string(),
                        row.user.clone(),
                        row.authority.clone(),
                        row.origin.clone(),
                        row.id.clone().unwrap_or_default(),
                    ]
                })
                .collect(),
        );
    }

    fn selected_user(&self) -> Option<&str> {
        self.table
            .selected()
            .and_then(|index| self.rows.get(index))
            .map(|row| row.user.as_str())
    }

    fn finish_grant(&mut self) {
        if !self.validate_active() {
            self.grant_prompt = false;
            return;
        }
        let input = self.grant_buffer.trim().to_uppercase();
        self.grant_prompt = false;
        self.grant_buffer.clear();
        let mut parts = input.split_whitespace();
        let Some(user) = parts.next() else {
            self.queued.clear();
            self.status = "Grant requires USER and optional AUT.".to_string();
            return;
        };
        let (keyword, user) = if let Some(group) = user.strip_prefix("GROUP:") {
            ("GROUP", group)
        } else {
            ("USER", user.strip_prefix("USER:").unwrap_or(user))
        };
        let authority = parts.next().unwrap_or("*USE");
        if user.is_empty() || parts.next().is_some() {
            self.queued.clear();
            self.status = "Specify USER:name or GROUP:name and one authority.".into();
            return;
        }
        let Ok(authority) = authority.parse::<L400Authority>() else {
            self.queued.clear();
            self.status = format!("Invalid authority {authority}.");
            return;
        };
        if self.session.uses_runtime() {
            match self.session.execute_runtime(
                "GRTOBJAUT",
                &[
                    format!("OBJ({})", l400::cl::quote_value(&self.object_spec)),
                    format!("OBJTYPE({})", self.object_type),
                    format!("{keyword}({})", l400::cl::quote_value(user)),
                    format!("AUT({authority})"),
                ],
            ) {
                Ok(_) => self.refresh(),
                Err(error) => {
                    self.queued.clear();
                    self.status = error;
                }
            }
            return;
        }
        if keyword == "GROUP" {
            self.queued.clear();
            self.status = "Group authorities require the runtime service.".into();
            return;
        }
        match grant_object_authority(&self.object_path, user, authority) {
            Ok(_) => {
                self.status = format!("{authority} granted to {user}.");
                self.refresh();
            }
            Err(error) => {
                self.queued.clear();
                self.status = format!("Error granting authority: {error}");
            }
        }
    }

    fn revoke_selected(&mut self) {
        if !self.validate_active() {
            return;
        }
        let Some(user) = self.selected_user().map(str::to_string) else {
            self.status = "No authority row selected.".to_string();
            return;
        };
        if self.session.uses_runtime() {
            let row = self.table.selected().and_then(|index| self.rows.get(index));
            if row.is_some_and(|row| row.origin == "owner") {
                self.queued.clear();
                self.status = "Owner authority cannot be revoked.".into();
                return;
            }
            let keyword = if row.is_some_and(|row| row.origin == "group") {
                "GROUP"
            } else {
                "USER"
            };
            let subject = if keyword == "GROUP" {
                let Some(id) = row.and_then(|row| row.id.as_ref()) else {
                    self.queued.clear();
                    self.status = "Refresh group identity before revocation.".into();
                    return;
                };
                format!("*GID:{id}")
            } else {
                user.clone()
            };
            match self.session.execute_runtime(
                "RVKOBJAUT",
                &[
                    format!("OBJ({})", l400::cl::quote_value(&self.object_spec)),
                    format!("OBJTYPE({})", self.object_type),
                    format!("{keyword}({})", l400::cl::quote_value(&subject)),
                    "AUT(*ALL)".into(),
                ],
            ) {
                Ok(_) => self.refresh(),
                Err(error) => {
                    self.queued.clear();
                    self.status = error;
                }
            }
            return;
        }
        if user.starts_with('*')
            || self
                .rows
                .iter()
                .any(|row| row.user == user && row.origin == "owner")
        {
            self.queued.clear();
            self.status = format!("{user} is not revocable from this option.");
            return;
        }
        match revoke_object_authority(&self.object_path, &user) {
            Ok(_) => {
                self.status = format!("Authority revoked for {user}.");
                self.refresh();
            }
            Err(error) => {
                self.queued.clear();
                self.status = format!("Error revoking authority: {error}");
            }
        }
    }
    fn validate_active(&mut self) -> bool {
        let Some(target) = self.active.clone() else {
            return true;
        };
        let id = self.active_object_id.clone();
        self.refresh();
        if self.object_id == id
            && let Some(index) = self.rows.iter().position(|row| row == &target)
        {
            self.table.select(index);
            true
        } else {
            self.queued.clear();
            self.status = "Error: object or authority changed; remaining options cancelled.".into();
            false
        }
    }

    fn process_options(&mut self) {
        while let Some((row, option)) = self.queued.pop_front() {
            self.active = Some(row.clone());
            if !self.validate_active() {
                return;
            }
            match option.as_str() {
                "1" => {
                    self.grant_prompt = true;
                    self.grant_buffer.clear();
                }
                "4" => {
                    self.confirmation = Some(ConfirmDialog::new(
                        "Revoke authority",
                        format!("Revoke {} ({})?", row.user, row.origin),
                    ))
                }
                _ => {
                    self.queued.clear();
                    self.status = format!("Invalid option {option}; remaining options cancelled.");
                }
            }
            if self.grant_prompt || self.confirmation.is_some() {
                return;
            }
        }
        self.active = None;
    }

    fn cancel_options(&mut self) {
        self.queued.clear();
        self.active = None;
        self.grant_prompt = false;
        self.grant_buffer.clear();
        self.confirmation = None;
        self.status = "Operation cancelled; remaining options cancelled.".into();
    }
}

impl Screen for ObjectAuthority {
    fn contextual_help(&self) -> Vec<String> {
        vec![if self.confirmation.is_some() {
            "Enter revokes the captured authority. F12/Esc cancels the remaining options."
        } else if self.grant_prompt {
            "Enter grants USER:name or GROUP:name followed by one authority (default *USE). F12/Esc cancels the remaining options."
        } else {
            "Enter submits all Opt rows in order. 1=Grant 4=Revoke; each revocation requires confirmation. F5 preserves the selected subject."
        }.into()]
    }

    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(7),
                Constraint::Min(0),
                Constraint::Length(1),
                Constraint::Length(2),
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.table.render(frame, chunks[1]);
        self.render_status(frame, chunks[2]);
        self.render_help(frame, chunks[3]);
        if let Some(dialog) = &self.confirmation {
            dialog.render(frame, crate::screens::screen_area(frame));
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.confirmation.is_some() {
            if key.code == KeyCode::Enter {
                self.confirmation = None;
                self.revoke_selected();
                self.process_options();
            } else if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
                self.cancel_options();
            }
            return ScreenResult::none();
        }
        if self.grant_prompt {
            return match key.code {
                KeyCode::Enter => {
                    self.finish_grant();
                    self.process_options();
                    ScreenResult::none()
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.cancel_options();
                    ScreenResult::none()
                }
                KeyCode::Backspace => {
                    self.grant_buffer.pop();
                    ScreenResult::none()
                }
                KeyCode::Char(c) => {
                    self.grant_buffer.push(c.to_ascii_uppercase());
                    ScreenResult::none()
                }
                _ => ScreenResult::none(),
            };
        }

        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        if key.code == KeyCode::Enter {
            self.active_object_id = self.object_id.clone();
            self.queued = self
                .table
                .take_options()
                .into_iter()
                .filter_map(|(index, option)| {
                    self.rows.get(index).cloned().map(|row| (row, option))
                })
                .collect();
            self.process_options();
            return ScreenResult::none();
        }
        match key.code {
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => ScreenResult::back(),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Up => {
                self.table.select_prev();
                ScreenResult::none()
            }
            KeyCode::Down => {
                self.table.select_next();
                ScreenResult::none()
            }
            KeyCode::PageUp => {
                self.table.page_up();
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.table.page_down();
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl ObjectAuthority {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        classic::title(frame, area, "", "Display Object Authority");
        classic::line(
            frame,
            area,
            2,
            1,
            format!("Object . . . . . . . : {}", self.object_spec),
            STYLE_NORMAL,
        );
        let text = if self.grant_prompt {
            format!("Grant USER:name or GROUP:name AUT: {}", self.grant_buffer)
        } else {
            "Type options, press Enter.   1=Grant  4=Revoke".into()
        };
        classic::line(frame, area, 4, 1, text, STYLE_NORMAL);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let cpf = if self.status.to_ascii_lowercase().contains("error")
            || self.status.to_ascii_lowercase().contains("invalid")
        {
            CpfMessage::error("CPF9898", self.status.clone())
        } else {
            CpfMessage::info("CPF0000", self.status.clone())
        };
        cpf.render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let actions = if self.grant_prompt || self.confirmation.is_some() {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Confirm"),
                HelpAction::new("F12", "Cancel batch"),
            ]
        } else {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("1", "Grant"),
                HelpAction::new("4", "Revoke"),
                HelpAction::new("F12", "Cancel"),
            ]
        };
        HelpBar::new()
            .command("DSPOBJAUT")
            .actions(actions)
            .render(frame, area);
    }
}

fn extract_object_spec(command: &str) -> Option<String> {
    let tokens = tokenize_cl_command(command);
    extract_command_arg(&tokens[1..], "OBJ")
        .or_else(|| tokens.get(1).cloned())
        .map(|value| value.trim().to_uppercase())
}

fn object_path(spec: &str, session: &SessionContext) -> PathBuf {
    let root = resolve_l400_root();
    if let Some((library, object)) = spec.split_once('/') {
        root.join(library.trim()).join(object.trim())
    } else {
        root.join(session.snapshot().current_library)
            .join(spec.trim())
    }
}

fn manifest_origin(manifest: &str, user: &str) -> String {
    let prefix = format!("{user}:");
    manifest
        .split("entries=")
        .nth(1)
        .and_then(|entries| entries.split(";flat=").next())
        .and_then(|entries| {
            entries
                .split(',')
                .find(|entry| entry.starts_with(&prefix))
                .and_then(|entry| entry.rsplit(':').next())
        })
        .unwrap_or_else(|| {
            if user == "*PUBLIC" {
                "public"
            } else {
                "explicit"
            }
        })
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_origin_reads_explicit_entry_origin() {
        let manifest = "version=2;entries=*PUBLIC:-:*USE:public,QPGMR:1000:*ALL:explicit;flat=*PUBLIC:*USE,QPGMR:*ALL";
        assert_eq!(manifest_origin(manifest, "QPGMR"), "explicit");
        assert_eq!(manifest_origin(manifest, "*PUBLIC"), "public");
    }

    #[test]
    fn grant_and_revoke_updates_real_authority_matrix() {
        let root = tempfile::tempdir().expect("tempdir");
        l400::bootstrap_l400_root(root.path()).expect("bootstrap");
        let object_path = l400::create_object_with_metadata(
            &root.path().join("QGPL"),
            "AUTHOBJ",
            "*PGM",
            Some("CL"),
            Some("hello"),
        )
        .expect("object");

        let mut screen = ObjectAuthority {
            session: SessionContext::new(991),
            object_spec: "QGPL/AUTHOBJ".to_string(),
            object_type: "*PGM".into(),
            object_path,
            table: SubfileTable::new(
                vec!["Opt", "Profile", "Authority", "Origin", "ID"],
                vec![4, 18, 14, 14, 12],
            ),
            rows: Vec::new(),
            status: String::new(),
            grant_prompt: false,
            grant_buffer: "QPGMR *ALL".to_string(),
            queued: VecDeque::new(),
            active: None,
            object_id: None,
            active_object_id: None,
            confirmation: None,
        };

        screen.finish_grant();
        assert!(
            screen
                .rows
                .iter()
                .any(|row| row.user == "QPGMR" && row.authority == "*ALL")
        );

        let qpgmr_index = screen
            .rows
            .iter()
            .position(|row| row.user == "QPGMR")
            .expect("QPGMR row");
        for _ in 0..qpgmr_index {
            screen.table.select_next();
        }
        screen.revoke_selected();
        assert!(!screen.rows.iter().any(|row| row.user == "QPGMR"));
    }
    fn fixture() -> (tempfile::TempDir, ObjectAuthority) {
        let root = tempfile::tempdir().unwrap();
        l400::bootstrap_l400_root(root.path()).unwrap();
        let object_path = l400::create_object_with_metadata(
            &root.path().join("QGPL"),
            "AUTHOBJ",
            "*PGM",
            None,
            None,
        )
        .unwrap();
        for user in ["AA", "BB"] {
            grant_object_authority(&object_path, user, L400Authority::Use).unwrap();
        }
        let mut screen = ObjectAuthority {
            session: SessionContext::new(991),
            object_spec: "QGPL/AUTHOBJ".into(),
            object_type: "*PGM".into(),
            object_path,
            table: SubfileTable::new(
                vec!["Opt", "Profile", "Authority", "Origin", "ID"],
                vec![4, 18, 14, 14, 12],
            ),
            rows: Vec::new(),
            status: String::new(),
            grant_prompt: false,
            grant_buffer: String::new(),
            queued: VecDeque::new(),
            active: None,
            object_id: None,
            active_object_id: None,
            confirmation: None,
        };
        screen.refresh();
        (root, screen)
    }

    fn option(screen: &mut ObjectAuthority, user: &str, option: char) {
        let index = screen.rows.iter().position(|row| row.user == user).unwrap();
        screen.table.select(index);
        screen.handle_key(KeyEvent::from(KeyCode::Char(option)));
    }

    #[test]
    fn multiple_revocations_capture_subjects_and_confirm_each() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '4');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.contextual_help()[0].contains("revokes"));
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(!screen.rows.iter().any(|row| row.user == "AA"));
        assert!(screen.rows.iter().any(|row| row.user == "BB"));
        assert!(screen.confirmation.is_some());
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(!screen.rows.iter().any(|row| row.user == "BB"));
    }

    #[test]
    fn cancel_revoke_or_grant_stops_remaining_authorities() {
        for option_code in ['1', '4'] {
            let (_root, mut screen) = fixture();
            option(&mut screen, "AA", option_code);
            option(&mut screen, "BB", '4');
            screen.handle_key(KeyEvent::from(KeyCode::Enter));
            for (width, height) in [(80, 24), (132, 27)] {
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))
                        .unwrap();
                terminal.draw(|frame| screen.render(frame)).unwrap();
                let text: String = terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect();
                assert!(text.contains("Cancel batch"));
            }
            screen.handle_key(KeyEvent::from(KeyCode::F(12)));
            assert!(screen.queued.is_empty());
            assert!(screen.rows.iter().any(|row| row.user == "BB"));
        }
    }

    #[test]
    fn concurrent_authority_change_prevents_revocation() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '4');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        grant_object_authority(&screen.object_path, "AA", L400Authority::All).unwrap();
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.status.contains("changed"));
        assert!(screen.queued.is_empty());
        assert!(
            screen
                .rows
                .iter()
                .any(|row| row.user == "AA" && row.authority == "*ALL")
        );
        assert!(screen.rows.iter().any(|row| row.user == "BB"));
    }

    #[test]
    fn invalid_grant_stops_remaining_options() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '1');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        screen.grant_buffer = "CC *INVALID".into();
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.status.contains("Invalid authority"));
        assert!(screen.queued.is_empty());
        assert!(screen.confirmation.is_none());
    }
}
