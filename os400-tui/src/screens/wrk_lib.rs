use crate::screens::classic;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{create_library, delete_object, resolve_l400_root};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};
use std::collections::{BTreeMap, VecDeque};

use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::confirm_dialog::ConfirmDialog;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

enum EditMode {
    Filter,
    Create,
    Rename,
}

#[derive(Clone)]
struct LibrarySelection {
    name: String,
    id: Option<String>,
}

pub struct WrkLib {
    libraries: Vec<String>,
    identities: BTreeMap<String, String>,
    filtered_indices: Vec<usize>,
    table: SubfileTable,
    selector: String,
    filter: String,
    edit_mode: Option<EditMode>,
    edit_buffer: String,
    queued_options: VecDeque<(Option<LibrarySelection>, String)>,
    active_target: Option<LibrarySelection>,
    session: SessionContext,
    status_message: Option<String>,
    pending_delete: Option<ConfirmDialog>,
    pending_rename: Option<(String, String, ConfirmDialog)>,
}

impl WrkLib {
    pub fn new(session: SessionContext) -> Self {
        let mut screen = Self::with_selection(session, None);
        screen.refresh();
        screen
    }

    // App calls activate on entry and on each return from a child display.
    pub(crate) fn with_selection(session: SessionContext, selector: Option<String>) -> Self {
        Self {
            libraries: Vec::new(),
            identities: BTreeMap::new(),
            filtered_indices: Vec::new(),
            table: SubfileTable::new(vec!["Opt", "Library"], vec![4, 16]).with_title("Libraries"),
            selector: selector.unwrap_or_else(|| "*ALL".into()),
            filter: String::new(),
            edit_mode: None,
            edit_buffer: String::new(),
            queued_options: VecDeque::new(),
            active_target: None,
            session,
            status_message: None,
            pending_delete: None,
            pending_rename: None,
        }
    }

    fn refresh(&mut self) {
        let selected = self
            .selected_library()
            .map(|name| self.library_selection(name));
        if self.session.uses_runtime() {
            self.identities.clear();
            let args = [l400::cl::encode_field("LIB", &self.selector)];
            match self.session.catalog_objects("WRKLIB", &args) {
                Ok(rows) => {
                    self.libraries.clear();
                    for mut row in rows {
                        let name = row.remove("NAME").unwrap_or_default();
                        let id = row.remove("ID").unwrap_or_default();
                        if row.get("TYPE").map(String::as_str) != Some("*LIB")
                            || l400::object::validate_object_name(&name).is_err()
                            || id.is_empty()
                            || id.len() > 128
                            || !id
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
                            || self.identities.insert(name.clone(), id).is_some()
                        {
                            self.queued_options.clear();
                            self.libraries.clear();
                            self.identities.clear();
                            self.status_message = Some("CPF9898 Invalid library inventory.".into());
                            self.apply_filter();
                            return;
                        }
                        self.libraries.push(name);
                    }
                    self.status_message = None;
                }
                Err(error) => {
                    self.queued_options.clear();
                    self.libraries.clear();
                    self.status_message = Some(error);
                }
            }
            self.apply_filter();
            if let Some(target) = selected.as_ref()
                && let Some(index) = self.target_index(target)
            {
                self.table.select(index);
            }
            return;
        }
        let root = resolve_l400_root();
        let names = match self.selector.as_str() {
            "*CURLIB" => Ok(vec![self.session.snapshot().current_library]),
            "*LIBL" => Ok(self.session.snapshot().library_list),
            "*ALL" | "*ALLUSR" => l400::object::resolve_library_names(&root, &self.selector),
            pattern => l400::list_libraries(&root).map(|names| {
                names
                    .into_iter()
                    .filter(|name| l400::cl::selection_matches(pattern, name))
                    .collect()
            }),
        };
        match names {
            Ok(libraries) => {
                self.libraries = libraries;
                self.status_message = None;
            }
            Err(error) => {
                self.queued_options.clear();
                self.libraries.clear();
                self.status_message = Some(format!("Error listing libraries: {error}"));
            }
        }
        self.apply_filter();
        if let Some(target) = selected.as_ref()
            && let Some(index) = self.target_index(target)
        {
            self.table.select(index);
        }
    }

