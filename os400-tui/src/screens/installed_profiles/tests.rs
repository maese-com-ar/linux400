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

fn operators(state: &str) -> Response {
    let mut result = listing();
    result.tables[0].rows.push(
        ["SALES1", "1111", state, "LOCAL", "SALES"]
            .map(|s| Some(s.into()))
            .into(),
    );
    result
}

#[test]
fn password_form_binds_existing_uid_masks_both_entries_and_never_reaches_history() {
    for (width, height) in [(80, 24), (132, 27)] {
        let (_root, context, requests) = server(vec![operators("ENABLED")]);
        let mut screen = InstalledProfiles::new(context);
        screen.handle_key(KeyCode::Down.into());
        screen.handle_key(KeyCode::F(7).into());
        type_value(&mut screen, "LocalSecret123");
        screen.handle_key(KeyCode::Tab.into());
        type_value(&mut screen, "LocalSecret123");
        screen.handle_key(KeyCode::Tab.into());
        screen.handle_key(KeyCode::Enter.into());
        let view = text(&mut screen, width, height);
        for expected in [
            "Change Local Password",
            "F10=Change password",
            "SALES1",
            "1111",
        ] {
            assert!(view.contains(expected), "{expected}");
        }
        assert!(!view.contains("LocalSecret"));
        screen.handle_key(KeyCode::F(12).into());
        assert!(screen.form.is_none());
        assert_eq!(requests.join().unwrap().len(), 1);
    }
}

#[test]
fn retire_requires_disabled_profile_and_explicit_confirmation_for_the_listed_uid() {
    let mut outcome = status("CPF0000", "Retired. UID preserved.");
    outcome.session = listing().session;
    let (_root, context, requests) = server(vec![
        operators("ENABLED"),
        operators("DISABLED"),
        outcome,
        operators("RETIRED"),
    ]);
    let mut page = InstalledProfiles::new(context);
    page.handle_key(KeyCode::F(8).into());
    assert!(page.confirm.is_none());
    page.handle_key(KeyCode::Down.into());
    page.handle_key(KeyCode::F(9).into());
    assert!(page.confirm.is_none());
    page.handle_key(KeyCode::F(8).into());
    assert!(text(&mut page, 80, 24).contains("Disable sign-on"));
    page.handle_key(KeyCode::F(12).into());
    page.handle_key(KeyCode::F(5).into());
    page.handle_key(KeyCode::F(9).into());
    page.handle_key(KeyCode::Enter.into());
    assert!(text(&mut page, 80, 24).contains("UID remains reserved."));
    page.handle_key(KeyCode::F(10).into());
    assert!(text(&mut page, 80, 24).contains("RETIRED"));
    page.handle_key(KeyCode::F(8).into());
    assert!(page.confirm.is_none());
    let requests = requests.join().unwrap();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[2].command, "DLTUSRPRF");
    assert_eq!(
        requests[2].arguments,
        ["USRPRF(SALES1)", "UID(1111)", "CONFIRM(*YES)"]
    );
}

#[test]
fn unknown_operator_fields_duplicate_names_or_uids_block_changes() {
    for (name, uid, state) in [
        ("SALES1", "1112", "ENABLED"),
        ("SALES2", "1111", "ENABLED"),
        ("SALES2", "01112", "ENABLED"),
        ("NEW", "1112", "ADMIN"),
    ] {
        let mut input = operators("ENABLED");
        input.tables[0].rows.push(
            [name, uid, state, "LOCAL", "*NONE"]
                .map(|s| Some(s.into()))
                .into(),
        );
        let (_root, context, requests) = server(vec![input]);
        let mut page = InstalledProfiles::new(context);
        page.handle_key(KeyCode::F(6).into());
        assert!(page.form.is_none() && page.job.is_none() && page.rows.is_empty());
        assert_eq!(requests.join().unwrap().len(), 1);
    }
}

