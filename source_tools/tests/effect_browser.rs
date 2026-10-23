use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use l400_rpg_frontend::{
    io::IoProgram,
    sql::SqlProgram,
    xref::{ResourceId, ResourceKind, SymbolId},
};
use l400_source_tools::{Action, EntryIdentity, RpgReferences};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
const COMBINED: &str = include_str!("../../rpg_frontend/examples/sql_records.rpgle");
const SQL: &str = include_str!("../../rpg_frontend/examples/sql_local_hosts.rpgle");
const IO: &str = include_str!("../../rpg_frontend/examples/record_mutations.rpgle");
#[test]
fn local_record_operands_navigate_to_their_own_procedure_structure() {
    let source = include_str!("../../rpg_frontend/examples/local_record_buffers.rpgle");
    let (mut v, current) = open(source, '4');
    assert!(v.error().is_none());
    seek(&mut v, &current, |e| {
        e.kind == "RecordOutput"
            && e.symbol()
                .is_some_and(|s| s.procedure.as_deref() == Some("SCAN") && s.name == "ROW")
    });
    let selected = v.selected().unwrap().clone();
    key(&mut v, KeyCode::Tab, &current);
    assert!(v.entries().all(|e| e.identity == selected.identity));
    assert!(v.entries().any(|e| e.kind == "DEF/Structure"));
    assert_eq!(
        key(&mut v, KeyCode::Enter, &current),
        Action::Locate {
            row: selected.position.line - 1,
            column: selected.position.column - 1
        }
    );
    assert_eq!(current.join("\n"), source);
    let rendered = text(&image(&mut v, 80, 18));
    assert!(rendered.contains("SCAN/ROW"), "{rendered}");
}
fn lines(s: &str) -> Vec<String> {
    s.split('\n').map(str::to_string).collect()
}
fn key(v: &mut RpgReferences, k: KeyCode, current: &[String]) -> Action {
    v.handle(KeyEvent::from(k), current)
}
fn open(s: &str, profile: char) -> (RpgReferences, Vec<String>) {
    let current = lines(s);
    let mut view = RpgReferences::new(&current, "SQLRPGLE").unwrap();
    key(&mut view, KeyCode::Char(profile), &current);
    (view, current)
}
fn image(v: &mut RpgReferences, width: u16, height: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, width, height));
    (&mut *v).render(b.area, &mut b);
    b
}
fn text(b: &Buffer) -> String {
    b.content
        .chunks(usize::from(b.area.width))
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn resource(kind: ResourceKind, name: &str) -> EntryIdentity {
    EntryIdentity::Resource(ResourceId {
        kind,
        name: name.into(),
    })
}
fn seek(
    v: &mut RpgReferences,
    current: &[String],
    matches: impl Fn(&l400_source_tools::Entry) -> bool,
) {
    key(v, KeyCode::Home, current);
    for _ in 0..v.entries().count() {
        if v.selected().is_some_and(&matches) {
            return;
        }
        key(v, KeyCode::Down, current);
    }
    panic!("Expected real typed reference not found");
}
#[test]
fn each_explicit_profile_contains_the_actual_complete_typed_index() {
    for (source, profile) in [(SQL, '3'), (IO, '4'), (COMBINED, '5')] {
        let index = match profile {
            '3' => SqlProgram::precompile(source)
                .unwrap()
                .cross_reference()
                .unwrap(),
            '4' => IoProgram::compile(source)
                .unwrap()
                .cross_reference()
                .unwrap(),
            _ => SqlProgram::precompile_with_records(source)
                .unwrap()
                .cross_reference()
                .unwrap(),
        };
        let (v, current) = open(source, profile);
        assert!(v.error().is_none());
        let expected = index.definitions.len()
            + index.references.len()
            + index.resources.len()
            + index.resource_references.len();
        assert_eq!(v.entries().count(), expected);
        for (id, d) in &index.definitions {
            assert!(
                v.entries()
                    .any(|e| e.identity == EntryIdentity::Symbol(id.clone())
                        && e.position == d.position
                        && e.kind.starts_with("DEF/"))
            );
        }
        for r in &index.references {
            assert!(
                v.entries()
                    .any(|e| e.identity == EntryIdentity::Symbol(r.symbol.clone())
                        && e.position == r.position
                        && e.kind == format!("{:?}", r.usage))
            );
        }
        for (id, d) in &index.resources {
            assert!(
                v.entries()
                    .any(|e| e.identity == EntryIdentity::Resource(id.clone())
                        && e.position == d.position
                        && e.kind == format!("DEF/{:?}", id.kind))
            );
        }
        for r in &index.resource_references {
            assert!(v.entries().any(
                |e| e.identity == EntryIdentity::Resource(r.resource.clone())
                    && e.position == r.position
                    && e.kind == format!("RES/{:?}", r.usage)
            ));
        }
        assert_eq!(current.join("\n"), source);
    }
}
#[test]
fn member_type_never_infers_a_profile_or_executes_source() {
    for kind in ["RPGLE", "rpgle", "SQLRPGLE", "sqlrpgle"] {
        let current = lines(COMBINED);
        let mut v = RpgReferences::new(&current, kind).unwrap();
        key(&mut v, KeyCode::Enter, &current);
        assert_eq!(v.entries().count(), 0);
        assert!(v.error().is_none());
        assert!(text(&image(&mut v, 40, 10)).contains("Choose format"));
        key(&mut v, KeyCode::Char('5'), &current);
        assert_eq!(v.entries().count(), 58);
    }
}
#[test]
fn wrong_profile_clears_all_rows_and_explicit_reselection_recovers() {
    for (source, wrong, correct) in [
        (SQL, '4', '3'),
        (IO, '3', '4'),
        (COMBINED, '3', '5'),
        (COMBINED, '4', '5'),
        (COMBINED, '1', '5'),
    ] {
        let (mut v, current) = open(source, wrong);
        assert!(v.error().is_some());
        assert_eq!(v.entries().count(), 0);
        assert!(v.selected().is_none());
        let Action::Locate { row, column } = key(&mut v, KeyCode::Enter, &current) else {
            panic!("Expected the located profile error, without reference rows");
        };
        assert!(row < current.len() && column <= current[row].len());
        key(&mut v, KeyCode::F(4), &current);
        key(&mut v, KeyCode::Char(correct), &current);
        assert!(v.error().is_none());
        assert!(v.entries().count() > 0);
    }
}
#[test]
fn cursor_and_variable_homonyms_filter_without_merging_namespaces() {
    let source = "**free\ndcl-s C int(5);\nexec sql declare C cursor for select n from synthetic;\nexec sql open C;exec sql fetch C into :C;exec sql close C;\n";
    let (mut v, current) = open(source, '3');
    assert!(v.error().is_none());
    let cursor = resource(ResourceKind::Cursor, "C");
    seek(&mut v, &current, |e| {
        e.identity == cursor && e.kind == "RES/Fetch"
    });
    let chosen = v.selected().unwrap().clone();
    assert!(chosen.symbol().is_none());
    assert_eq!(chosen.resource().unwrap().name, "C");
    key(&mut v, KeyCode::Tab, &current);
    assert_eq!(v.entries().count(), 4);
    assert!(v.entries().all(|e| e.identity == cursor));
    assert_eq!(v.selected(), Some(&chosen));
    key(&mut v, KeyCode::Tab, &current);
    seek(&mut v, &current, |e| {
        e.symbol().is_some_and(|s| s.name == "C")
    });
    key(&mut v, KeyCode::Tab, &current);
    assert_eq!(v.entries().count(), 2);
    assert!(v.entries().all(|e| e.resource().is_none()));
    assert!(text(&image(&mut v, 80, 12)).contains("*GLOBAL/C"));
}
#[test]
fn cursor_and_file_homonyms_filter_and_locate_independently() {
    let source = "**free\ndcl-f C keyed usage(*input);\ndcl-ds Row qualified;N int(5);end-ds;\nchain 1 C Row;\nexec sql declare C cursor for select n from synthetic;\nexec sql open C;exec sql fetch C into :Row.N;exec sql close C;\n";
    let (mut v, current) = open(source, '5');
    assert!(v.error().is_none());
    for (kind, expected, row, column) in [
        (ResourceKind::File, 2, 1, 6),
        (ResourceKind::Cursor, 4, 4, 17),
    ] {
        let identity = resource(kind, "C");
        seek(&mut v, &current, |e| {
            e.identity == identity && e.kind.starts_with("DEF/")
        });
        key(&mut v, KeyCode::Tab, &current);
        assert_eq!(v.entries().count(), expected);
        assert!(v.entries().all(|e| e.identity == identity));
        assert_eq!(
            key(&mut v, KeyCode::Enter, &current),
            Action::Locate { row, column }
        );
        key(&mut v, KeyCode::Tab, &current);
    }
}
#[test]
fn sql_local_and_global_hosts_keep_exact_scope_when_filtered() {
    let (mut v, current) = open(SQL, '3');
    let local = EntryIdentity::Symbol(SymbolId {
        procedure: Some("PROCESS".into()),
        name: "N".into(),
    });
    seek(&mut v, &current, |e| {
        e.identity == local && e.kind == "SqlOutput"
    });
    key(&mut v, KeyCode::Tab, &current);
    assert!(v.entries().all(|e| e.identity == local));
    assert_eq!(v.entries().count(), 2);
    let chosen = v.selected().unwrap().clone();
    assert!(chosen.detail.contains("conditional SQL output"));
    assert!(chosen.detail.contains("caller=PROCESS"));
    assert_eq!(
        key(&mut v, KeyCode::Enter, &current),
        Action::Locate {
            row: chosen.position.line - 1,
            column: chosen.position.column - 1
        }
    );
}
#[test]
fn cursor_binding_and_whole_record_roles_remain_visible_as_source_roles() {
    let (mut v, current) = open(COMBINED, '5');
    seek(&mut v, &current, |e| e.kind == "CursorInput");
    assert!(
        v.selected()
            .unwrap()
            .detail
            .contains("DECLARE binding, read at OPEN")
    );
    for (role, detail) in [
        ("RecordInput", "whole DS record source"),
        ("RecordOutput", "whole DS record destination"),
        ("SqlNullOutput", "conditional SQL output"),
    ] {
        seek(&mut v, &current, |e| e.kind == role);
        assert!(v.selected().unwrap().detail.contains(detail));
    }
}
#[test]
fn every_real_symbol_and_resource_coordinate_locates_its_snapshot_token() {
    let (mut v, current) = open(COMBINED, '5');
    assert_eq!(v.entries().count(), 58);
    let all = v.entries().cloned().collect::<Vec<_>>();
    for e in all {
        let row = e.position.line - 1;
        let column = e.position.column - 1;
        let name = match &e.identity {
            EntryIdentity::Symbol(s) => &s.name,
            EntryIdentity::Resource(r) => &r.name,
        };
        // Qualified identity, unqualified token at a field declaration.
        let token = if e.kind == "DEF/Field" {
            name.rsplit('.').next().unwrap()
        } else {
            name.as_str()
        };
        assert!(
            current[row][column..]
                .to_ascii_uppercase()
                .starts_with(token),
            "{e:?}"
        );
        assert_eq!(
            key(&mut v, KeyCode::Enter, &current),
            Action::Locate { row, column }
        );
        key(&mut v, KeyCode::Down, &current);
    }
}
#[test]
fn resource_paging_uses_viewport_and_filter_reset_retains_occurrence() {
    let (mut v, current) = open(COMBINED, '5');
    image(&mut v, 80, 10);
    seek(&mut v, &current, |e| e.kind == "RES/Fetch");
    let selected = v.selected().unwrap().clone();
    key(&mut v, KeyCode::Tab, &current);
    assert_eq!(v.entries().count(), 4);
    assert_eq!(v.selected(), Some(&selected));
    assert!(text(&image(&mut v, 80, 10)).contains("4/4"));
    key(&mut v, KeyCode::Home, &current);
    let first = v.selected().unwrap().clone();
    key(&mut v, KeyCode::PageDown, &current);
    assert_eq!(v.selected(), Some(&selected));
    key(&mut v, KeyCode::PageUp, &current);
    assert_eq!(v.selected(), Some(&first));
    key(&mut v, KeyCode::Tab, &current);
    assert_eq!(v.entries().count(), 58);
    assert_eq!(v.selected(), Some(&first));
    key(&mut v, KeyCode::F(4), &current);
    assert_eq!(v.entries().count(), 0);
    key(&mut v, KeyCode::Char('3'), &current);
    assert!(v.error().is_some());
    assert_eq!(v.entries().count(), 0);
}
#[test]
fn resource_navigation_refuses_modified_live_buffers() {
    let (mut v, mut current) = open(COMBINED, '5');
    seek(&mut v, &current, |e| e.kind == "RES/Fetch");
    current[57] = current[57].replace("from C", "from D");
    assert_eq!(key(&mut v, KeyCode::Enter, &current), Action::Continue);
    assert!(v.error().unwrap().contains("Buffer changed"));
    assert_eq!(v.entries().count(), 0);
}
#[test]
fn five_choices_and_return_shortcut_fit_minimum_widget_size() {
    let current = lines(COMBINED);
    let mut v = RpgReferences::new(&current, "RPGLE").unwrap();
    let screen = text(&image(&mut v, 40, 10));
    for choice in [
        "1=RPG free",
        "2=RPG columns",
        "3=RPG SQL",
        "4=RPG record I/O",
        "5=RPG SQL + record I/O",
        "source is never run",
        "F12=Back",
    ] {
        assert!(screen.contains(choice), "{choice}: {screen}");
    }
    assert_eq!(key(&mut v, KeyCode::F(12), &current), Action::Cancel);
}
#[test]
fn control_keys_releases_cancel_and_help_do_not_select_or_run_profiles() {
    let current = lines(COMBINED);
    let mut v = RpgReferences::new(&current, "SQLRPGLE").unwrap();
    for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
        v.handle(KeyEvent::new(KeyCode::Char('5'), modifiers), &current);
        assert_eq!(v.entries().count(), 0);
    }
    let mut release = KeyEvent::from(KeyCode::Char('5'));
    release.kind = KeyEventKind::Release;
    v.handle(release, &current);
    assert_eq!(v.entries().count(), 0);
    assert_eq!(key(&mut v, KeyCode::Esc, &current), Action::Cancel);
    let help = v.help().join("\n");
    for phrase in [
        "SQLRPGLE",
        "3=RPG SQL",
        "FILE/name, CURSOR/name",
        "not runtime effects",
        "F7",
    ] {
        assert!(help.contains(phrase));
    }
    assert_eq!(current.join("\n"), COMBINED);
}
#[test]
fn malformed_sql_has_a_diagnostic_and_no_old_or_partial_entries() {
    let source = "**free\ndcl-s N int(5);\nexec sql select n into :Missing from synthetic;\n";
    let (mut v, current) = open(source, '3');
    assert!(v.error().unwrap().contains("Unknown host"));
    assert_eq!(v.entries().count(), 0);
    let screen = text(&image(&mut v, 80, 12));
    assert!(screen.contains("No reference listing"));
    assert!(!screen.contains("DEF/Global"));
    key(&mut v, KeyCode::F(4), &current);
    assert!(v.error().is_none());
    assert_eq!(v.entries().count(), 0);
}
