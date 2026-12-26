use crate::screens::classic;
use crate::widgets::confirm_dialog::ConfirmDialog;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{
    copy_object, create_object_with_metadata, describe_object, list_objects, read_string_attr,
    resolve_l400_root, write_string_attr,
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};
use std::collections::VecDeque;
use std::path::PathBuf;

use crate::screens::{Screen, ScreenResult};
use crate::style::*;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone, Debug)]
struct ProfileInfo {
    name: String,
    id: Option<String>,
    uid: String,
    status: String,
    text: String,
    last_signon: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditMode {
    Create,
    Copy,
    Rename,
}

pub struct WrkUsrPrf {
    root_path: PathBuf,
    profiles: Vec<ProfileInfo>,
    table: SubfileTable,
    edit_mode: Option<EditMode>,
    edit_buffer: String,
    detail: Option<String>,
    status: String,
    queued: VecDeque<(ProfileInfo, String)>,
    active: Option<ProfileInfo>,
    confirmation: Option<ConfirmDialog>,
}

impl WrkUsrPrf {
    pub fn new() -> Self {
        Self::with_root(resolve_l400_root())
    }

    fn with_root(root_path: PathBuf) -> Self {
        let mut screen = Self {
            root_path,
            profiles: Vec::new(),
            table: SubfileTable::new(
                vec!["Opt", "Profile", "UID", "Status", "Last signon", "Text"],
                vec![4, 16, 8, 12, 14, 28],
            )
            .with_title("User profiles"),
            edit_mode: None,
            edit_buffer: String::new(),
            detail: None,
            status: String::new(),
            queued: VecDeque::new(),
            active: None,
            confirmation: None,
        };
        screen.refresh();
        screen
    }

    fn qsys_path(&self) -> PathBuf {
        self.root_path.join("QSYS")
    }