    fn apply_filter(&mut self) {
        let filter = self.filter.trim().to_uppercase();
        self.filtered_indices = self
            .libraries
            .iter()
            .enumerate()
            .filter(|(_, library)| filter.is_empty() || library.contains(&filter))
            .map(|(index, _)| index)
            .collect();
        let rows = self
            .filtered_indices
            .iter()
            .filter_map(|index| self.libraries.get(*index))
            .map(|library| vec![" ".to_string(), library.clone()])
            .collect::<Vec<_>>();
        self.table.set_rows(rows);
    }

    fn selected_library(&self) -> Option<&str> {
        let filtered_index = self.table.selected()?;
        let library_index = *self.filtered_indices.get(filtered_index)?;
        self.libraries.get(library_index).map(String::as_str)
    }

    fn begin_edit(&mut self, mode: EditMode, initial: impl Into<String>) {
        self.edit_mode = Some(mode);
        self.edit_buffer = initial.into();
    }

    fn finish_edit(&mut self) -> ScreenResult {
        let Some(mode) = self.edit_mode.take() else {
            return ScreenResult::none();
        };
        let value = self.edit_buffer.trim().to_uppercase();
        self.edit_buffer.clear();

        match mode {
            EditMode::Filter => {
                self.filter = value;
                self.apply_filter();
                self.status_message =
                    Some(format!("Library filter: {}", display_filter(&self.filter)));
            }
            EditMode::Create => {
                if self.session.uses_runtime() {
                    match self.session.execute_runtime(
                        "CRTLIB",
                        &[
                            format!("LIB({})", l400::cl::quote_value(&value)),
                            "TEXT('Created from library work screen')".into(),
                        ],
                    ) {
                        Ok(_) => self.refresh(),
                        Err(error) => {
                            self.queued_options.clear();
                            self.status_message = Some(error);
                        }
                    }
                    return ScreenResult::none();
                }
                if value.is_empty() {
                    self.queued_options.clear();
                    self.status_message = Some("Library name is required.".to_string());
                } else {
                    match create_library(&resolve_l400_root(), &value) {
                        Ok(_) => {
                            self.status_message = Some(format!("Library {value} created."));
                            self.refresh();
                        }
                        Err(error) => {
                            self.queued_options.clear();
                            self.status_message = Some(format!("Error creating {value}: {error}"));
                        }
                    }
                }
            }
            EditMode::Rename => {
                let Some(current) = self.selected_library().map(str::to_string) else {
                    self.queued_options.clear();
                    self.status_message = Some("No library selected.".to_string());
                    return ScreenResult::none();
                };
                if value.is_empty() {
                    self.queued_options.clear();
                    self.status_message = Some("New library name is required.".to_string());
                } else {
                    self.pending_rename = Some((
                        current.clone(),
                        value.clone(),
                        ConfirmDialog::new("RNMLIB", format!("Rename {current} to {value}?")),
                    ));
                }
            }
        }
        ScreenResult::none()
    }

    fn request_delete_selected(&mut self) {
        let Some(library) = self.selected_library().map(str::to_string) else {
            self.queued_options.clear();
            self.status_message = Some("No library selected.".to_string());
            return;
        };
        self.pending_delete = Some(if self.session.uses_runtime() {
            ConfirmDialog::new("DLTLIB", format!("Delete empty library {library}?")).require_f10()
        } else {
            ConfirmDialog::new("DLTLIB", format!("Delete {library}?"))
        });
        self.status_message = Some(format!("DLTLIB {library} pending."));
    }

    fn confirm_delete(&mut self) {
        if !self.validate_active_target() {
            return;
        }
        if self.session.uses_runtime() {
            let Some(target) = &self.active_target else {
                self.queued_options.clear();
                self.status_message = Some("CPF9801 Refresh and select the library again.".into());
                return;
            };
            let Some(id) = &target.id else {
                self.queued_options.clear();
                self.status_message = Some("CPF9801 Missing library identity.".into());
                return;
            };
            let args = [
                format!("LIB({})", l400::cl::quote_value(&target.name)),
                format!("OBJID({})", l400::cl::quote_value(id)),
                "CONFIRM(*YES)".to_string(),
            ];
            match self.session.execute_runtime("DLTLIB", &args) {
                Ok(_) => self.refresh(),
                Err(error) => {
                    self.queued_options.clear();
                    self.status_message = Some(error);
                }
            }
            return;
        }
        let Some(library) = self.selected_library().map(str::to_string) else {
            self.queued_options.clear();
            self.status_message = Some("No library selected.".to_string());
            return;
        };
        match delete_object(&resolve_l400_root().join(&library)) {
            Ok(_) => {
                self.status_message = Some(format!("Library {library} deleted."));
                self.refresh();
            }
            Err(error) => {
                self.queued_options.clear();
                self.status_message = Some(format!("Error deleting {library}: {error}"));
            }
        }
    }

