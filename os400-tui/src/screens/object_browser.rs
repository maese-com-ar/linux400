use crate::screens::classic;
use crossterm::event::{KeyCode, KeyEvent};
use l400::{create_object_with_metadata, delete_object, list_objects, resolve_l400_root};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
};
use std::collections::VecDeque;

use crate::screens::{Screen, ScreenId, ScreenResult};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::confirm_dialog::ConfirmDialog;
use crate::widgets::help_bar::{CpfMessage, HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

#[derive(Clone, Debug)]
pub struct ObjectInfo {
    pub id: Option<String>,
    pub library: String,
    pub name: String,
    pub type_: String,
    pub attribute: String,
    pub text: String,
    pub owner: String,
    pub public_auth: String,
    pub size: String,
    pub changed: String,
}

enum EditMode {
    NameFilter,
    TypeFilter,
    Library,
    Rename,
    Copy,
    CreateName,
    CreateType { name: String },
}

pub struct ObjectBrowser {
    current_library: String,
    objects: Vec<ObjectInfo>,
    filtered_indices: Vec<usize>,
    table: SubfileTable,
    name_filter: String,
    type_filter: String,
    edit_mode: Option<EditMode>,
    edit_buffer: String,
    queued_options: VecDeque<(Option<ObjectInfo>, String)>,
    active_target: Option<ObjectInfo>,
    using_runtime_data: bool,
    session: SessionContext,
    status_message: Option<String>,
    pending_delete: Option<ConfirmDialog>,
    pending_rename: Option<(String, String, ConfirmDialog)>,
}

impl ObjectBrowser {
    pub fn new() -> Self {
        Self::with_session(SessionContext::new(std::process::id() as u64))
    }

    pub fn with_session(session: SessionContext) -> Self {
        let current_library = session.snapshot().current_library;
        Self::for_library(current_library, session)
    }

    pub fn for_library(current_library: String, session: SessionContext) -> Self {
        Self::with_filter(
            l400::object::ObjectFilter {
                library: current_library,
                name: String::new(),
                kind: String::new(),
            },
            session,
        )
    }

    pub(crate) fn query(command: &str) -> Option<l400::object::ObjectFilter> {
        let tokens = crate::cl_parser::checked_command(command).ok()?;
        if !tokens.first()?.eq_ignore_ascii_case("WRKOBJ") {
            return None;
        }
        let mut fields = std::collections::BTreeMap::new();
        for (index, token) in tokens[1..].iter().enumerate() {
            let (key, value) = match l400::cl::named_argument(token).ok()? {
                Some(pair) => pair,
                None if index == 0 => ("OBJ".into(), token.clone()),
                _ => return None,
            };
            if fields.insert(key, l400::cl::decode_value(&value)).is_some() {
                return None;
            }
        }
        l400::object::ObjectFilter::parse(&fields).ok()
    }

    pub(crate) fn with_filter(filter: l400::object::ObjectFilter, session: SessionContext) -> Self {
        let mut screen = Self {
            current_library: filter.library,
            objects: Vec::new(),
            filtered_indices: Vec::new(),
            table: SubfileTable::new(
                vec![
                    "Opt", "Object", "Type", "Attr", "Owner", "*PUBLIC", "Size", "Changed", "Text",
                ],
                vec![4, 12, 10, 8, 10, 9, 8, 12, 24],
            )
            .with_title("Objects"),
            name_filter: filter.name,
            type_filter: filter.kind,
            edit_mode: None,
            edit_buffer: String::new(),
            queued_options: VecDeque::new(),
            active_target: None,
            using_runtime_data: false,
            session,
            status_message: None,
            pending_delete: None,
            pending_rename: None,
        };
        screen.refresh();
        screen
    }

    fn load_objects(library: &str) -> (Vec<ObjectInfo>, bool) {
        let library_path = resolve_l400_root().join(library);
        if let Ok(objects) = list_objects(&library_path) {
            let mapped = objects
                .into_iter()
                .map(|object| {
                    let metadata = std::fs::metadata(&object.path).ok();
                    ObjectInfo {
                        id: l400::read_string_attr(&object.path, l400::object::L400_ID_ATTR)
                            .ok()
                            .flatten(),
                        library: object.library.unwrap_or_else(|| library.to_string()),
                        name: object.name,
                        type_: object.objtype,
                        attribute: object.attribute.unwrap_or_else(|| "-".to_string()),
                        text: object.text.unwrap_or_default(),
                        owner: object.owner.unwrap_or_else(|| "UNKNOWN".to_string()),
                        public_auth: object.public_auth.unwrap_or_else(|| "*NONE".to_string()),
                        size: metadata
                            .as_ref()
                            .map(|metadata| metadata.len().to_string())
                            .unwrap_or_else(|| "-".to_string()),
                        changed: metadata
                            .and_then(|metadata| metadata.modified().ok())
                            .map(format_system_time)
                            .unwrap_or_else(|| "-".to_string()),
                    }
                })
                .collect::<Vec<_>>();
            return (mapped, true);
        }

        (Vec::new(), false)
    }

    fn refresh(&mut self) {
        let selected = self.selected_object().cloned();
        if self.session.uses_runtime() {
            match self.session.catalog_objects(
                "WRKOBJ",
                &[
                    format!(
                        "OBJ({})",
                        l400::cl::quote_value(display_filter(&self.name_filter))
                    ),
                    format!("LIB({})", l400::cl::quote_value(&self.current_library)),
                    format!(
                        "OBJTYPE({})",
                        l400::cl::quote_value(display_filter(&self.type_filter))
                    ),
                ],
            ) {
                Ok(rows) => {
                    self.objects = rows
                        .into_iter()
                        .map(|row| {
                            let value = |key: &str| row.get(key).cloned().unwrap_or_default();
                            ObjectInfo {
                                id: row.get("ID").filter(|id| !id.is_empty()).cloned(),
                                library: value("LIBRARY"),
                                name: value("NAME"),
                                type_: value("TYPE"),
                                attribute: value("ATTRIBUTE"),
                                text: value("TEXT"),
                                owner: value("OWNER"),
                                public_auth: value("PUBLIC"),
                                size: value("SIZE"),
                                changed: value("CHANGED"),
                            }
                        })
                        .collect();
                    self.using_runtime_data = true;
                    self.status_message = if self.objects.is_empty() {
                        Some("No objects found.".into())
                    } else {
                        None
                    };
                }
                Err(error) => {
                    self.queued_options.clear();
                    self.objects.clear();
                    self.using_runtime_data = false;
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
        let (objects, using_runtime_data) = Self::load_objects(&self.current_library);
        self.objects = objects;
        self.using_runtime_data = using_runtime_data;
        self.apply_filter();
        if let Some(target) = selected.as_ref()
            && let Some(index) = self.target_index(target)
        {
            self.table.select(index);
        }
        if self.objects.is_empty() {
            self.status_message =
                Some("Runtime catalog not available for this library.".to_string());
        } else {
            self.status_message = None;
        }
    }

    fn apply_filter(&mut self) {
        let name_filter = self.name_filter.trim().to_uppercase();
        let type_filter = self.type_filter.trim().to_uppercase();
        self.filtered_indices = self
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| {
                self.session.uses_runtime()
                    || (name_filter.is_empty() || object.name.contains(&name_filter))
                        && (type_filter.is_empty() || object.type_.contains(&type_filter))
            })
            .map(|(index, _)| index)
            .collect();

        let rows = self
            .filtered_indices
            .iter()
            .filter_map(|index| self.objects.get(*index))
            .map(|obj| {
                vec![
                    " ".to_string(),
                    obj.name.clone(),
                    obj.type_.clone(),
                    obj.attribute.clone(),
                    obj.owner.clone(),
                    obj.public_auth.clone(),
                    obj.size.clone(),
                    obj.changed.clone(),
                    obj.text.clone(),
                ]
            })
            .collect::<Vec<_>>();
        self.table.set_rows(rows);
    }

    fn selected_object(&self) -> Option<&ObjectInfo> {
        let filtered_index = self.table.selected()?;
        let object_index = *self.filtered_indices.get(filtered_index)?;
        self.objects.get(object_index)
    }

    fn selected_object_spec(&self) -> Option<String> {
        self.selected_object()
            .map(|object| format!("{}/{}", object.library, object.name))
    }

    fn runtime_object_arguments(&self, spec: &str) -> Vec<String> {
        let selected = self.selected_object();
        super::object_selector::Selection {
            spec: spec.to_string(),
            kind: selected.map(|object| object.type_.clone()),
            identity: selected.and_then(|object| object.id.clone()),
        }
        .arguments(true)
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
            EditMode::NameFilter | EditMode::TypeFilter => {
                if matches!(mode, EditMode::NameFilter) {
                    self.name_filter = value;
                } else {
                    self.type_filter = value;
                }
                if self.session.uses_runtime() {
                    self.refresh();
                } else {
                    self.apply_filter();
                }
            }
            EditMode::Library => {
                if value.is_empty() {
                    self.queued_options.clear();
                    self.status_message = Some("Library is required.".to_string());
                } else {
                    self.current_library = value;
                    if !self.current_library.starts_with('*') {
                        self.session.set_current_library(&self.current_library);
                    }
                    self.refresh();
                }
            }
            EditMode::Copy => {
                if !self.validate_active_target() {
                    return ScreenResult::none();
                }
                let Some(spec) = self.selected_object_spec() else {
                    self.queued_options.clear();
                    self.status_message = Some("No object selected.".into());
                    return ScreenResult::none();
                };
                let mut arguments = self.runtime_object_arguments(&spec);
                arguments.push(format!("TOOBJ({})", l400::cl::quote_value(&value)));
                match self.session.execute_runtime("CPYOBJ", &arguments) {
                    Ok(_) => self.refresh(),
                    Err(error) => {
                        self.queued_options.clear();
                        self.status_message = Some(error);
                    }
                }
            }
            EditMode::Rename => {
                let Some(spec) = self.selected_object_spec() else {
                    self.queued_options.clear();
                    self.status_message = Some("No object selected.".to_string());
                    return ScreenResult::none();
                };
                if value.is_empty() {
                    self.queued_options.clear();
                    self.status_message = Some("New object name is required.".to_string());
                } else {
                    self.pending_rename = Some((
                        spec.clone(),
                        value.clone(),
                        ConfirmDialog::new(
                            "RNMOBJ",
                            format!(
                                "Rename {spec} {} to {value}?",
                                self.selected_object().map_or("", |row| row.type_.as_str())
                            ),
                        ),
                    ));
                }
            }
            EditMode::CreateName => {
                if value.is_empty() {
                    self.queued_options.clear();
                    self.status_message = Some("Object name is required.".to_string());
                } else {
                    self.begin_edit(EditMode::CreateType { name: value }, "*FILE");
                }
            }
            EditMode::CreateType { name } => {
                let objtype = if value.is_empty() {
                    "*FILE".to_string()
                } else {
                    value
                };
                if self.session.uses_runtime() {
                    let (command, keyword) = match objtype.as_str() {
                        "*FILE" => ("CRTPF", "FILE"),
                        "*DTAQ" => ("CRTDTAQ", "DTAQ"),
                        _ => {
                            self.queued_options.clear();
                            self.status_message =
                                Some("Use the object-specific creation command.".into());
                            return ScreenResult::none();
                        }
                    };
                    let result = self.session.execute_runtime(
                        command,
                        &[format!(
                            "{keyword}({})",
                            l400::cl::quote_value(&format!("{}/{name}", self.current_library))
                        )],
                    );
                    match result {
                        Ok(_) => self.refresh(),
                        Err(error) => {
                            self.queued_options.clear();
                            self.status_message = Some(error);
                        }
                    }
                    return ScreenResult::none();
                }
                let lib_path = resolve_l400_root().join(&self.current_library);
                let attr = match objtype.as_str() {
                    "*FILE" => Some("PF"),
                    "*DTAQ" => Some("DTAQ"),
                    "*PGM" => Some("ELF"),
                    _ => None,
                };
                match create_object_with_metadata(
                    &lib_path,
                    &name,
                    &objtype,
                    attr,
                    Some("Created from TUI"),
                ) {
                    Ok(_) => {
                        self.status_message =
                            Some(format!("{}/{} created.", self.current_library, name));
                        self.refresh();
                    }
                    Err(error) => {
                        self.queued_options.clear();
                        self.status_message = Some(format!("Error creating {name}: {error}"));
                    }
                }
            }
        }

        ScreenResult::none()
    }

    fn request_delete_selected(&mut self) {
        let Some(spec) = self.selected_object_spec() else {
            self.queued_options.clear();
            self.status_message = Some("No object selected.".to_string());
            return;
        };
        let kind = self.selected_object().map_or("", |row| row.type_.as_str());
        self.pending_delete = Some(ConfirmDialog::new(
            "DLTOBJ",
            format!("Delete {spec} {kind}?"),
        ));
        self.status_message = Some(format!("DLTOBJ {spec} pending."));
    }

    fn confirm_delete(&mut self) {
        if !self.validate_active_target() {
            return;
        }
        let Some(spec) = self.selected_object_spec() else {
            self.queued_options.clear();
            self.status_message = Some("No object selected.".to_string());
            return;
        };
        if self.session.uses_runtime() {
            let mut arguments = self.runtime_object_arguments(&spec);
            arguments.push("CONFIRM(*YES)".into());
            match self.session.execute_runtime("DLTOBJ", &arguments) {
                Ok(_) => self.refresh(),
                Err(error) => {
                    self.queued_options.clear();
                    self.status_message = Some(error);
                }
            }
            return;
        }
        let Some((library, object)) = spec.split_once('/') else {
            self.queued_options.clear();
            self.status_message = Some("DLTOBJ cancelled: invalid object spec.".to_string());
            return;
        };
        match delete_object(&resolve_l400_root().join(library).join(object)) {
            Ok(_) => {
                self.status_message = Some(format!("{spec} deleted."));
                self.refresh();
            }
            Err(error) => {
                self.queued_options.clear();
                self.status_message = Some(format!("Error deleting {spec}: {error}"));
            }
        }
    }

    fn confirm_rename(&mut self, spec: String, new_name: String) {
        if !self.validate_active_target() {
            return;
        }
        if self.session.uses_runtime() {
            let mut arguments = self.runtime_object_arguments(&spec);
            arguments.push(format!("NEWNAME({})", l400::cl::quote_value(&new_name)));
            match self.session.execute_runtime("RNMOBJ", &arguments) {
                Ok(_) => self.refresh(),
                Err(error) => {
                    self.queued_options.clear();
                    self.status_message = Some(error);
                }
            }
            return;
        }
        let Some((library, object)) = spec.split_once('/') else {
            self.queued_options.clear();
            self.status_message = Some("RNMOBJ cancelled: invalid object spec.".to_string());
            return;
        };
        let root = resolve_l400_root();
        match std::fs::rename(
            root.join(library).join(object),
            root.join(library).join(&new_name),
        ) {
            Ok(_) => {
                self.status_message = Some(format!("{spec} renamed to {new_name}."));
                self.refresh();
            }
            Err(error) => {
                self.queued_options.clear();
                self.status_message = Some(format!("Error renaming {spec}: {error}"));
            }
        }
    }
}

impl ObjectBrowser {
    fn submit_options(&mut self) -> ScreenResult {
        let options = self.table.take_options();
        if let Some((index, option)) = options.iter().find(|(_, option)| {
            !matches!(
                option.as_str(),
                "2" | "3" | "4" | "5" | "6" | "7" | "8" | "12"
            )
        }) {
            self.table.select(*index);
            self.queued_options.clear();
            self.status_message = Some(format!("Error: option {option} is not supported."));
            return ScreenResult::none();
        }
        for (index, option) in options {
            let target = (|| {
                self.objects
                    .get(*self.filtered_indices.get(index)?)
                    .cloned()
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

    fn target_index(&self, target: &ObjectInfo) -> Option<usize> {
        self.filtered_indices.iter().position(|index| {
            let current = &self.objects[*index];
            current.library == target.library
                && current.name == target.name
                && current.type_ == target.type_
                && current.id == target.id
        })
    }

    fn process_options(&mut self) -> ScreenResult {
        while let Some((target, option)) = self.queued_options.pop_front() {
            self.active_target = target.clone();
            if option == "12" {
                self.begin_edit(EditMode::CreateName, "");
                return ScreenResult::none();
            }
            let Some(target) = target else { continue };
            let Some(index) = self.target_index(&target) else {
                self.queued_options.clear();
                self.status_message = Some(format!(
                    "Error: {}/{} is no longer available; remaining options cancelled.",
                    target.library, target.name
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
                "Error: {}/{} changed or disappeared; remaining options cancelled.",
                target.library, target.name
            ));
            false
        }
    }

    fn run_option(&mut self, option: &str) -> ScreenResult {
        match option {
            "5" => self
                .selected_object_spec()
                .map(|spec| {
                    let query = if self.session.uses_runtime() {
                        self.runtime_object_arguments(&spec).join(" ")
                    } else {
                        format!("OBJ({spec})")
                    };
                    ScreenResult::with_data(ScreenId::ObjectDetail, format!("DSPOBJD {query}"))
                })
                .unwrap_or_else(ScreenResult::none),
            "3" => self
                .selected_object()
                .filter(|object| object.type_ == "*FILE" && object.attribute == "PF")
                .map(|object| {
                    ScreenResult::with_data(
                        ScreenId::DspPfm,
                        format!("DSPPFM FILE({}/{})", object.library, object.name),
                    )
                })
                .unwrap_or_else(|| {
                    self.queued_options.clear();
                    self.status_message = Some("Option 3 requires a *FILE PF.".to_string());
                    ScreenResult::none()
                }),
            "4" => {
                self.request_delete_selected();
                ScreenResult::none()
            }
            "2" => self
                .selected_object()
                .filter(|object| object.type_ == "*FILE" && object.attribute == "PF")
                .map(|object| {
                    ScreenResult::with_data(
                        ScreenId::WrkMbrPdm,
                        format!("{}/{}", object.library, object.name),
                    )
                })
                .unwrap_or_else(|| {
                    self.queued_options.clear();
                    self.status_message =
                        Some("Option 2 requires a *FILE PF/source file.".to_string());
                    ScreenResult::none()
                }),
            "6" => {
                if self.session.uses_runtime() {
                    if let Some(row) = self.selected_object() {
                        self.begin_edit(EditMode::Copy, format!("{}/", row.library));
                    }
                } else {
                    self.queued_options.clear();
                    self.status_message = Some("Copy requires the runtime service.".into());
                }
                ScreenResult::none()
            }
            "7" => {
                let initial = self
                    .selected_object()
                    .map(|object| object.name.clone())
                    .unwrap_or_default();
                self.begin_edit(EditMode::Rename, initial);
                ScreenResult::none()
            }
            "8" => self
                .selected_object()
                .filter(|object| object.type_ == "*DTAQ")
                .map(|object| {
                    ScreenResult::with_data(
                        ScreenId::DataQueueViewer,
                        format!("{}/{}", object.library, object.name),
                    )
                })
                .unwrap_or_else(|| {
                    self.queued_options.clear();
                    self.status_message = Some("Option 8 requires a *DTAQ.".to_string());
                    ScreenResult::none()
                }),
            _ => ScreenResult::none(),
        }
    }
}

impl Screen for ObjectBrowser {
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
                    "Confirm object deletion: {}",
                    self.selected_object_spec().unwrap_or_default()
                ),
                "Enter removes this target before continuing the remaining rows.".into(),
                "F12 or Esc keeps this target and cancels all remaining submitted options.".into(),
            ];
        }
        if let Some((current, new_name, _)) = &self.pending_rename {
            return vec![
                format!("Confirm object rename: {current} to {new_name}"),
                "Enter confirms the rename before continuing the remaining rows.".into(),
                "F12 or Esc keeps the original name and cancels all remaining submitted options."
                    .into(),
            ];
        }
        if let Some(mode) = &self.edit_mode {
            let instruction = match mode {
                EditMode::NameFilter => "Enter an object name filter; blank shows all objects.",
                EditMode::TypeFilter => "Enter an object type filter; blank shows all types.",
                EditMode::Library => "Enter the library whose objects should be listed.",
                EditMode::Rename => "Enter the new object name, then confirm the rename.",
                EditMode::Copy => {
                    "Enter LIB/OBJECT for the copy destination. The service preserves the source."
                }
                EditMode::CreateName => "Enter the new object name.",
                EditMode::CreateType { .. } => {
                    "Enter the object type; creation through the service supports *FILE and *DTAQ."
                }
            };
            return vec![
                "WRKOBJ entry".into(),
                instruction.into(),
                "Enter accepts the entry. F12 or Esc cancels remaining submitted options.".into(),
            ];
        }
        [
            "WRKOBJ - Work with objects",
            "Enter options in Opt fields, then press Enter to submit all rows.",
            "2=Members  3=Records  4=Delete  5=Display  6=Copy  7=Rename  8=DTAQ",
            "Options run in row order and resume when a child display returns.",
            "Each deletion/rename requires confirmation; cancellation stops the batch.",
            "Missing or replaced targets stop remaining options; they are never retargeted.",
            "F5 refreshes the list and preserves the selected target when still available.",
            "F4 opens prompting; F6 creates; F17/F18 filter name/type; Tab changes library.",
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
                        Some("DLTOBJ cancelled; remaining options cancelled.".into());
                }
                None => self.pending_delete = Some(dialog),
            }
            return if self.pending_delete.is_none() {
                self.process_options()
            } else {
                ScreenResult::none()
            };
        }

        if let Some((spec, new_name, mut dialog)) = self.pending_rename.take() {
            dialog.handle_key(key);
            match dialog.result() {
                Some(true) => self.confirm_rename(spec, new_name),
                Some(false) => {
                    self.queued_options.clear();
                    self.status_message =
                        Some("RNMOBJ cancelled; remaining options cancelled.".into());
                }
                None => self.pending_rename = Some((spec, new_name, dialog)),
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
            KeyCode::F(6) => {
                self.begin_edit(EditMode::CreateName, "");
                ScreenResult::none()
            }
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::F(17) => {
                self.begin_edit(EditMode::NameFilter, self.name_filter.clone());
                ScreenResult::none()
            }
            KeyCode::F(18) => {
                self.begin_edit(EditMode::TypeFilter, self.type_filter.clone());
                ScreenResult::none()
            }
            KeyCode::Tab => {
                self.begin_edit(EditMode::Library, self.current_library.clone());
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

impl ObjectBrowser {
    fn render_header(&self, frame: &mut Frame, area: Rect) {
        classic::title(frame, area, "", "Work with Objects");
        let text = match &self.edit_mode {
            Some(_) => format!("Entry . . . . . . . . : {}", self.edit_buffer),
            None => format!(
                "Library . . . . . . . : {}   Object: {}   Type: {}",
                self.current_library,
                display_filter(&self.name_filter),
                display_filter(&self.type_filter)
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
            "2=Members  3=Records  4=Delete  5=Display  6=Copy  7=Rename  8=DTAQ",
            STYLE_NORMAL,
        );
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
            .command("WRKOBJ")
            .actions(vec![
                HelpAction::new("F1", "Help"),
                HelpAction::new("F3", "Back"),
                HelpAction::new("F4", "Prompt"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F6", "Create"),
                HelpAction::new("F17", "Name"),
                HelpAction::new("F18", "Type"),
                HelpAction::new("Tab", "Library"),
                HelpAction::new("F12", "Cancel"),
            ])
            .render(frame, area);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let message = self.status_message.clone().unwrap_or_default();
        let cpf = if message.to_ascii_lowercase().contains("error") {
            CpfMessage::error("CPF9898", message)
        } else {
            CpfMessage::info("CPF0000", message)
        };
        cpf.render(frame, area);
    }
}

impl Default for ObjectBrowser {
    fn default() -> Self {
        Self::new()
    }
}

fn display_filter(value: &str) -> &str {
    if value.trim().is_empty() {
        "*ALL"
    } else {
        value
    }
}

fn format_system_time(time: std::time::SystemTime) -> String {
    let secs = time
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_queries_keep_qualified_names_types_and_filter_aliases() {
        for command in [
            "WRKOBJ OBJ(qgpl/du*) OBJTYPE(*pgm)",
            "WRKOBJ QGPL/DU* OBJTYPE(*PGM)",
            "WRKOBJ OBJ(*ALL) LIB(QGPL) FILTER('DU*') OBJTYPE(*PGM)",
        ] {
            let query = ObjectBrowser::query(command).unwrap();
            assert_eq!(query.library, "QGPL");
            assert_eq!(query.name, "DU*");
            assert_eq!(query.kind, "*PGM");
        }
        for invalid in [
            "WRKOBJ OBJ(APP/ONE) LIB(OTHER)",
            "WRKOBJ OBJ(ONE) FILTER(TWO)",
            "WRKOBJ ONE OBJ(TWO)",
            "WRKOBJ EXTRA(one)",
        ] {
            assert!(ObjectBrowser::query(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn filters_by_name_and_type() {
        let mut browser = ObjectBrowser::for_library("QGPL".to_string(), SessionContext::new(930));
        browser.objects = vec![
            ObjectInfo {
                id: None,
                library: "QGPL".to_string(),
                name: "CUSTOMERS".to_string(),
                type_: "*FILE".to_string(),
                attribute: "PF".to_string(),
                text: String::new(),
                owner: "QPGMR".to_string(),
                public_auth: "*USE".to_string(),
                size: "0".to_string(),
                changed: "-".to_string(),
            },
            ObjectInfo {
                id: None,
                library: "QGPL".to_string(),
                name: "HELLO".to_string(),
                type_: "*PGM".to_string(),
                attribute: "ELF".to_string(),
                text: String::new(),
                owner: "QPGMR".to_string(),
                public_auth: "*USE".to_string(),
                size: "0".to_string(),
                changed: "-".to_string(),
            },
        ];
        browser.name_filter = "CUST".to_string();
        browser.type_filter = "*FILE".to_string();
        browser.apply_filter();

        assert_eq!(browser.filtered_indices, vec![0]);
    }

    #[test]
    fn option_twelve_starts_create_prompt() {
        let mut browser = ObjectBrowser::for_library("QGPL".to_string(), SessionContext::new(931));
        browser
            .table
            .set_rows(vec![vec![String::new(), "QGPL".into()]]);
        assert_eq!(
            browser.handle_key(KeyEvent::from(KeyCode::Char('1'))).next,
            None
        );
        assert_eq!(
            browser.handle_key(KeyEvent::from(KeyCode::Char('2'))).next,
            None
        );
        assert!(browser.edit_mode.is_none());
        browser.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(matches!(browser.edit_mode, Some(EditMode::CreateName)));
    }
}