    fn refresh(&mut self) {
        let selected = self.selected_profile().cloned();
        self.profiles = list_objects(&self.qsys_path())
            .unwrap_or_default()
            .into_iter()
            .filter(|object| object.objtype == "*USRPRF")
            .map(|object| {
                let disabled = read_string_attr(&object.path, "user.l400.disabled")
                    .ok()
                    .flatten()
                    .is_some();
                let uid = read_string_attr(&object.path, l400::object::L400_OWNER_UID_ATTR)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string());
                let last_signon = read_string_attr(&object.path, "user.l400.last_signon")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string());
                ProfileInfo {
                    id: read_string_attr(&object.path, l400::object::L400_ID_ATTR)
                        .ok()
                        .flatten(),
                    name: object.name,
                    uid,
                    status: if disabled { "*DISABLED" } else { "*ENABLED" }.to_string(),
                    text: object.text.unwrap_or_default(),
                    last_signon,
                }
            })
            .collect();
        self.profiles
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.sync_table();
        if let Some(target) = selected
            && let Some(index) = self.target_index(&target)
        {
            self.table.select(index);
        }
    }

    fn sync_table(&mut self) {
        let rows = self
            .profiles
            .iter()
            .map(|profile| {
                vec![
                    " ".to_string(),
                    profile.name.clone(),
                    profile.uid.clone(),
                    profile.status.clone(),
                    profile.last_signon.clone(),
                    profile.text.clone(),
                ]
            })
            .collect::<Vec<_>>();
        self.table.set_rows(rows);
    }

    fn selected_profile(&self) -> Option<&ProfileInfo> {
        self.table
            .selected()
            .and_then(|index| self.profiles.get(index))
            .or_else(|| self.profiles.first())
    }

    fn selected_path(&self) -> Option<std::path::PathBuf> {
        self.selected_profile()
            .map(|profile| self.qsys_path().join(&profile.name))
    }

    fn begin_edit(&mut self, mode: EditMode, initial: impl Into<String>) {
        self.edit_mode = Some(mode);
        self.edit_buffer = initial.into();
    }

    fn finish_edit(&mut self) {
        if !self.validate_active() {
            self.edit_mode = None;
            return;
        }
        let Some(mode) = self.edit_mode.take() else {
            return;
        };
        let value = self.edit_buffer.trim().to_uppercase();
        self.edit_buffer.clear();
        if value.is_empty() {
            self.queued.clear();
            self.status = "Profile name is required.".to_string();
            return;
        }

        if let Err(error) = l400::object::validate_object_name(&value) {
            self.queued.clear();
            self.status = format!("Error: {error}");
            return;
        }
        match mode {
            EditMode::Create => {
                match create_object_with_metadata(
                    &self.qsys_path(),
                    &value,
                    "*USRPRF",
                    Some("USRPRF"),
                    Some("Waimanu Linux user profile"),
                ) {
                    Ok(_) => self.status = format!("Profile {value} created."),
                    Err(error) => self.status = format!("Error creating profile {value}: {error}"),
                }
            }
            EditMode::Copy => {
                let Some(source) = self.selected_path() else {
                    self.status = "No profile selected.".to_string();
                    return;
                };
                match copy_object(&source, &self.qsys_path().join(&value)) {
                    Ok(_) => self.status = format!("Profile copied to {value}."),
                    Err(error) => self.status = format!("Error copying profile: {error}"),
                }
            }
            EditMode::Rename => {
                let Some(source) = self.selected_path() else {
                    self.status = "No profile selected.".to_string();
                    return;
                };
                if self.qsys_path().join(&value).exists() {
                    self.queued.clear();
                    self.status = "Error: destination already exists.".into();
                    return;
                }
                match std::fs::rename(&source, self.qsys_path().join(&value)) {
                    Ok(_) => self.status = format!("Profile renamed to {value}."),
                    Err(error) => self.status = format!("Error renaming profile: {error}"),
                }
            }
        }
        if self.status.starts_with("Error") {
            self.queued.clear();
        }
        self.refresh();
    }

    fn disable_selected(&mut self) {
        if !self.validate_active() {
            return;
        }
        let Some(path) = self.selected_path() else {
            self.status = "No profile selected.".to_string();
            return;
        };
        match write_string_attr(&path, "user.l400.disabled", "yes") {
            Ok(_) => self.status = "Profile disabled.".to_string(),
            Err(error) => self.status = format!("Error disabling profile: {error}"),
        }
        if self.status.starts_with("Error") {
            self.queued.clear();
        }
        self.refresh();
    }

    fn show_detail(&mut self) {
        let Some(path) = self.selected_path() else {
            self.status = "No profile selected.".to_string();
            return;
        };
        self.detail = match describe_object(&path) {
            Ok(object) => Some(format!(
                "Profile: {}\nUID: {}\nStatus: {}\nAuthorities: owner={} public={}\nLast signon: {}",
                object.name,
                self.selected_profile()
                    .map(|profile| profile.uid.as_str())
                    .unwrap_or("-"),
                self.selected_profile()
                    .map(|profile| profile.status.as_str())
                    .unwrap_or("-"),
                object.owner.unwrap_or_else(|| "-".to_string()),
                object.public_auth.unwrap_or_else(|| "*NONE".to_string()),
                self.selected_profile()
                    .map(|profile| profile.last_signon.as_str())
                    .unwrap_or("-")
            )),
            Err(error) => {
                self.queued.clear();
                Some(format!("Error displaying profile: {error}"))
            }
        };
    }
    fn target_index(&self, target: &ProfileInfo) -> Option<usize> {
        self.profiles
            .iter()
            .position(|row| row.name == target.name && row.id == target.id)
    }

    fn validate_active(&mut self) -> bool {
        let Some(target) = self.active.clone() else {
            return true;
        };
        self.refresh();
        if let Some(index) = self.target_index(&target) {
            self.table.select(index);
            true
        } else {
            self.queued.clear();
            self.status = format!(
                "Error: profile {} changed or disappeared; remaining options cancelled.",
                target.name
            );
            false
        }
    }

    fn process_options(&mut self) {
        while let Some((target, option)) = self.queued.pop_front() {
            self.active = Some(target.clone());
            if !self.validate_active() {
                return;
            }
            match option.as_str() {
                "2" => self.begin_edit(EditMode::Create, ""),
                "3" => self.begin_edit(EditMode::Copy, ""),
                "4" => {
                    self.confirmation = Some(ConfirmDialog::new(
                        "Disable profile",
                        format!("Disable {}?", target.name),
                    ))
                }
                "5" => self.show_detail(),
                "7" => self.begin_edit(EditMode::Rename, target.name),
                _ => {
                    self.queued.clear();
                    self.status = format!("Invalid option {option}; remaining options cancelled.");
                }
            }
            if self.edit_mode.is_some() || self.confirmation.is_some() || self.detail.is_some() {
                return;
            }
        }
        self.active = None;
    }

    fn cancel_options(&mut self) {
        self.queued.clear();
        self.active = None;
        self.edit_mode = None;
        self.edit_buffer.clear();
        self.confirmation = None;
        self.status = "Operation cancelled; remaining options cancelled.".into();
    }
}

impl Screen for WrkUsrPrf {
    fn displayed_status(&self) -> Option<&str> {
        Some(self.status.as_str())
    }