    fn confirm_rename(&mut self, current: String, new_name: String) {
        if !self.validate_active_target() {
            return;
        }
        if self.session.uses_runtime() {
            self.queued_options.clear();
            self.status_message = Some("Library rename is unavailable through the service.".into());
            return;
        }
        let root = resolve_l400_root();
        match std::fs::rename(root.join(&current), root.join(&new_name)) {
            Ok(_) => {
                self.status_message = Some(format!("Library {current} renamed to {new_name}."));
                self.refresh();
            }
            Err(error) => {
                self.queued_options.clear();
                self.status_message = Some(format!("Error renaming {current}: {error}"));
            }
        }
    }
}

impl WrkLib {
    fn submit_options(&mut self) -> ScreenResult {
        let options = self.table.take_options();
        if let Some((index, option)) = options.iter().find(|(_, option)| {
            !matches!(option.as_str(), "2" | "3" | "4" | "5" | "7" | "12")
                || (self.session.uses_runtime() && option == "7")
        }) {
            self.table.select(*index);
            self.queued_options.clear();
            self.status_message = Some(format!("Error: option {option} is not supported."));
            return ScreenResult::none();
        }
        for (index, option) in options {
            let target = (|| {
                self.libraries
                    .get(*self.filtered_indices.get(index)?)
                    .map(|name| self.library_selection(name))
            })();
            if target.is_none() && option != "12" {
                self.queued_options.clear();
                self.status_message = Some("Error: selection is no longer available.".into());
                return ScreenResult::none();
            }
            self.queued_options.push_back((target, option));
        }
        self.process_options()
    }

    fn library_selection(&self, name: &str) -> LibrarySelection {
        LibrarySelection {
            name: name.into(),
            id: if self.session.uses_runtime() {
                self.identities.get(name).cloned()
            } else {
                l400::read_string_attr(&resolve_l400_root().join(name), l400::object::L400_ID_ATTR)
                    .ok()
                    .flatten()
            },
        }
    }

    fn target_index(&self, target: &LibrarySelection) -> Option<usize> {
        self.filtered_indices.iter().position(|index| {
            let current = self.library_selection(&self.libraries[*index]);
            current.name == target.name && current.id == target.id
        })
    }

    fn process_options(&mut self) -> ScreenResult {
        while let Some((target, option)) = self.queued_options.pop_front() {
            self.active_target = target.clone();
            if option == "12" {
                self.begin_edit(EditMode::Create, "");
                return ScreenResult::none();
            }
            let Some(target) = target else { continue };
            let Some(index) = self.target_index(&target) else {
                self.queued_options.clear();
                self.status_message = Some(format!(
                    "Error: {} is no longer available; remaining options cancelled.",
                    target.name
                ));
                return ScreenResult::none();
            };
            self.table.select(index);
            let result = self.run_option(&option);
            if result.next.is_some()
                || self.edit_mode.is_some()
                || self.pending_delete.is_some()
                || self.pending_rename.is_some()
            {
                return result;
            }
        }
        self.active_target = None;
        ScreenResult::none()
    }

    fn validate_active_target(&mut self) -> bool {
        let Some(target) = self.active_target.clone() else {
            return true;
        };
        self.refresh();
        if let Some(index) = self.target_index(&target) {
            self.table.select(index);
            true
        } else {
            self.queued_options.clear();
            self.status_message = Some(format!(
                "Error: {} changed or disappeared; remaining options cancelled.",
                target.name
            ));
            false
        }
    }

