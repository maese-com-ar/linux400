use crossterm::event::{KeyCode, KeyEvent};
use l400::{list_libraries, list_objects, resolve_l400_root};
use ratatui::{Frame, layout::Rect};

use crate::screens::{Screen, ScreenId, ScreenResult, classic};
use crate::session::SessionContext;
use crate::style::*;
use crate::widgets::help_bar::{HelpAction, HelpBar};
use crate::widgets::subfile_table::SubfileTable;

pub struct PdmBrowser {
    libraries: Vec<String>,
    source_library: Option<String>,
    source_files: Vec<(String, String)>,
    status: Option<String>,
    table: SubfileTable,
    session: SessionContext,
}

impl PdmBrowser {
    pub fn new() -> Self {
        Self::with_session(SessionContext::new(std::process::id() as u64))
    }

    pub fn with_session(session: SessionContext) -> Self {
        Self::with_library(session, None)
    }

    pub fn with_library(session: SessionContext, library: Option<String>) -> Self {
        let mut s = Self {
            libraries: vec![],
            source_library: None,
            source_files: Vec::new(),
            status: None,
            table: SubfileTable::new(vec!["Library"], vec![30]),
            session,
        };
        if let Some(library) = library.filter(|v| l400::object::validate_object_name(v).is_ok()) {
            s.open_library(library);
        } else {
            s.refresh();
        }
        s
    }

    fn load_libraries(session: &SessionContext) -> Result<Vec<String>, String> {
        let available = if session.uses_runtime() {
            let mut objects = session.catalog_objects("STRPDM", &[])?;
            if !objects
                .iter()
                .any(|o| o.get("NAME").is_some_and(|v| v == "QTEMP"))
            {
                objects.extend(session.catalog_objects("WRKLIB", &["LIB(QTEMP)".into()])?);
            }
            Ok(objects
                .into_iter()
                .filter_map(|mut o| o.remove("NAME"))
                .collect::<Vec<_>>())
        } else {
            list_libraries(&resolve_l400_root()).map_err(|e| e.to_string())
        };
        match available {
            Ok(libraries) => {
                let mut ordered = Vec::new();
                for library in session.snapshot().library_list {
                    if libraries
                        .iter()
                        .any(|entry| entry.eq_ignore_ascii_case(&library))
                        && !ordered
                            .iter()
                            .any(|entry: &String| entry.eq_ignore_ascii_case(&library))
                    {
                        ordered.push(library);
                    }
                }
                for library in libraries {
                    if !ordered
                        .iter()
                        .any(|entry| entry.eq_ignore_ascii_case(&library))
                    {
                        ordered.push(library);
                    }
                }
                Ok(ordered)
            }
            Err(error) => Err(error),
        }
    }