    fn contextual_help(&self) -> Vec<String> {
        let help = if self.confirmation.is_some() {
            "Enter disables the captured profile. F12/Esc cancels the remaining options."
        } else if self.edit_mode.is_some() {
            "Enter submits the profile name. F12/Esc cancels this entry and the remaining options."
        } else if self.detail.is_some() {
            "F12/Esc closes the profile detail and continues the remaining options."
        } else {
            "Enter submits all Opt rows in order: 2=Create 3=Copy 4=Disable 5=Display 7=Rename. F5 preserves the selected profile."
        };
        vec![help.into()]
    }

    fn render(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(7), // Header
                Constraint::Min(0),    // Table
                Constraint::Length(1), // Ruler line
                Constraint::Length(1), // Status
                Constraint::Length(2), // Help
            ])
            .split(crate::screens::screen_area(frame));

        self.render_header(frame, chunks[0]);
        self.table.render(frame, chunks[1]);
        render_ruler(frame, chunks[2]);
        self.render_status(frame, chunks[3]);
        self.render_help(frame, chunks[4]);
        if let Some(dialog) = &self.confirmation {
            dialog.render(frame, crate::screens::screen_area(frame));
        }
        if let Some(detail) = &self.detail {
            let area = chunks[1];
            frame.render_widget(
                ratatui::widgets::Paragraph::new(detail.as_str()).style(STYLE_NORMAL),
                area,
            );
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if self.confirmation.is_some() {
            if key.code == KeyCode::Enter {
                self.confirmation = None;
                self.disable_selected();
                self.process_options();
            } else if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
                self.cancel_options();
            }
            return ScreenResult::none();
        }
        if self.detail.is_some() {
            if matches!(key.code, KeyCode::F(12) | KeyCode::Esc) {
                self.detail = None;
                self.process_options();
            }
            return ScreenResult::none();
        }
        if self.edit_mode.is_some() {
            return match key.code {
                KeyCode::Enter => {
                    self.finish_edit();
                    self.process_options();
                    ScreenResult::none()
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.cancel_options();
                    ScreenResult::none()
                }
                KeyCode::Backspace => {
                    self.edit_buffer.pop();
                    ScreenResult::none()
                }
                KeyCode::Char(c) => {
                    self.edit_buffer.push(c.to_ascii_uppercase());
                    ScreenResult::none()
                }
                _ => ScreenResult::none(),
            };
        }

        if self.table.edit_option(key) {
            return ScreenResult::none();
        }
        if key.code == KeyCode::Enter {
            self.queued = self
                .table
                .take_options()
                .into_iter()
                .filter_map(|(index, option)| {
                    self.profiles
                        .get(index)
                        .cloned()
                        .map(|target| (target, option))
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
            KeyCode::PageUp => {
                self.table.page_up();
                ScreenResult::none()
            }
            KeyCode::PageDown => {
                self.table.page_down();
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
            _ => ScreenResult::none(),
        }
    }
}

impl WrkUsrPrf {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        classic::title(frame, area, "", "Work with User Profiles");
        if let Some(mode) = &self.edit_mode {
            let label = match mode {
                EditMode::Create => "Create profile",
                EditMode::Copy => "Copy to profile",
                EditMode::Rename => "New profile name",
            };
            classic::line(
                frame,
                area,
                2,
                1,
                format!("{label}: {}", self.edit_buffer),
                STYLE_NORMAL,
            );
        }
        classic::line(
            frame,
            area,
            4,
            1,
            "Type options, press Enter.",
            STYLE_NORMAL,
        );
        classic::line(
            frame,
            area,
            5,
            1,
            "2=Create  3=Copy  4=Disable  5=Display  7=Rename",
            STYLE_NORMAL,
        );
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let message = self.detail.clone().unwrap_or_else(|| self.status.clone());
        let cpf = if message.to_ascii_lowercase().contains("error") {
            CpfMessage::error("CPF9898", message)
        } else {
            CpfMessage::info("CPF0000", message)
        };
        cpf.render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let actions = if self.confirmation.is_some() || self.edit_mode.is_some() {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("Enter", "Confirm"),
                HelpAction::new("F12", "Cancel batch"),
            ]
        } else if self.detail.is_some() {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F12", "Continue"),
            ]
        } else {
            vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("2/3/4/5/7", "Options"),
                HelpAction::new("F12", "Cancel"),
            ]
        };
        HelpBar::new()
            .command("WRKUSRPRF")
            .actions(actions)
            .render(frame, area);
    }
}

impl Default for WrkUsrPrf {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_disable_profile_from_tui() {
        let root = tempfile::tempdir().expect("tempdir");
        l400::bootstrap_l400_root(root.path()).expect("bootstrap");

