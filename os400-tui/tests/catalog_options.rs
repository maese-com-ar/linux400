//! Real local catalog operations through the public screen/key contract.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::SessionContext;
use os400_tui::screens::object_browser::ObjectBrowser;
use os400_tui::screens::wrk_lib::WrkLib;
use os400_tui::screens::{Screen, ScreenId, ScreenResult};
use ratatui::{Terminal, backend::TestBackend};
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use tempfile::TempDir;

static ENV_LOCK: Mutex<()> = Mutex::new(());
struct Fixture {
    root: TempDir,
    previous: Vec<(&'static str, Option<OsString>)>,
    _lock: MutexGuard<'static, ()>,
}
impl Fixture {
    fn new() -> Self {
        let lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let root = tempfile::tempdir().unwrap();
        let mut previous = Vec::new();
        for (name, value) in [
            ("L400_ROOT", Some(root.path().as_os_str().to_owned())),
            (
                "L400_RUN_DIR",
                Some(root.path().join("run").into_os_string()),
            ),
            (
                "L400_SPOOL_DIR",
                Some(root.path().join("spool").into_os_string()),
            ),
            ("L400_RUNTIME_SOCKET", None),
            ("L400_RUNTIME_FD", None),
        ] {
            previous.push((name, std::env::var_os(name)));
            unsafe {
                if let Some(value) = value {
                    std::env::set_var(name, value);
                } else {
                    std::env::remove_var(name);
                }
            }
        }
        Self {
            root,
            previous,
            _lock: lock,
        }
    }
    fn library(&self, name: &str) {
        l400::create_library(self.root.path(), name).unwrap();
    }
    fn libraries(&self) -> WrkLib {
        for name in ["AAA", "BBB", "CCC"] {
            self.library(name);
        }
        WrkLib::new(SessionContext::new(980))
    }
    fn objects(&self) -> ObjectBrowser {
        self.library("TEST");
        for name in ["A", "B", "C"] {
            self.object(name);
        }
        ObjectBrowser::for_library("TEST".into(), SessionContext::new(981))
    }
    fn object(&self, name: &str) {
        l400::create_object(&self.root.path().join("TEST"), name, "*PGM").unwrap();
    }
    fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join(name)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        for (name, value) in &self.previous {
            unsafe {
                if let Some(value) = value {
                    std::env::set_var(name, value);
                } else {
                    std::env::remove_var(name);
                }
            }
        }
    }
}
fn press(screen: &mut dyn Screen, code: KeyCode) -> ScreenResult {
    screen.handle_key(KeyEvent::from(code))
}
fn option(screen: &mut dyn Screen, text: &str) {
    for ch in text.chars() {
        assert!(press(screen, KeyCode::Char(ch)).next.is_none());
    }
}
fn rendered(screen: &mut dyn Screen, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| screen.render(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn assert_cataloged(path: &Path) {
    l400::describe_object(path).unwrap();
}

#[test]
fn library_options_resume_in_display_order_after_child_returns() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "3");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "5");
    let first = press(&mut screen, KeyCode::Enter);
    assert_eq!(first.next, Some(ScreenId::ObjectBrowser));
    assert_eq!(first.data.as_deref(), Some("AAA"));
    let second = screen.activate();
    assert_eq!(second.next, Some(ScreenId::ObjectDetail));
    assert_eq!(second.data.as_deref(), Some("DSPOBJD OBJ(BBB)"));
    assert!(screen.activate().next.is_none());
}

#[test]
fn library_deletes_each_require_confirmation_and_survive_row_reindexing() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("AAA"));
    press(&mut screen, KeyCode::Enter);
    assert!(!fixture.path("AAA").exists());
    assert_cataloged(&fixture.path("BBB"));
    assert!(
        screen
            .contextual_help()
            .join(" ")
            .contains("Confirm library")
    );
    press(&mut screen, KeyCode::Enter);
    assert!(!fixture.path("BBB").exists());
    assert_cataloged(&fixture.path("CCC"));
}

#[test]
fn cancelling_a_library_confirmation_cancels_remaining_options() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    press(&mut screen, KeyCode::F(12));
    assert!(screen.activate().next.is_none());
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("AAA"));
    assert_cataloged(&fixture.path("BBB"));
}

#[test]
fn an_invalid_option_rejects_the_whole_library_submission() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "99");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 80, 24).contains("option 99"));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("AAA"));
}

#[test]
fn replacing_a_queued_library_stops_the_batch_instead_of_retargeting() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "5");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    assert_eq!(
        press(&mut screen, KeyCode::Enter).next,
        Some(ScreenId::ObjectDetail)
    );
    l400::delete_object(&fixture.path("BBB")).unwrap();
    fixture.library("BBB");
    assert!(screen.activate().next.is_none());
    assert!(rendered(&mut screen, 132, 27).contains("remaining options cancelled"));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("BBB"));
    assert_cataloged(&fixture.path("CCC"));
}

#[test]
fn refreshing_preserves_library_selection_and_filter_maps_to_visible_row() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    press(&mut screen, KeyCode::Down);
    fixture.library("AAB");
    press(&mut screen, KeyCode::F(5));
    option(&mut screen, "3");
    assert_eq!(
        press(&mut screen, KeyCode::Enter).data.as_deref(),
        Some("BBB")
    );
    screen.activate();
    press(&mut screen, KeyCode::F(17));
    option(&mut screen, "CCC");
    press(&mut screen, KeyCode::Enter);
    option(&mut screen, "3");
    assert_eq!(
        press(&mut screen, KeyCode::Enter).data.as_deref(),
        Some("CCC")
    );
}