    fn run_option(&mut self, option: &str) -> ScreenResult {
        match option {
            "3" => self
                .selected_library()
                .map(|library| ScreenResult::with_data(ScreenId::ObjectBrowser, library))
                .unwrap_or_else(ScreenResult::none),
            "4" => {
                self.request_delete_selected();
                ScreenResult::none()
            }
            "5" => self
                .selected_library()
                .map(|library| {
                    ScreenResult::with_data(
                        ScreenId::ObjectDetail,
                        if let Some(id) = self.identities.get(library) {
                            format!("DSPOBJD OBJ(QSYS/{library}) OBJTYPE(*LIB) OBJID({id})")
                        } else {
                            format!("DSPOBJD OBJ({library})")
                        },
                    )
                })
                .unwrap_or_else(ScreenResult::none),
            "7" => {
                let initial = self.selected_library().unwrap_or_default().to_string();
                self.begin_edit(EditMode::Rename, initial);
                ScreenResult::none()
            }
            "2" => {
                if let Some(library) = self.selected_library() {
                    self.status_message =
                        Some(match self.session.change_current_library(library) {
                            Ok(()) => format!("Current library changed to {library}."),
                            Err(error) => {
                                self.queued_options.clear();
                                error
                            }
                        });
                }
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl Screen for WrkLib {
    #[cfg(feature = "terminal-5250")]
    fn device_table(&mut self) -> Option<&mut crate::widgets::SubfileTable> {
        (self.edit_mode.is_none() && self.pending_delete.is_none() && self.pending_rename.is_none())
            .then_some(&mut self.table)
    }

    fn displayed_status(&self) -> Option<&str> {
        self.status_message.as_deref()
    }

    fn contextual_help(&self) -> Vec<String> {
        if self.pending_delete.is_some() {
            return vec![
                format!(
                    "Confirm library deletion: {}",
                    self.selected_library().unwrap_or_default()
                ),
                if self.session.uses_runtime() {
                    "F10 deletes only the reviewed empty library. Enter has no effect.".into()
                } else {
                    "Enter removes this target before continuing the remaining rows.".into()
                },
                "F12 or Esc keeps this target and cancels all remaining submitted options.".into(),
            ];
        }
        if let Some((current, new_name, _)) = &self.pending_rename {
            return vec![
                format!("Confirm library rename: {current} to {new_name}"),
                "Enter confirms the rename before continuing the remaining rows.".into(),
                "F12 or Esc keeps the original name and cancels all remaining submitted options."
                    .into(),
            ];
        }
        if let Some(mode) = &self.edit_mode {
            let instruction = match mode {
                EditMode::Filter => {
                    "Filter the selected libraries by name. Blank clears this filter."
                }
                EditMode::Create => "Enter the name of the new library.",
                EditMode::Rename => "Enter the new name, then confirm the rename.",
            };
            return vec![
                "WRKLIB entry".into(),
                instruction.into(),
                "Enter accepts the entry. F12 or Esc cancels remaining submitted options.".into(),
            ];
        }
        [
            "WRKLIB - Work with libraries",
            "Enter options in Opt fields, then press Enter to submit all rows.",
            if self.session.uses_runtime() {
                "2=Change current  3=Contents  4=Delete empty  5=Display"
            } else {
                "2=Change current  3=Contents  4=Delete  5=Display  7=Rename"
            },
            "Options run in row order and resume when a child display returns.",
            "Each deletion/rename requires confirmation; cancellation stops the batch.",
            "Missing or replaced targets stop remaining options; they are never retargeted.",
            "F5 refreshes the list and preserves the selected target when still available.",
            "F6 creates a library. F17 filters only the libraries selected by LIB.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn activate(&mut self) -> ScreenResult {
        self.refresh();
        self.process_options()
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

        if let Some(dialog) = &self.pending_delete {
            dialog.render(frame, crate::screens::screen_area(frame));
        }
        if let Some((_, _, dialog)) = &self.pending_rename {
            dialog.render(frame, crate::screens::screen_area(frame));
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        if let Some(mut dialog) = self.pending_delete.take() {
            dialog.handle_key(key);
            match dialog.result() {
                Some(true) => self.confirm_delete(),
                Some(false) => {
                    self.queued_options.clear();
                    self.status_message =
                        Some("DLTLIB cancelled; remaining options cancelled.".into());
                }
                None => self.pending_delete = Some(dialog),
            }
            return if self.pending_delete.is_none() {
                self.process_options()
            } else {
                ScreenResult::none()
            };
        }

        if let Some((current, new_name, mut dialog)) = self.pending_rename.take() {
            dialog.handle_key(key);
            match dialog.result() {
                Some(true) => self.confirm_rename(current, new_name),
                Some(false) => {
                    self.queued_options.clear();
                    self.status_message =
                        Some("RNMLIB cancelled; remaining options cancelled.".into());
                }
                None => self.pending_rename = Some((current, new_name, dialog)),
            }
            return if self.pending_rename.is_none() {
                self.process_options()
            } else {
                ScreenResult::none()
            };
        }

        if self.edit_mode.is_some() {
            return match key.code {
                KeyCode::Enter => {
                    let result = self.finish_edit();
                    if self.edit_mode.is_none() && self.pending_rename.is_none() {
                        self.process_options()
                    } else {
                        result
                    }
                }
                KeyCode::F(12) | KeyCode::Esc => {
                    self.queued_options.clear();
                    self.active_target = None;
                    self.edit_mode = None;
                    self.edit_buffer.clear();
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
        match key.code {
            KeyCode::Enter => self.submit_options(),
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => {
                self.queued_options.clear();
                ScreenResult::back()
            }
            KeyCode::F(4) => ScreenResult::goto(ScreenId::CommandLine),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(6) => {
                self.begin_edit(EditMode::Create, "");
                ScreenResult::none()
            }
            KeyCode::F(17) => {
                self.begin_edit(EditMode::Filter, self.filter.clone());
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

impl WrkLib {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        classic::title(frame, area, "", "Work with Libraries");
        let text = match self.edit_mode {
            Some(EditMode::Filter) => format!(
                "Filter within {} . . . : {}",
                self.selector, self.edit_buffer
            ),
            Some(EditMode::Create) => format!("New library . . . . . : {}", self.edit_buffer),
            Some(EditMode::Rename) => format!("New name  . . . . . . : {}", self.edit_buffer),
            None => format!(
                "Library . . . . . . . : {}    Filter . . . : {}",
                self.selector,
                display_filter(&self.filter)
            ),
        };
        classic::line(frame, area, 2, 1, text, STYLE_NORMAL);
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
            if self.session.uses_runtime() {
                "2=Change current  3=Contents  4=Delete empty  5=Display"
            } else {
                "2=Change current  3=Contents  4=Delete  5=Display  7=Rename"
            },
            STYLE_NORMAL,
        );
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let message = self.status_message.clone().unwrap_or_default();
        CpfMessage::from_status(message).render(frame, area);
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        if self.edit_mode.is_some()
            || self.pending_delete.is_some()
            || self.pending_rename.is_some()
        {
            HelpBar::new()
                .actions(vec![
                    HelpAction::new("F1", "Help"),
                    HelpAction::new("Enter", "Confirm"),
                    HelpAction::new("F12", "Cancel batch"),
                    HelpAction::new("Esc", "Cancel"),
                ])
                .render(frame, area);
            return;
        }
        HelpBar::new()
            .command("WRKLIB")
            .actions(vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F4", "Prompt"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F6", "Create"),
                HelpAction::new("F17", "Filter"),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(frame, area);
    }
}

fn display_filter(value: &str) -> &str {
    if value.trim().is_empty() {
        "*ALL"
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_limits_visible_libraries() {
        let mut screen = WrkLib::new(SessionContext::new(940));
        screen.libraries = vec![
            "QGPL".to_string(),
            "QUSRSYS".to_string(),
            "TESTLIB".to_string(),
        ];
        screen.filter = "TEST".to_string();
        screen.apply_filter();

        assert_eq!(screen.filtered_indices, vec![2]);
    }

    #[test]
    fn option_twelve_starts_create_prompt() {
        let mut screen = WrkLib::new(SessionContext::new(941));
        screen
            .table
            .set_rows(vec![vec![String::new(), "QGPL".into()]]);
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::Char('1'))).next,
            None
        );
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::Char('2'))).next,
            None
        );
        assert!(screen.edit_mode.is_none());
        screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(matches!(screen.edit_mode, Some(EditMode::Create)));
    }
}
