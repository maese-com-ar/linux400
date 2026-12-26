use super::*;
use crate::screens::job_test_support::{server, status};
use l400::service::Response;
use ratatui::{Terminal, backend::TestBackend};

fn loaded(date: &str, revision: &str, change: &str) -> Response {
    let table = ResultTable {
        columns: ["SYSVAL", "VALUE", "CHANGE", "DESCRIPTION", "REVISION"]
            .map(String::from)
            .into(),
        rows: [
            ["QSYSNAME", "LABSYS", "*NO", "System name", revision],
            [
                "QDATEFMT",
                date,
                change,
                "Operator date, ISO / DMY / MDY",
                revision,
            ],
            [
                "QKRNGRD",
                "*YES",
                "*NO",
                "Kernel guard configured on this job",
                revision,
            ],
        ]
        .into_iter()
        .map(|row| row.map(|s| Some(s.into())).into())
        .collect(),
    };
    Response {
        tables: vec![table],
        ..status("CPF0000", "Values loaded")
    }
}

fn render(screen: &mut WrkSysVal, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|frame| screen.render(frame)).unwrap();
    term.backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

fn keys(screen: &mut WrkSysVal, codes: &[KeyCode]) {
    for code in codes {
        screen.handle_key(KeyEvent::from(*code));
    }
}

#[test]
fn display_requires_explicit_review_then_f10_on_the_same_job() {
    use KeyCode::*;
    let (_root, context, worker) =
        server(vec![loaded("ISO", "4", "*YES"), loaded("DMY", "5", "*YES")]);
    let mut screen = WrkSysVal::with_session(context);
    for size in [(80, 24), (132, 27)] {
        let text = render(&mut screen, size.0, size.1);
        for label in [
            "WRKSYSVAL",
            "LABSYS",
            "Operator date",
            "QDATEFMT",
            "F5=Refresh",
        ] {
            assert!(text.contains(label), "{label}");
        }
    }
    keys(&mut screen, &[Down, Char('2')]);
    assert!(matches!(screen.action, Action::Browse));
    keys(
        &mut screen,
        &[Enter, Char('m'), Char('d'), Char('y'), Enter, F(12)],
    );
    assert_eq!(screen.selected().unwrap().value, "ISO");
    keys(&mut screen, &[F(4), Char('d'), Char('m'), Char('y'), F(10)]);
    assert!(matches!(screen.action, Action::Edit(_)));
    keys(&mut screen, &[Enter]);
    let text = render(&mut screen, 80, 24);
    assert!(text.contains("F10=Apply") && text.contains("New  DMY"));
    keys(&mut screen, &[F(10), F(10)]);
    let requests = worker.join().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].command, "WRKSYSVAL");
    assert_eq!(requests[1].command, "CHGSYSVAL");
    assert_eq!(
        requests[1].arguments,
        ["SYSVAL(QDATEFMT)", "VALUE(DMY)", "REVISION(4)"]
    );
    assert_eq!(screen.selected().unwrap().value, "DMY");
    assert_eq!(screen.revision, Some(5));
}

#[test]
fn old_data_and_change_rights_disappear_on_refresh_failure() {
    let (_root, context, worker) = server(vec![
        loaded("ISO", "1", "*NO"),
        status("CPF2204", "permission revoked"),
    ]);
    let mut screen = WrkSysVal::with_session(context);
    keys(&mut screen, &[KeyCode::Down, KeyCode::F(4)]);
    assert!(matches!(screen.action, Action::Browse));
    assert!(screen.status.contains("display-only"));
    keys(&mut screen, &[KeyCode::F(5)]);
    assert!(screen.values.is_empty() && screen.revision.is_none());
    assert!(!render(&mut screen, 80, 24).contains("LABSYS"));
    assert_eq!(worker.join().unwrap().len(), 2);
}

#[test]
fn inconsistent_responses_and_offline_screen_cannot_enable_edits() {
    let mut input = loaded("ISO", "1", "*YES");
    input.tables[0].rows[0][4] = Some("3".into());
    assert!(decode(&input.tables).is_err());
    let mut screen = WrkSysVal::new();
    screen.begin_change();
    assert!(matches!(screen.action, Action::Browse));
    assert!(screen.change_args("FULL").is_none());
    assert_eq!(screen.values[0].name, "QMODE");
    assert_eq!(
        screen.values[0].value,
        crate::widgets::status_bar::current_mode().label()
    );
}