#[test]
fn object_options_resume_and_keep_identity_when_list_order_changes() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "5");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "5");
    assert_eq!(
        press(&mut screen, KeyCode::Enter).data.as_deref(),
        Some("DSPOBJD OBJ(TEST/A)")
    );
    fixture.object("AB");
    assert_eq!(
        screen.activate().data.as_deref(),
        Some("DSPOBJD OBJ(TEST/B)")
    );
    assert!(screen.activate().next.is_none());
}

#[test]
fn object_deletes_are_confirmed_individually_and_cancel_stops_the_batch() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    press(&mut screen, KeyCode::Enter);
    assert!(!fixture.path("TEST/A").exists());
    assert_cataloged(&fixture.path("TEST/B"));
    press(&mut screen, KeyCode::Esc);
    screen.activate();
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/B"));
    assert_cataloged(&fixture.path("TEST/C"));
}

#[test]
fn replacing_an_object_while_its_delete_dialog_is_open_preserves_the_replacement() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    l400::delete_object(&fixture.path("TEST/A")).unwrap();
    fixture.object("A");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 80, 24).contains("changed or disappeared"));
    assert_cataloged(&fixture.path("TEST/A"));
    assert_cataloged(&fixture.path("TEST/B"));
}

#[test]
fn a_missing_queued_object_stops_later_destructive_options() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "5");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "5");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    l400::delete_object(&fixture.path("TEST/B")).unwrap();
    assert!(screen.activate().next.is_none());
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/C"));
}

#[test]
fn a_wrong_object_type_cancels_later_options_and_reports_the_requirement() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "3");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 80, 24).contains("requires a *FILE PF"));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/B"));
}

#[test]
fn rename_then_display_keeps_the_next_original_object_selected() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "7");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "5");
    press(&mut screen, KeyCode::Enter);
    press(&mut screen, KeyCode::Backspace);
    option(&mut screen, "Z");
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/A"));
    let next = press(&mut screen, KeyCode::Enter);
    assert_eq!(next.data.as_deref(), Some("DSPOBJD OBJ(TEST/B)"));
    assert!(!fixture.path("TEST/A").exists());
    assert_cataloged(&fixture.path("TEST/Z"));
}

#[test]
fn contextual_help_and_footer_follow_the_active_entry_and_confirmation() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    assert!(
        screen
            .contextual_help()
            .join(" ")
            .contains("submit all rows")
    );
    option(&mut screen, "7");
    press(&mut screen, KeyCode::Enter);
    assert!(
        screen
            .contextual_help()
            .join(" ")
            .contains("new object name")
    );
    for (width, height) in [(80, 24), (132, 27)] {
        let display = rendered(&mut screen, width, height);
        assert!(display.contains("Enter=Confirm"));
        assert!(display.contains("F12=Cancel batch"));
        assert!(!display.contains("F5=Refresh"));
    }
    press(&mut screen, KeyCode::Enter);
    assert!(
        screen
            .contextual_help()
            .join(" ")
            .contains("Confirm object")
    );
    press(&mut screen, KeyCode::F(12));
    press(&mut screen, KeyCode::F(17));
    assert!(screen.contextual_help().join(" ").contains("name filter"));
}

#[test]
fn replacing_a_library_while_confirmation_is_open_preserves_the_replacement() {
    let fixture = Fixture::new();
    let mut screen = fixture.libraries();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    l400::delete_object(&fixture.path("AAA")).unwrap();
    fixture.library("AAA");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 132, 27).contains("changed or disappeared"));
    assert_cataloged(&fixture.path("AAA"));
    assert_cataloged(&fixture.path("BBB"));
}

#[test]
fn an_invalid_object_option_rejects_preceding_destructive_options() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "99");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 80, 24).contains("option 99"));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/A"));
}

#[test]
fn an_unavailable_copy_cancels_remaining_object_options() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "6");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen, 80, 24).contains("Copy requires"));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/B"));
}

#[test]
fn cancelling_a_rename_entry_cancels_remaining_object_options() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    option(&mut screen, "7");
    press(&mut screen, KeyCode::Down);
    option(&mut screen, "4");
    press(&mut screen, KeyCode::Enter);
    press(&mut screen, KeyCode::F(12));
    press(&mut screen, KeyCode::Enter);
    assert_cataloged(&fixture.path("TEST/A"));
    assert_cataloged(&fixture.path("TEST/B"));
    assert!(
        screen
            .contextual_help()
            .join(" ")
            .contains("submit all rows")
    );
}

#[test]
fn object_refresh_preserves_the_selected_identity_after_an_insert() {
    let fixture = Fixture::new();
    let mut screen = fixture.objects();
    press(&mut screen, KeyCode::Down);
    fixture.object("AB");
    press(&mut screen, KeyCode::F(5));
    option(&mut screen, "5");
    assert_eq!(
        press(&mut screen, KeyCode::Enter).data.as_deref(),
        Some("DSPOBJD OBJ(TEST/B)")
    );
}