        let mut screen = WrkUsrPrf::with_root(root.path().to_path_buf());
        screen.begin_edit(EditMode::Create, "TSTUSR");
        screen.finish_edit();
        assert!(screen.qsys_path().join("TSTUSR").exists());

        screen.refresh();
        let idx = screen
            .profiles
            .iter()
            .position(|profile| profile.name == "TSTUSR")
            .expect("profile");
        screen.table.set_rows(
            screen
                .profiles
                .iter()
                .map(|profile| vec![" ".to_string(), profile.name.clone()])
                .collect(),
        );
        for _ in 0..idx {
            screen.table.select_next();
        }
        screen.disable_selected();
        assert!(
            l400::read_string_attr(&screen.qsys_path().join("TSTUSR"), "user.l400.disabled")
                .expect("xattr")
                .is_some()
        );
    }
    fn fixture() -> (tempfile::TempDir, WrkUsrPrf) {
        let root = tempfile::tempdir().unwrap();
        l400::bootstrap_l400_root(root.path()).unwrap();
        for name in ["AA", "BB"] {
            create_object_with_metadata(&root.path().join("QSYS"), name, "*USRPRF", None, None)
                .unwrap();
        }
        let screen = WrkUsrPrf::with_root(root.path().into());
        (root, screen)
    }

    fn option(screen: &mut WrkUsrPrf, name: &str, option: char) {
        let index = screen
            .profiles
            .iter()
            .position(|row| row.name == name)
            .unwrap();
        screen.table.select(index);
        screen.handle_key(KeyEvent::from(KeyCode::Char(option)));
    }

    #[test]
    fn multiple_disables_require_individual_confirmations() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '4');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.confirmation.is_some());
        assert!(screen.contextual_help()[0].contains("disables"));
        assert!(
            read_string_attr(&screen.qsys_path().join("AA"), "user.l400.disabled")
                .unwrap()
                .is_none()
        );
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(
            read_string_attr(&screen.qsys_path().join("AA"), "user.l400.disabled")
                .unwrap()
                .is_some()
        );
        assert!(screen.confirmation.is_some());
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(
            read_string_attr(&screen.qsys_path().join("BB"), "user.l400.disabled")
                .unwrap()
                .is_some()
        );
        assert!(screen.queued.is_empty());
    }

    #[test]
    fn detail_returns_to_next_option_and_cancel_stops_batch() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '5');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.detail.as_deref().unwrap().contains("AA"));
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let text: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(text.contains("Profile: AA"));
            assert!(text.contains("Continue"));
        }
        screen.handle_key(KeyEvent::from(KeyCode::F(12)));
        assert!(screen.confirmation.is_some());
        screen.handle_key(KeyEvent::from(KeyCode::Esc));
        assert!(screen.queued.is_empty());
        assert!(
            read_string_attr(&screen.qsys_path().join("BB"), "user.l400.disabled")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn replacement_during_confirmation_cancels_remaining_profiles() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '4');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        l400::delete_object(&screen.qsys_path().join("AA")).unwrap();
        create_object_with_metadata(&screen.qsys_path(), "AA", "*USRPRF", None, None).unwrap();
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.status.contains("changed or disappeared"));
        assert!(screen.confirmation.is_none());
        for name in ["AA", "BB"] {
            assert!(
                read_string_attr(&screen.qsys_path().join(name), "user.l400.disabled")
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn copy_error_stops_batch_and_rename_rejects_existing_or_invalid_destination() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "AA", '3');
        option(&mut screen, "BB", '4');
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        screen.edit_buffer = "BB".into();
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(screen.status.starts_with("Error"));
        assert!(screen.queued.is_empty());
        assert!(screen.confirmation.is_none());
        for value in ["BB", "../OUTSIDE"] {
            option(&mut screen, "AA", '7');
            screen.handle_key(KeyEvent::from(KeyCode::Enter));
            screen.edit_buffer = value.into();
            screen.handle_key(KeyEvent::from(KeyCode::Enter));
            assert!(screen.status.starts_with("Error"));
            assert!(screen.qsys_path().join("AA").exists());
        }
    }

    #[test]
    fn refresh_preserves_profile_after_sorted_insertion() {
        let (_root, mut screen) = fixture();
        option(&mut screen, "BB", '5');
        screen.table.take_options();
        create_object_with_metadata(&screen.qsys_path(), "AB", "*USRPRF", None, None).unwrap();
        screen.handle_key(KeyEvent::from(KeyCode::F(5)));
        assert_eq!(screen.selected_profile().unwrap().name, "BB");
    }
}