fn powers(state: &str, roles: &str) -> Response {
    let mut reply = operators(state);
    reply.tables[0].rows.remove(0);
    let mut row = ["*NONE", "*NO", "3", "", "", "", ""].map(String::from);
    if roles != "*NONE" {
        row[0] = roles.into();
        if state == "ENABLED" {
            row[1] = "*YES".into();
        }
        row[3] = "2".into();
        row[4] = "QSECOFR".into();
        row[5] = "a".repeat(32);
        row[6] = "12345".into();
    }
    reply.tables.push(ResultTable {
        columns: [
            "SPCAUT", "ACTIVE", "REVISION", "CHANGE", "ACTOR", "JOB", "TIME",
        ]
        .map(String::from)
        .into(),
        rows: vec![row.map(Some).into()],
    });
    reply
}

#[test]
fn special_authorities_display_current_and_reviewed_selection_in_both_sizes() {
    let mut ok = status("CPF0000", "Operator authorities updated.");
    ok.session = listing().session;
    let (_root, context, requests) = server(vec![
        operators("ENABLED"),
        powers("ENABLED", "*AUDIT"),
        ok,
        operators("ENABLED"),
    ]);
    let mut page = InstalledProfiles::new(context);
    page.handle_key(KeyCode::F(11).into());
    assert!(page.authorities.is_none());
    page.handle_key(KeyCode::Down.into());
    page.handle_key(KeyCode::F(11).into());
    for (w, h) in [(80, 24), (132, 27)] {
        let screen = text(&mut page, w, h);
        for needle in [
            "Special Authorities",
            "SALES1",
            "Revision 3",
            "*AUDIT",
            "*SAVSYS",
            "F12=Cancel",
        ] {
            assert!(screen.contains(needle), "{needle}");
        }
    }
    for key in [
        KeyCode::Down,
        KeyCode::Char(' '),
        KeyCode::F(10),
        KeyCode::Enter,
    ] {
        page.handle_key(key.into());
    }
    assert!(text(&mut page, 80, 24).contains("Confirm Operator Authorities"));
    page.handle_key(KeyCode::F(10).into());
    assert!(text(&mut page, 132, 27).contains("Operator authorities updated."));
    let commands = requests.join().unwrap();
    assert_eq!(commands[1].command, "DSPUSRPRF");
    assert_eq!(commands[2].command, "CHGUSRPRF");
    assert_eq!(
        commands[2].arguments,
        [
            "USRPRF(SALES1)",
            "UID(1111)",
            "SPCAUT(*AUDIT *JOBCTL)",
            "REVISION(3)",
            "CONFIRM(*YES)"
        ]
    );
}

#[test]
fn unknown_grants_changed_job_or_identity_and_cancel_issue_no_change() {
    let mut job = powers("ENABLED", "*NONE");
    job.session.as_mut().unwrap().job_id = "0".repeat(32);
    let mut id = powers("ENABLED", "*NONE");
    id.tables[0].rows[0][1] = Some("1112".into());
    for response in [
        job,
        id,
        powers("ENABLED", "*ALLOBJ"),
        powers("ENABLED", "*AUDIT *AUDIT"),
        powers("DISABLED", "*NONE"),
    ] {
        let (_root, ctx, requests) = server(vec![operators("ENABLED"), response]);
        let mut page = InstalledProfiles::new(ctx);
        page.handle_key(KeyCode::Down.into());
        page.handle_key(KeyCode::F(11).into());
        assert!(page.authorities.is_none());
        assert_eq!(requests.join().unwrap().len(), 2);
    }
    let (_root, ctx, requests) =
        server(vec![operators("DISABLED"), powers("DISABLED", "*SERVICE")]);
    let mut page = InstalledProfiles::new(ctx);
    for key in [
        KeyCode::Down,
        KeyCode::F(11),
        KeyCode::Char(' '),
        KeyCode::Enter,
    ] {
        page.handle_key(key.into());
    }
    assert!(text(&mut page, 80, 24).contains("No changes to review."));
    page.handle_key(KeyCode::F(8).into());
    page.handle_key(KeyCode::Enter.into());
    assert!(text(&mut page, 80, 24).contains("F10=Apply"));
    page.handle_key(KeyCode::F(12).into());
    assert!(page.authorities.is_none());
    assert_eq!(requests.join().unwrap().len(), 2);
}
