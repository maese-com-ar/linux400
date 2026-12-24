use super::*;
use crate::screens::job_test_support::{server, status};
use l400::service::{Response, ResultTable, SessionInfo};
use ratatui::{Terminal, backend::TestBackend};

fn listing() -> Response {
    let mut result = status(
        "CPF0000",
        "Profile    UID    Status    Access     Group\nQSECOFR    0      ADMIN     CONSOLE    *NONE",
    );
    result.session = Some(SessionInfo {
        uid: 0,
        profile: "QSECOFR".into(),
        job_id: "0123456789abcdef".repeat(2),
        library_list: vec![],
        current_library: "QGPL".into(),
    });
    result.tables = vec![ResultTable {
        columns: ["PROFILE", "UID", "STATUS", "ACCESS", "GROUP"]
            .map(String::from)
            .into(),
        rows: vec![
            ["QSECOFR", "0", "ADMIN", "CONSOLE", "*NONE"]
                .map(|s| Some(s.into()))
                .into(),
        ],
    }];
    result
}

fn text(page: &mut InstalledProfiles, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| page.render(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}

fn type_value(page: &mut InstalledProfiles, value: &str) {
    for c in value.chars() {
        page.handle_key(KeyCode::Char(c).into());
    }
}

#[test]
fn local_password_never_reaches_the_screen_command_history_or_a_cancelled_request() {
    let (_root, context, requests) = server(vec![listing()]);
    let mut screen = InstalledProfiles::new(context);
    assert!(text(&mut screen, 80, 24).contains("F6=Create"));
    screen.handle_key(KeyCode::F(6).into());
    for input in ["alpha", "sales", "Private123456"] {
        type_value(&mut screen, input);
        screen.handle_key(KeyCode::Tab.into());
    }
    type_value(&mut screen, "Private123456");
    for (w, h) in [(80, 24), (132, 27)] {
        let value = text(&mut screen, w, h);
        assert!(value.contains("********") && !value.contains("Private"));
    }
    screen.handle_key(KeyCode::Enter.into());
    let review = text(&mut screen, 80, 24);
    assert!(
        review.contains("F10=Create") && !review.contains("Private") && review.contains("SALES")
    );
    screen.handle_key(KeyCode::F(12).into());
    assert!(screen.form.is_none());
    assert!(text(&mut screen, 80, 24).contains("Enrollment cancelled."));
    let commands = requests.join().unwrap();
    assert_eq!(commands.len(), 1);
    assert!(commands[0].arguments.is_empty());
    assert_eq!(commands[0].command, "WRKUSRPRF");
}

#[test]
fn mismatch_clears_both_password_fields_and_bad_input_is_rejected() {
    let mut form = Form {
        name: "ALPHA".into(),
        index: 2,
        ..Default::default()
    };
    for c in "LocalPassword12".chars() {
        form.edit(KeyCode::Char(c));
    }
    assert!(form.review().is_err());
    assert!(!form.review && form.passwords.iter().all(|p| p.used == 0));
    assert_eq!(form.index, 2);
    for _ in 0..2 {
        for c in "a bCd1234567890".chars() {
            form.edit(KeyCode::Char(c));
        }
        form.edit(KeyCode::Tab);
    }
    assert!(form.review().is_err());
    assert_eq!(form.index, 2);
    for input in ["LocalPassword12", "LocalPassword12"] {
        for c in input.chars() {
            form.edit(KeyCode::Char(c));
        }
        form.edit(KeyCode::Tab);
    }
    form.review().unwrap();
}

#[test]
fn refresh_denial_removes_names_and_creation_option() {
    let (_root, context, requests) = server(vec![listing(), status("CPF0001", "denied")]);
    let mut screen = InstalledProfiles::new(context);
    assert!(!screen.rows.is_empty());
    screen.handle_key(KeyCode::F(5).into());
    screen.handle_key(KeyCode::F(6).into());
    assert!(screen.rows.is_empty() && screen.form.is_none() && screen.job.is_none());
    assert!(!text(&mut screen, 80, 24).contains("F6=Create"));
    assert_eq!(requests.join().unwrap().len(), 2);
}