    fn load_source_files(&self, library: &str) -> Result<Vec<(String, String)>, String> {
        if self.session.uses_runtime() {
            let objects = self
                .session
                .catalog_objects("STRPDM", &[l400::cl::encode_field("LIB", library)])?;
            return Ok(objects
                .into_iter()
                .filter(|o| o.get("ATTRIBUTE").is_some_and(|a| a == "SRC"))
                .filter_map(|mut o| Some((o.remove("NAME")?, o.remove("TEXT").unwrap_or_default())))
                .collect());
        }
        let library_path = resolve_l400_root().join(library);
        list_objects(&library_path)
            .map(|objects| {
                objects
                    .into_iter()
                    .filter(|object| {
                        object.objtype == "*FILE" && object.attribute.as_deref() == Some("SRC")
                    })
                    .map(|object| (object.name, object.text.unwrap_or_default()))
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    fn refresh(&mut self) {
        if let Some(library) = self.source_library.clone() {
            let selected = self
                .table
                .selected()
                .and_then(|i| self.source_files.get(i))
                .map(|f| f.0.clone());
            match self.load_source_files(&library) {
                Ok(files) => {
                    self.source_files = files;
                    self.status = self
                        .source_files
                        .is_empty()
                        .then(|| "No accessible source file in this library".into());
                }
                Err(error) => {
                    self.source_files.clear();
                    self.status = Some(error);
                }
            }
            self.table.set_rows(
                self.source_files
                    .iter()
                    .map(|(name, text)| vec![name.clone(), text.clone()])
                    .collect(),
            );
            if let Some(index) =
                selected.and_then(|name| self.source_files.iter().position(|file| file.0 == name))
            {
                self.table.select(index);
            }
            return;
        }
        let selected = self.selected_library().map(str::to_string);
        match Self::load_libraries(&self.session) {
            Ok(libraries) => {
                self.libraries = libraries;
                self.status = None;
            }
            Err(error) => {
                self.libraries.clear();
                self.status = Some(error);
            }
        }
        self.table.set_rows(
            self.libraries
                .iter()
                .map(|library| vec![library.clone()])
                .collect(),
        );
        if let Some(index) =
            selected.and_then(|name| self.libraries.iter().position(|library| *library == name))
        {
            self.table.select(index);
        }
    }

    fn open_library(&mut self, library: String) {
        self.source_library = Some(library);
        self.source_files.clear();
        self.table = SubfileTable::new(vec!["Source file", "Text"], vec![20, 48]);
        self.refresh();
    }

    fn back_to_libraries(&mut self) {
        let library = self.source_library.take();
        self.source_files.clear();
        self.table = SubfileTable::new(vec!["Library"], vec![30]);
        self.refresh();
        if let Some(index) =
            library.and_then(|name| self.libraries.iter().position(|entry| *entry == name))
        {
            self.table.select(index);
        }
    }

    fn selected_library(&self) -> Option<&str> {
        self.table
            .selected()
            .and_then(|i| self.libraries.get(i).map(|s| s.as_str()))
    }
}

impl Default for PdmBrowser {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen for PdmBrowser {
    fn contextual_help(&self) -> Vec<String> {
        [
            "STRPDM - Programming Development Manager",
            "Select a library, then select a source file and press Enter.",
            "The file list includes every accessible file with attribute SRC.",
            "F12 returns from source files to the library list.",
            "F5 reloads libraries. F3 or F12 returns to the previous display.",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn render(&mut self, frame: &mut Frame) {
        let area = crate::screens::screen_area(frame);
        classic::title(frame, area, "STRPDM", "Programming Development Manager");
        if let Some(library) = &self.source_library {
            classic::line(
                frame,
                area,
                2,
                2,
                format!("Library: {library}"),
                STYLE_NORMAL,
            );
        }
        classic::line(
            frame,
            area,
            4,
            2,
            if self.source_library.is_some() {
                "Select a source file, press Enter."
            } else {
                "Select a library, press Enter."
            },
            STYLE_NORMAL,
        );
        self.table.render(
            frame,
            Rect::new(
                area.x + 1,
                area.y + 6,
                area.width.saturating_sub(2),
                area.height.saturating_sub(11),
            ),
        );
        if let Some(status) = &self.status {
            classic::line(
                frame,
                area,
                area.height.saturating_sub(4),
                2,
                status,
                STYLE_NORMAL,
            );
        }
        self.render_help(
            frame,
            Rect::new(
                area.x + 2,
                area.bottom().saturating_sub(2),
                area.width.saturating_sub(4),
                2,
            ),
        );
    }

    fn handle_key(&mut self, key: KeyEvent) -> ScreenResult {
        match key.code {
            KeyCode::F(12) | KeyCode::Esc if self.source_library.is_some() => {
                self.back_to_libraries();
                ScreenResult::none()
            }
            KeyCode::F(3) | KeyCode::F(12) | KeyCode::Esc => ScreenResult::goto(ScreenId::MainMenu),
            KeyCode::F(5) => {
                self.refresh();
                ScreenResult::none()
            }
            KeyCode::Up | KeyCode::BackTab => {
                self.table.select_prev();
                ScreenResult::none()
            }
            KeyCode::Down | KeyCode::Tab => {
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
            KeyCode::Enter => {
                if let Some(library) = &self.source_library {
                    return self
                        .table
                        .selected()
                        .and_then(|index| self.source_files.get(index))
                        .map(|(file, _)| {
                            ScreenResult::with_data(
                                ScreenId::WrkMbrPdm,
                                format!("{library}/{file}"),
                            )
                        })
                        .unwrap_or_else(ScreenResult::none);
                }
                if let Some(library) = self.selected_library().map(str::to_string) {
                    self.open_library(library);
                }
                ScreenResult::none()
            }
            _ => ScreenResult::none(),
        }
    }
}

impl PdmBrowser {
    fn render_help(&self, frame: &mut Frame, area: Rect) {
        HelpBar::new()
            .command("STRPDM")
            .actions(vec![
                HelpAction::new("F3", "Exit"),
                HelpAction::new("F5", "Refresh"),
                HelpAction::new("F12", "Cancel"),
                HelpAction::new("Enter", "Select"),
            ])
            .render(frame, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RootGuard(Option<std::ffi::OsString>);
    impl Drop for RootGuard {
        fn drop(&mut self) {
            unsafe {
                if let Some(root) = &self.0 {
                    std::env::set_var("L400_ROOT", root);
                } else {
                    std::env::remove_var("L400_ROOT");
                }
            }
        }
    }

    #[test]
    fn every_source_file_is_selectable_and_back_restores_the_library() {
        crate::test_support::isolated_environment_test(
            concat!(
                module_path!(),
                "::every_source_file_is_selectable_and_back_restores_the_library"
            ),
            || {
                let root = tempfile::tempdir().unwrap();
                let _guard = RootGuard(std::env::var_os("L400_ROOT"));
                unsafe {
                    std::env::set_var("L400_ROOT", root.path());
                }
                let library = root.path().join("DEVLIB");
                std::fs::create_dir(&library).unwrap();
                l400::object::catalog_object(&library, "*LIB", None, None).unwrap();
                for (name, attribute) in [("ACSRC", "SRC"), ("BCSRC", "SRC"), ("FAKESRC", "PF")] {
                    let path = library.join(name);
                    std::fs::create_dir(&path).unwrap();
                    l400::object::catalog_object(&path, "*FILE", Some(attribute), Some(name))
                        .unwrap();
                }
                let mut browser = PdmBrowser::new();
                assert_eq!(
                    browser.handle_key(KeyEvent::from(KeyCode::Enter)).next,
                    None
                );
                assert_eq!(browser.source_files.len(), 2);
                assert!(browser.source_files.iter().all(|file| file.0 != "FAKESRC"));
                browser.handle_key(KeyEvent::from(KeyCode::Down));
                assert_eq!(
                    browser
                        .handle_key(KeyEvent::from(KeyCode::Enter))
                        .data
                        .as_deref(),
                    Some("DEVLIB/BCSRC")
                );
                browser.handle_key(KeyEvent::from(KeyCode::F(5)));
                assert_eq!(
                    browser
                        .handle_key(KeyEvent::from(KeyCode::Enter))
                        .data
                        .as_deref(),
                    Some("DEVLIB/BCSRC")
                );
                assert_eq!(
                    browser.handle_key(KeyEvent::from(KeyCode::F(12))).next,
                    None
                );
                assert!(browser.source_library.is_none());
                assert_eq!(browser.selected_library(), Some("DEVLIB"));
            },
        );
    }

    #[test]
    fn an_empty_library_does_not_invent_a_source_file() {
        let mut browser = PdmBrowser::new();
        browser.source_library = Some("EMPTY".into());
        browser.source_files.clear();
        browser.table.set_rows(Vec::new());
        assert_eq!(
            browser.handle_key(KeyEvent::from(KeyCode::Enter)).next,
            None
        );
    }
}
