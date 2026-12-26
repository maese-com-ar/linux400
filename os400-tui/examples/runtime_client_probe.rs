//! Integration probe run by test_runtime_database.py against the real service.
#[path = "runtime_client_probe/interactive.rs"]
mod interactive;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use l400::scheduler::JobState;
use os400_tui::SessionContext;
use os400_tui::screens::{
    Screen, ScreenId, cmd_line::CommandLine, dsp_pfm::DspPfm, object_authority::ObjectAuthority,
    object_browser::ObjectBrowser, object_detail::ObjectDetail, str_seu::StrSeu, str_sql::StrSql,
    submit_job::SubmitJob, wrk_lib::WrkLib, wrk_mbr_pdm::WrkMbrPdm,
};
use os400_tui::screens::{work_mgmt::WorkManagement, wrk_job::WrkJob};
use ratatui::{Terminal, backend::TestBackend};

fn durable_job(session: &SessionContext, number: u64) -> l400::service::JobView {
    let response = session
        .execute_runtime("WRKJOB", &[format!("JOB({number})")])
        .unwrap();
    let mut jobs = l400::service::JobView::decode(&response).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].number, number);
    jobs.remove(0)
}
fn job_controls(session: &SessionContext, number: u64) {
    let response = session
        .execute_runtime("WRKUSRJOB", &["USER(*ALL)".into()])
        .unwrap();
    let jobs = l400::service::JobView::decode(&response).unwrap();
    let index = jobs.iter().position(|job| job.number == number).unwrap();
    let mut screen = WorkManagement::with_session(session.clone());
    for _ in 0..index {
        key(&mut screen, KeyCode::Down);
    }
    key(&mut screen, KeyCode::Char('3'));
    key(&mut screen, KeyCode::Enter);
    assert_eq!(durable_job(session, number).state, JobState::Held);
    key(&mut screen, KeyCode::Char('6'));
    key(&mut screen, KeyCode::Enter);
    assert_eq!(durable_job(session, number).state, JobState::Queued);
    key(&mut screen, KeyCode::Char('4'));
    key(&mut screen, KeyCode::Enter);
    assert!(rendered(&mut screen).contains("Confirm"));
    key(&mut screen, KeyCode::F(12));
    assert_eq!(durable_job(session, number).state, JobState::Queued);
    key(&mut screen, KeyCode::Char('8'));
    let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));
    assert_eq!(result.data, Some(number.to_string()));
    let mut detail = WrkJob::with_session(number, session.clone());
    assert!(rendered(&mut detail).contains(&format!("Number     : {number}")));
    let spec = std::ffi::CString::new(format!("JOB({number})")).unwrap();
    l400::ffi_commands::l400_wrkjob(spec.as_ptr());
    assert_eq!(l400::ffi::l400_last_cpf_code(), 0);
    // Removing configuration must not change an already bound process session.
    unsafe {
        std::env::remove_var("L400_RUNTIME_SOCKET");
    }
    assert!(l400::ffi::l400_runtime_configured());
    l400::ffi_commands::l400_hldjob(spec.as_ptr());
    assert_eq!(l400::ffi::l400_last_cpf_code(), 0);
    assert_eq!(durable_job(session, number).state, JobState::Held);
    l400::ffi_commands::l400_rlsjob(spec.as_ptr());
    assert_eq!(l400::ffi::l400_last_cpf_code(), 0);
    assert_eq!(durable_job(session, number).state, JobState::Queued);
    let unknown = std::ffi::CString::new("JOB(90000000)").unwrap();
    l400::ffi_commands::l400_hldjob(unknown.as_ptr());
    assert_eq!(l400::ffi::l400_last_cpf_code(), 1);
    l400::ffi_commands::l400_endjob(spec.as_ptr());
    assert_eq!(l400::ffi::l400_last_cpf_code(), 6);
    assert_eq!(durable_job(session, number).state, JobState::Queued);
    println!(
        "{}",
        serde_json::json!({"checks":["TUI holds and releases pending durable job", "TUI cancelled confirmation preserves pending job", "TUI details use durable number", "FFI bound session survives removed configuration", "FFI unknown number fails through service", "FFI requires explicit end confirmation"]})
    );
}

fn key(screen: &mut dyn Screen, code: KeyCode) {
    screen.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}
fn type_command(screen: &mut dyn Screen, source: &str) {
    for ch in source.chars() {
        key(screen, KeyCode::Char(ch));
    }
    key(screen, KeyCode::Enter);
}
fn rendered(screen: &mut dyn Screen) -> String {
    let mut terminal = Terminal::new(TestBackend::new(132, 32)).unwrap();
    terminal.draw(|frame| screen.render(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}
fn capture_interrupted_job(session: &SessionContext, number: u64) -> serde_json::Value {
    let job = durable_job(session, number);
    assert_eq!(job.state, JobState::Interrupted);
    let mut entry = CommandLine::with_command(
        session.clone(),
        Some(&format!("WRKJOB JOB({number})")),
        false,
    );
    let requested = entry.activate();
    assert_eq!(requested.next, Some(ScreenId::WrkJob));
    assert_eq!(requested.data, Some(number.to_string()));
    let mut detail = WrkJob::with_session(number, session.clone());
    key(&mut detail, KeyCode::F(11));
    key(&mut detail, KeyCode::F(11));
    let mut captures = Vec::new();
    for (width, height) in [(80, 24), (132, 27)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut pages = vec![];
        for keycode in [KeyCode::Home, KeyCode::End] {
            key(&mut detail, keycode);
            terminal
                .draw(|frame| {
                    // Leave the same bottom status row as the interactive app.
                    let mut area = frame.area();
                    area.height -= 1;
                    os400_tui::screens::with_screen_area_override(area, || detail.render(frame));
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            let lines = (0..height - 1)
                .map(|y| {
                    (0..width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>();
            pages.push(lines);
        }
        captures.push(serde_json::json!({"width":width, "height":height, "pages":pages}));
    }
    serde_json::json!({"number":number, "uid":job.uid, "pid":job.process_id, "result":job.result,
                       "help":detail.contextual_help(), "captures":captures})
}

fn operator_menu(session: &SessionContext) {
    use os400_tui::screens::{main_menu::MainMenu, message_queue::MessageQueue};
    let command = |line: &str| {
        let args = l400::cl::tokenize(line).unwrap();
        session.execute_runtime(&args[0], &args[1..]).unwrap()
    };
    let pending = "DSPMSG MSGQ(QSYS/QSYSOPR) MSGTYPE(*INQ) STATUS(*PENDING)";
    for (w, h) in [(80, 24), (132, 27)] {
        let mut menu = MainMenu::command_menu("OPERATOR", session.clone());
        command(&format!(
            "SNDPGMMSG TOMSGQ(QSYS/QSYSOPR) MSGTYPE(*INQ) KEY(ui-{w}) MSG('Review-{w}')"
        ));
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|frame| menu.render(frame)).unwrap();
        let text = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        for item in [
            "System Operator Tasks",
            "Work with pending inquiries",
            "Display operator events",
        ] {
            assert!(text.contains(item), "{text}");
        }
        key(&mut menu, KeyCode::Char('1'));
        let target = menu.handle_key(KeyCode::Enter.into());
        assert_eq!(target.next, Some(ScreenId::MessageQueue));
        assert_eq!(target.data.as_deref(), Some(pending));
        let mut queue = MessageQueue::new(target.data.as_deref(), session.clone());
        term.draw(|frame| queue.render(frame)).unwrap();
        let text = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect::<String>();
        assert!(
            text.contains("QSYS/QSYSOPR") && text.contains(&format!("Review-{w}")),
            "{text}"
        );
        key(&mut queue, KeyCode::Char('6'));
        key(&mut queue, KeyCode::Enter);
        for ch in "PROCEED".chars() {
            key(&mut queue, KeyCode::Char(ch));
        }
        key(&mut queue, KeyCode::Enter);
        assert_eq!(command(pending).tables[0].rows.len(), 1);
        key(&mut queue, KeyCode::Enter);
        let all = command("DSPMSG MSGQ(QSYS/QSYSOPR) MSGTYPE(*INQ)");
        let table = &all.tables[0];
        let cell = |column: &str| table.columns.iter().position(|n| n == column).unwrap();
        assert!(
            table.rows.iter().any(|row| row[cell("TEXT")].as_deref()
                == Some(&format!("Review-{w}"))
                && row[cell("REPLY")].as_deref() == Some("PROCEED")),
            "{table:?}"
        );
        assert!(command(pending).tables[0].rows.is_empty());
        let answered = command("DSPMSG MSGQ(QSYS/QSYSOPR) STATUS(*ANSWERED) ATTENDED(*NO)");
        assert_eq!(answered.tables[0].rows.len(), if w == 80 { 1 } else { 2 });
    }
    println!("PASS TUI operator inquiries");
}

fn backup_menu(session: &SessionContext) {
    use os400_tui::screens::{main_menu::MainMenu, save_files::SaveFiles};
    let command = |line: &str| {
        let args = l400::cl::tokenize(line).unwrap();
        session.execute_runtime(&args[0], &args[1..]).unwrap()
    };
    command("CRTLIB LIB(UISAVE)");
    command("CRTDTAARA DTAARA(UISAVE/PROBE) TYPE(*CHAR) LEN(5) VALUE(IDEAL)");
    let saved = command("SAVOBJ OBJ(UISAVE/PROBE) OBJTYPE(*DTAARA) SAVF(A000UITEST)");
    let digest = saved.tables[0].rows[0][4].clone().unwrap();
    for (w, h) in [(80, 24), (132, 27)] {
        let mut menu = MainMenu::command_menu("BACKUP", session.clone());
        key(&mut menu, KeyCode::Char('1'));
        assert_eq!(
            menu.handle_key(KeyCode::Enter.into()).next,
            Some(ScreenId::SaveFiles)
        );
        let mut screen = SaveFiles::new(session.clone());
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|frame| screen.render(frame)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        for label in ["WRKSAVF", "A000UITEST", "UNCHECKED", "Modified UTC"] {
            assert!(text.contains(label), "{label} {text}");
        }
        assert!(!text.contains(&digest));
        for (opt, name) in [('5', "DSPSAVF"), ('6', "RSTOBJ"), ('7', "RSTLIB")] {
            key(&mut screen, KeyCode::Char(opt));
            let result = screen.handle_key(KeyCode::Enter.into());
            assert_eq!(result.next, Some(ScreenId::CommandPrompt));
            assert_eq!(
                result.data.as_deref(),
                Some(format!("{name} SAVF(A000UITEST)").as_str())
            );
            let mut prompt =
                CommandLine::with_command(session.clone(), result.data.as_deref(), true);
            key(&mut prompt, KeyCode::F(11));
            terminal.draw(|frame| prompt.render(frame)).unwrap();
            let prompt_text: String = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(
                prompt_text.contains("A000UITEST") && prompt_text.contains("SHA256"),
                "{prompt_text}"
            );
            assert!(!prompt_text.contains(&digest));
            key(&mut prompt, KeyCode::F(12));
        }
    }
    command(&format!("DSPSAVF SAVF(A000UITEST) SHA256({digest})"));
    assert_eq!(command("RTVDTAARA DTAARA(UISAVE/PROBE)").message, "IDEAL");
    println!("PASS TUI save inventory");
}

fn menus(session: &SessionContext, profile: &str) {
    use os400_tui::screens::main_menu::MainMenu;
    let command = |line: &str| {
        let args = l400::cl::tokenize(line).unwrap();
        session.execute_runtime(&args[0], &args[1..]).unwrap()
    };
    let create = r#"CRTMNU MENU(QGPL/TUIMENU) TEXT('Operator tools') OPTIONS('[{"number":3,"label":"Work with jobs","command":"WRKACTJOB"},{"number":5,"label":"Review selected order","command":"CALL PGM(QGPL/ORDER)"},{"number":7,"label":"Browse commands","command":"GO MENU(CMDOBJ)"},{"number":8,"label":"Sales libraries","command":"WRKLIB LIB(SALES*)"},{"number":9,"label":"Order members","command":"WRKMBRPDM FILE(QGPL/DEVSRC) MBR(ORD*)"}]')"#;
    let change = |name: &str| {
        format!(
            "CHGUSRPRF USRPRF(*CURRENT) UID({}) INLMNU({name}) CONFIRM(*YES)",
            l400::identity::current_uid()
        )
    };
    command(create);
    command(&change("QGPL/TUIMENU"));
    session.sign_off();
    session.sign_on(profile).unwrap();
    let initial = session.snapshot().initial_menu.unwrap();
    assert_eq!(initial, "*INL");
    for (w, h) in [(80, 24), (132, 27)] {
        let mut screen = MainMenu::command_menu(&initial, session.clone());
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|frame| screen.render(frame)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        for value in [
            "Operator tools",
            "Work with jobs",
            "Review selected order",
            "90. Sign off",
        ] {
            assert!(text.contains(value), "{value}: {text}");
        }
        for (keycode, expected, action) in [
            ('3', ScreenId::WorkManagement, None),
            ('5', ScreenId::CommandPrompt, Some("CALL PGM(QGPL/ORDER)")),
            ('7', ScreenId::CommandMenu, Some("CMDOBJ")),
            ('8', ScreenId::WrkLib, Some("SALES*")),
            ('9', ScreenId::WrkMbrPdm, Some("QGPL/DEVSRC/ORD*")),
            ('5', ScreenId::CommandPrompt, Some("CALL PGM(QGPL/ORDER)")),
        ] {
            key(&mut screen, KeyCode::Char(keycode));
            let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));
            assert_eq!(result.next, Some(expected));
            assert_eq!(result.data.as_deref(), action);
        }
        key(&mut screen, KeyCode::Char('5'));
        let result = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
        assert_eq!(result.next, Some(ScreenId::CommandPrompt));
        command("DLTOBJ OBJ(QGPL/TUIMENU) OBJTYPE(*MENU) CONFIRM(*YES)");
        command(create);
        let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert!(result.next.is_none());
        assert!(session.snapshot().last_message.unwrap().contains("CPF9802"));
        command(&change("QGPL/TUIMENU"));
    }
    command(&change("MAIN"));
    command("DLTOBJ OBJ(QGPL/TUIMENU) OBJTYPE(*MENU) CONFIRM(*YES)");
    backup_menu(session);
    operator_menu(session);
    session.sign_off();
    println!("PASS TUI menus");
}

fn library_commands(session: &SessionContext) {
    for (width, height) in [(80, 24), (132, 27)] {
        let name = format!("UILIB{width}");
        let lib = format!("LIB({name})");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let show = |screen: &mut dyn Screen, terminal: &mut Terminal<TestBackend>| {
            terminal.draw(|frame| screen.render(frame)).unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };
        let invoke = |source: &str, terminal: &mut Terminal<TestBackend>| {
            let mut form = CommandLine::with_command(session.clone(), Some(source), true);
            key(&mut form, KeyCode::F(10));
            key(&mut form, KeyCode::F(11));
            show(&mut form, terminal);
            key(&mut form, KeyCode::Enter);
            let output = show(&mut form, terminal);
            assert!(output.contains("CPF0000"), "{source}: {output}");
        };
        invoke(&format!("CRTLIB {lib} TEXT('Test library')"), &mut terminal);
        let obtain = || {
            let rows = session
                .catalog_objects("WRKLIB", std::slice::from_ref(&lib))
                .unwrap();
            assert_eq!(rows.len(), 1);
            rows[0]["ID"].clone()
        };
        let original = obtain();
        let mut screen = WrkLib::new(session.clone());
        key(&mut screen, KeyCode::F(17));
        type_command(&mut screen, &name);
        type_command(&mut screen, "4");
        key(&mut screen, KeyCode::Enter);
        let dialog = show(&mut screen, &mut terminal);
        assert!(
            dialog.contains("F10=Confirm") && dialog.contains(&name),
            "{dialog}"
        );
        key(&mut screen, KeyCode::F(12));
        assert_eq!(obtain(), original);
        type_command(&mut screen, "4");
        session
            .execute_runtime(
                "DLTLIB",
                &[
                    lib.clone(),
                    format!("OBJID({original})"),
                    "CONFIRM(*YES)".into(),
                ],
            )
            .unwrap();
        session
            .execute_runtime("CRTLIB", std::slice::from_ref(&lib))
            .unwrap();
        let replacement = obtain();
        assert_ne!(replacement, original);
        key(&mut screen, KeyCode::F(10));
        assert_eq!(obtain(), replacement);
        key(&mut screen, KeyCode::F(5));
        type_command(&mut screen, "4");
        key(&mut screen, KeyCode::F(10));
        assert!(
            session
                .catalog_objects("WRKLIB", &[])
                .unwrap()
                .iter()
                .all(|row| row["NAME"] != name)
        );

        let source = format!("QTEMP/QSRC{width}");
        let selected = format!("FILE({source})");
        session
            .execute_runtime("CRTSRCPF", std::slice::from_ref(&selected))
            .unwrap();
        session
            .execute_runtime(
                "ADDPFM",
                &[selected, "MBR(HELLO)".into(), "SRCTYPE(CLP)".into()],
            )
            .unwrap();
        let mut form = CommandLine::with_command(session.clone(), Some("STRPDM LIB(QTEMP)"), true);
        let route = form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(route.next, Some(ScreenId::PdmBrowser));
        let mut pdm =
            os400_tui::screens::pdm_browser::PdmBrowser::with_library(session.clone(), route.data);
        let frame = show(&mut pdm, &mut terminal);
        assert!(frame.contains(&format!("QSRC{width}")), "{frame}");
        let edit_line = format!("STRSEU FILE({source}) MBR(HELLO)");
        let mut form = CommandLine::with_command(session.clone(), Some(&edit_line), true);
        let route = form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(route.next, Some(ScreenId::StrSeu));
        assert_eq!(route.data, Some(format!("{source}/HELLO")));
        assert!(
            session
                .source_document(&source, "HELLO", None)
                .unwrap()
                .content
                .is_empty()
        );
        let power = "PWRDWNSYS OPTION(*RESTART) CONFIRM(*YES)";
        let mut form = CommandLine::with_command(session.clone(), Some(power), true);
        let route = form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(route.next, Some(ScreenId::PowerDown));
        let mut screen = os400_tui::screens::power_down::PowerDownSystem::with_option(
            session.clone(),
            "*RESTART".to_string(),
            "*YES".to_string(),
        );
        let review = show(&mut screen, &mut terminal);
        assert!(
            review.contains("Confirm restart of Waimanu Linux?"),
            "{review}"
        );
        assert_eq!(
            screen.handle_key(KeyEvent::from(KeyCode::F(12))).next,
            Some(ScreenId::Back)
        );
        let file = format!("FILE(QGPL/UIFILE{width})");
        invoke(
            &format!("CRTPF {file} FIELDS(ID:INT,NAME:CHAR:32) KEY(ID) UNIQUE(*YES)"),
            &mut terminal,
        );
        invoke(
            &format!(r#"WRTPFM {file} VALUES('{{"ID":"42","NAME":"Example"}}')"#),
            &mut terminal,
        );
        invoke(
            &format!("CHKOBJAUT OBJ(QGPL/UIFILE{width}) OBJTYPE(*FILE)"),
            &mut terminal,
        );
        // A same-name QTEMP file would be selected if the screen dropped LIB.
        invoke(
            &format!("CRTPF FILE(QTEMP/UIFILE{width}) FIELDS(ID:INT,NAME:CHAR:32)"),
            &mut terminal,
        );
        let query = format!("DSPPFM FILE(UIFILE{width}) LIB(QGPL) MBR(*FIRST) LOCK(*UPDATE)");
        let mut form = CommandLine::with_command(session.clone(), Some(&query), true);
        let route = form.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(route.next, Some(ScreenId::DspPfm));
        let mut view = DspPfm::new(route.data.as_deref(), session.clone());
        let blocked = show(&mut view, &mut terminal);
        assert!(
            blocked.contains("commitment control") && !blocked.contains("Example"),
            "{blocked}"
        );
        invoke("STRCMTCTL", &mut terminal);
        key(&mut view, KeyCode::F(5));
        let locked = show(&mut view, &mut terminal);
        assert!(
            locked.contains("Example") && locked.contains("LOCK(*UPDATE)"),
            "{locked}"
        );
        key(&mut view, KeyCode::Char('2'));
        for _ in 0..128 {
            key(&mut view, KeyCode::Backspace);
        }
        type_command(&mut view, r#"{"ID":"42","NAME":"Reviewed"}"#);
        let changed = show(&mut view, &mut terminal);
        assert!(changed.contains("Reviewed"), "{changed}");
        assert_eq!(
            session
                .catalog_objects("DSPPFM", std::slice::from_ref(&file))
                .unwrap()[0]["NAME"],
            "Reviewed"
        );
        invoke("ROLLBACK", &mut terminal);
        key(&mut view, KeyCode::F(5));
        let ended = show(&mut view, &mut terminal);
        assert!(
            ended.contains("commitment control") && !ended.contains("Reviewed"),
            "{ended}"
        );
        let mut current = DspPfm::new(Some(&format!("DSPPFM {file}")), session.clone());
        let observed = show(&mut current, &mut terminal);
        assert!(
            observed.contains("Example") && !observed.contains("*REVISION"),
            "{observed}"
        );
        key(&mut current, KeyCode::Char('2'));
        let writer = SessionContext::with_runtime(
            u64::from(std::process::id()) + 1,
            std::env::args().nth(1).unwrap().into(),
        );
        let update = |value: &str| {
            writer
                .execute_runtime(
                    "WRTPFM",
                    &[
                        file.clone(),
                        "RRN(1)".into(),
                        format!(r#"VALUES('{{"NAME":"{value}"}}')"#),
                    ],
                )
                .unwrap();
        };
        update("Concurrent");
        for _ in 0..128 {
            key(&mut current, KeyCode::Backspace);
        }
        type_command(&mut current, r#"{"ID":"42","NAME":"Stale"}"#);
        let conflict = show(&mut current, &mut terminal);
        assert!(conflict.contains("02000"), "{conflict}");
        key(&mut current, KeyCode::F(5));
        let refreshed = show(&mut current, &mut terminal);
        assert!(
            refreshed.contains("Concurrent") && !refreshed.contains("Stale"),
            "{refreshed}"
        );
        update("Example");
        writer.sign_off();
        invoke("STRCMTCTL", &mut terminal);
        invoke(
            &format!("RUNSQL SQL('DELETE FROM qgpl.uifile{width} WHERE id=42')"),
            &mut terminal,
        );
        invoke("ROLLBACK", &mut terminal);
        invoke("STRCMTCTL", &mut terminal);
        invoke("RUNSQL SQL('SELECT 1')", &mut terminal);
        invoke("COMMIT", &mut terminal);
        invoke(
            &format!("STRSQL SELECT name FROM qgpl.uifile{width} WHERE id=42"),
            &mut terminal,
        );
        assert_eq!(
            session
                .catalog_objects("DSPPFM", std::slice::from_ref(&file))
                .unwrap()[0]["NAME"],
            "Example"
        );
    }
    println!("PASS TUI reviewed library deletion and prompt dispatch");
}

fn journal_review(session: &SessionContext) {
    use os400_tui::screens::journal_receivers::Receivers;
    let run = |command: &str, args: &[&str]| {
        let response = session
            .execute_runtime(
                command,
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
            .unwrap();
        assert!(response.succeeded(), "{command} {}", response.message);
        response.message
    };
    let file = "FILE(QGPL/CTRLTIME)";
    run("CRTPF", &[file]);
    for record in ["FIRST", "SECOND"] {
        run(
            "WRTPFM",
            &[
                file,
                &format!(r#"VALUES('{{"KEY":"{record}","DATA":"VALUE"}}')"#),
            ],
        );
    }
    run("L400JRNRCV", &[file, "OP(CREATE)", "RCV(CLOSE)"]);
    for (width, height) in [(80, 24), (132, 27)] {
        let render = |screen: &mut dyn Screen| {
            let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
            term.draw(|frame| screen.render(frame)).unwrap();
            term.backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };
        let mut form =
            CommandLine::with_command(session.clone(), Some("L400JRNRCV OP(LIST)"), true);
        assert!(render(&mut form).contains("(L400JRNRCV)"));
        for c in "QGPL/CTRLTIME".chars() {
            key(&mut form, KeyCode::Char(c));
        }
        let route = form.handle_key(KeyCode::Enter.into());
        assert_eq!(
            route.next,
            Some(ScreenId::JournalReceivers),
            "{}",
            render(&mut form)
        );
        let mut list = Receivers::new(session.clone(), &route.data.unwrap());
        list.activate();
        let output = render(&mut list);
        assert!(
            output.contains("CLOSE") && output.contains("5=View commit times"),
            "{output}"
        );
        key(&mut list, KeyCode::Char('5'));
        let response = list.handle_key(KeyCode::Enter.into());
        assert_eq!(response.next, Some(ScreenId::JournalReceivers));
        let mut times = Receivers::new(session.clone(), &response.data.unwrap());
        times.activate();
        let text = render(&mut times);
        assert!(
            text.contains("Commit UTC") && !text.contains("FIRST"),
            "{text}"
        );
        key(&mut times, KeyCode::Char('6'));
        let route = times.handle_key(KeyCode::Enter.into());
        assert_eq!(
            route.next,
            Some(ScreenId::JournalRecovery),
            "{}",
            render(&mut times)
        );
        let command = route.data.unwrap();
        assert!(command.contains("ATUTC(") && !command.contains("CONFIRM("));
        let mut recover = CommandLine::journal_recovery(session.clone(), &command);
        let text = render(&mut recover);
        assert!(
            text.contains("CLOSE") && text.contains("Commit cutoff (UTC)"),
            "{text}"
        );
        let destination = format!("QTEMP/CUT{width}");
        for c in destination.chars() {
            key(&mut recover, KeyCode::Char(c));
        }
        key(&mut recover, KeyCode::F(12));
        let target = format!("FILE({destination})");
        let absent = session
            .execute_runtime("DSPPFM", std::slice::from_ref(&target))
            .unwrap_err();
        assert!(
            absent.contains("SQLSTATE 42P01") && absent.contains("File not found"),
            "{absent}"
        );
        let mut recover = CommandLine::journal_recovery(session.clone(), &command);
        for c in destination.chars() {
            key(&mut recover, KeyCode::Char(c));
        }
        key(&mut recover, KeyCode::Enter);
        let warning = render(&mut recover);
        assert!(
            warning.contains("CPF0001") && warning.contains("CONFIRM"),
            "{warning}"
        );
        for c in "*YES".chars() {
            key(&mut recover, KeyCode::Char(c));
        }
        key(&mut recover, KeyCode::Enter);
        let result = render(&mut recover);
        assert!(
            result.contains("CPF0000") && result.contains(&destination),
            "{result}"
        );
        let output = run("DSPPFM", &[&target]);
        assert!(
            output.contains("FIRST") && !output.contains("SECOND"),
            "{output}"
        );
        assert!(run("DSPPFM", &[file]).contains("SECOND"));
    }
    println!("PASS terminal receiver selection and UTC projection");
}

/// Exercise the same prompt, command socket and terminal handoff as the UI.
/// The fixture compiles the distributed free-form invoice member in QGPL.
fn debug_invoice(session: &SessionContext) {
    use l400::display_transport::channel::{DisplayEvent, DisplayInput};
    let job = session
        .execute_runtime("SESSION", &[])
        .unwrap()
        .session
        .unwrap()
        .job_id;
    for (width, height) in [(80, 24), (132, 27)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut draw = |screen: &mut dyn Screen| {
            terminal.draw(|frame| screen.render(frame)).unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
        };
        let mut prompt = CommandLine::with_command(
            session.clone(),
            Some("CALL PGM(QGPL/FREE) PARM(12.50 3) DSPMODE(*CHANNEL) BRKPT(16)"),
            true,
        );
        key(&mut prompt, KeyCode::F(10));
        key(&mut prompt, KeyCode::F(11));
        let screen = draw(&mut prompt);
        assert!(
            screen.contains("BRKPT") && screen.contains("16"),
            "{screen}"
        );
        key(&mut prompt, KeyCode::Enter);
        let arguments = prompt.take_runtime_call().expect("prompted CALL");
        let mut steps = [1, 6, 5, 5].into_iter();
        let response = session.call_runtime_display(&arguments, &mut |frame, help| {
            let f = steps.next().expect("unexpected statement");
            assert_eq!(frame.lines.len(), 24);
            assert!(frame.lines.iter().all(|line| line.len() == 80));
            assert!(frame.lines[1].contains(&job));
            assert_eq!(help.is_some(), f == 6);
            if let Some(h) = help {
                assert!(h.contains("F6 runs one statement"));
            }
            if f == 5 && steps.len() == 0 {
                assert!(frame.lines[3].contains("Breakpoint YES"));
                assert!(
                    frame
                        .lines
                        .iter()
                        .any(|l| l.contains("WORK.NET") && l.contains("37.50"))
                );
            }
            Ok(DisplayInput::Event(DisplayEvent::Function(f)))
        });
        assert_eq!(steps.len(), 0, "{response:?}");
        prompt.finish_runtime_call(response);
        let output = draw(&mut prompt);
        assert!(output.contains("TOTAL=37.50"), "{output}");
        let result = session.call_runtime_display(&arguments, &mut |_, _| {
            Ok(DisplayInput::Event(DisplayEvent::Function(12)))
        });
        assert!(result.unwrap_err().contains("inspection cancelled"));
        assert_eq!(
            session
                .execute_runtime("SESSION", &[])
                .unwrap()
                .session
                .unwrap()
                .job_id,
            job
        );
    }
    session.sign_off();
    println!("PASS TUI native RPG debugger");
}

fn main() {
    let socket = std::env::args().nth(1).expect("runtime socket");
    let session = SessionContext::with_runtime(std::process::id() as u64, socket.into());
    let authenticated = session.execute_runtime("SESSION", &[]).unwrap();
    if std::env::args().nth(2).as_deref() == Some("--interactive-jobs") {
        interactive::review(&session);
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--rpg-debug") {
        debug_invoice(&session);
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--journal-review") {
        journal_review(&session);
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--library-commands") {
        library_commands(&session);
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--menus") {
        menus(&session, &authenticated.session.unwrap().profile);
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--batch-log") {
        let number = std::env::args().nth(3).unwrap().parse().unwrap();
        println!("{}", capture_interrupted_job(&session, number));
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--batch-active") {
        let number = std::env::args().nth(3).unwrap().parse().unwrap();
        let job = durable_job(&session, number);
        assert_eq!(job.state, JobState::Running);
        assert_eq!(job.observation.as_deref(), Some("CURRENT"));
        assert!(job.sample.as_ref().unwrap().virtual_kib > 0);
        let mut detail = WrkJob::with_session(number, session.clone());
        key(&mut detail, KeyCode::F(12));
        let mut lifecycle = vec![];
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let mut pages = vec![];
            for action in [KeyCode::PageUp, KeyCode::PageDown] {
                key(&mut detail, action);
                terminal.draw(|f| detail.render(f)).unwrap();
                pages.push(
                    terminal
                        .backend()
                        .buffer()
                        .content()
                        .iter()
                        .map(|cell| cell.symbol())
                        .collect::<String>(),
                );
            }
            assert!(pages[0].contains("LIFECYCLE DECISION") && pages[0].contains("Retain only"));
            assert!(pages[1].contains("SQL TRANSACTION OUTCOME") && pages[1].contains("unknown"));
            lifecycle.push(serde_json::json!({"width":width,"height":height,"pages":pages}));
        }
        let query = format!(
            "WRKACTJOB SBS(QBATCHSBS) USER(*CURRENT) JOB({}) SEQ(*CPU)",
            job.qualified_name()
        );
        let mut screen = WorkManagement::with_command(Some(&query), session.clone());
        let mut captures = vec![];
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| screen.render(frame)).unwrap();
            let buffer = terminal.backend().buffer();
            let lines = (0..height)
                .map(|y| {
                    (0..width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>();
            let text = lines.join("\n");
            assert!(
                text.contains(&job.name) && text.contains("ACTIVE"),
                "{text}"
            );
            captures.push(serde_json::json!({"width":width,"height":height,"lines":lines}));
        }
        key(&mut screen, KeyCode::F(11));
        let mut detail_captures = vec![];
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|f| screen.render(f)).unwrap();
            let buffer = terminal.backend().buffer();
            let lines = (0..height)
                .map(|y| {
                    (0..width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>();
            let text = lines.join("\n");
            assert!(
                text.contains("CPU ms(process)") && text.contains("RSS KiB(estimate)"),
                "{text}"
            );
            detail_captures.push(serde_json::json!({"width":width,"height":height,"lines":lines}));
        }
        println!(
            "{}",
            serde_json::json!({"number":number,"state":"Running",
            "uid":job.uid,"pid":job.process_id,"cpu_ms":job.sample.as_ref().unwrap().cpu_ms,"rss_kib":job.sample.as_ref().unwrap().rss_kib,"captures":captures,"detail_captures":detail_captures,"lifecycle":lifecycle})
        );
        return;
    }

    if std::env::args().nth(2).as_deref() == Some("--batch-inactive") {
        let number = std::env::args().nth(3).unwrap().parse::<u64>().unwrap();
        let job = durable_job(&session, number);
        assert_eq!(job.state, JobState::Completed);
        assert!(job.sample.is_none());
        let mut screen = WorkManagement::with_command(Some("WRKACTJOB"), session.clone());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| screen.render(f)).unwrap();
        let text = (0..24)
            .map(|y| {
                (0..80)
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!text.contains(&job.name));
        let mut history =
            WorkManagement::with_command(Some("WRKUSRJOB USER(*CURRENT)"), session.clone());
        terminal.draw(|f| history.render(f)).unwrap();
        let text = (0..24)
            .map(|y| {
                (0..80)
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(&job.name));
        println!(
            "{}",
            serde_json::json!({"result":"passed","number":number,"active_absent":true,"history_present":true})
        );
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--job-controls") {
        job_controls(&session, std::env::args().nth(3).unwrap().parse().unwrap());
        return;
    }
    if std::env::args().nth(2).as_deref() == Some("--batch-submit") {
        let program = std::env::args().nth(3).expect("permanent program");
        let mut screen = SubmitJob::new(session.clone());
        for ch in format!("CALL PGM({program})").chars() {
            key(&mut screen, KeyCode::Char(ch));
        }
        let result = screen.handle_key(KeyEvent::from(KeyCode::Enter));
        assert_eq!(result.next, Some(ScreenId::Back));
        let state = session.snapshot();
        let message = state.last_message.as_deref().unwrap();
        assert!(message.starts_with("CPF0000 Job "), "{message}");
        let number: u64 = message.split_whitespace().nth(2).unwrap().parse().unwrap();
        println!(
            "{}",
            serde_json::json!({"number":number,"uid":authenticated.session.unwrap().uid,
            "profile":state.user_profile,"runtime_job_id":state.runtime_job_id})
        );
        return;
    }
    let job = session.snapshot().runtime_job_id.unwrap();
    assert!(session.sign_on("IMPOSTOR").is_err());
    session.sign_on(&l400::identity::current_profile()).unwrap();
    let mut commands = CommandLine::with_session(session.clone());
    type_command(&mut commands, "CRTPF FILE(QTEMP/SCREEN)");
    assert!(rendered(&mut commands).contains("CPF0000"));
    assert!(
        session
            .execute_runtime(
                "CRTDTAARA",
                &[
                    "DTAARA(QTEMP/SCREEN)".into(),
                    "TYPE(*CHAR)".into(),
                    "LEN(8)".into()
                ]
            )
            .is_err()
    );
    session
        .execute_runtime(
            "CRTDTAARA",
            &[
                "DTAARA(QTEMP/AREA)".into(),
                "TYPE(*CHAR)".into(),
                "LEN(8)".into(),
                "VALUE(TEST)".into(),
            ],
        )
        .unwrap();
    assert!(
        session
            .execute_runtime("CRTPF", &["FILE(QTEMP/AREA)".into()])
            .is_err()
    );
    let area = session
        .execute_runtime("RTVDTAARA", &["DTAARA(QTEMP/AREA)".into()])
        .unwrap();
    assert_eq!(area.tables[0].rows[0][4].as_deref(), Some("TEST    "));
    session
        .execute_runtime(
            "DLTOBJ",
            &["OBJ(QTEMP/AREA)".into(), "CONFIRM(*YES)".into()],
        )
        .unwrap();
    println!("PASS authenticated data areas reject shared PostgreSQL namespace collisions");
    key(&mut commands, KeyCode::Enter);
    type_command(
        &mut commands,
        "WRTPFM FILE(QTEMP/SCREEN) KEY(A) DATA('área uno')",
    );
    assert!(rendered(&mut commands).contains("CPF0000"));
    key(&mut commands, KeyCode::Enter);
    type_command(&mut commands, "CHGCURLIB LIB(QTEMP)");
    assert_eq!(session.snapshot().current_library, "QTEMP");
    let mut sql = StrSql::with_session(None, ScreenId::MainMenu, None, session.clone());
    type_command(&mut sql, "SELECT data FROM screen");
    assert!(rendered(&mut sql).contains("área uno"));
    key(&mut commands, KeyCode::Enter);
    type_command(&mut commands, "STRCMTCTL");
    type_command(&mut sql, "UPDATE screen SET data='sin confirmar'");
    let mut records = DspPfm::new(Some("DSPPFM FILE(QTEMP/SCREEN)"), session.clone());
    assert!(rendered(&mut records).contains("sin confirmar"));
    key(&mut records, KeyCode::Char('2'));
    for _ in 0..256 {
        key(&mut records, KeyCode::Backspace);
    }
    type_command(&mut records, r#"{"KEY":"A","DATA":"desde pantalla"}"#);
    assert!(rendered(&mut records).contains("desde pantalla"));
    type_command(&mut sql, "SELECT data FROM screen");
    assert!(rendered(&mut sql).contains("desde pantalla"));
    key(&mut commands, KeyCode::Enter);
    type_command(&mut commands, "ROLLBACK");
    key(&mut records, KeyCode::F(5));
    assert!(rendered(&mut records).contains("área uno"));
    let mut browser = ObjectBrowser::for_library("QTEMP".into(), session.clone());
    assert!(rendered(&mut browser).contains("SCREEN"));
    let mut detail = ObjectDetail::new(Some("DSPOBJD OBJ(QTEMP/SCREEN)"), session.clone());
    assert!(rendered(&mut detail).contains("postgresql"));
    key(&mut detail, KeyCode::Char('9'));
    assert!(rendered(&mut detail).contains("Logical integrity verified"));
    assert!(rendered(&mut detail).contains("MEMBERS"));
    key(&mut detail, KeyCode::F(5));
    key(&mut detail, KeyCode::Char('2'));
    type_command(&mut detail, "Descripción O'Brien");
    assert!(rendered(&mut detail).contains("Descripción O'Brien"));
    key(&mut browser, KeyCode::Char('7'));
    key(&mut browser, KeyCode::Enter);
    for _ in 0..20 {
        key(&mut browser, KeyCode::Backspace);
    }
    type_command(&mut browser, "RENAMED");
    key(&mut browser, KeyCode::Enter);
    assert!(rendered(&mut browser).contains("RENAMED"));
    type_command(&mut sql, "SELECT data FROM renamed");
    assert!(rendered(&mut sql).contains("área uno"));
    key(&mut browser, KeyCode::Char('6'));
    key(&mut browser, KeyCode::Enter);
    type_command(&mut browser, "SCREENCPY");
    assert!(rendered(&mut browser).contains("SCREENCPY"));
    let mut copied = DspPfm::new(Some("DSPPFM FILE(QTEMP/SCREENCPY)"), session.clone());
    assert!(rendered(&mut copied).contains("área uno"));
    session
        .execute_runtime(
            "DLTOBJ",
            &["OBJ(QTEMP/SCREENCPY)".into(), "CONFIRM(*YES)".into()],
        )
        .unwrap();
    key(&mut browser, KeyCode::F(5));
    let mut libraries = WrkLib::new(session.clone());
    assert!(rendered(&mut libraries).contains("QGPL"));
    key(&mut libraries, KeyCode::F(6));
    type_command(&mut libraries, "SCREENLIB");
    assert!(rendered(&mut libraries).contains("SCREENLIB"));
    let mut library_detail = ObjectDetail::new(
        Some("DSPOBJD OBJ(QSYS/SCREENLIB) OBJTYPE(*LIB)"),
        session.clone(),
    );
    key(&mut library_detail, KeyCode::Char('2'));
    for _ in 0..256 {
        key(&mut library_detail, KeyCode::Backspace);
    }
    type_command(&mut library_detail, "Biblioteca desde pantalla");
    assert!(rendered(&mut library_detail).contains("Biblioteca desde pantalla"));
    let mut library_auth =
        ObjectAuthority::new(Some("DSPOBJAUT OBJ(QSYS/SCREENLIB)"), session.clone());
    key(&mut library_auth, KeyCode::Char('1'));
    key(&mut library_auth, KeyCode::Enter);
    type_command(&mut library_auth, "NOBODY *USE");
    assert!(rendered(&mut library_auth).contains("NOBODY"));
    key(&mut library_auth, KeyCode::Char('1'));
    key(&mut library_auth, KeyCode::Enter);
    type_command(&mut library_auth, "GROUP:NOGROUP *USE");
    assert!(rendered(&mut library_auth).contains("NOGROUP"));
    session
        .execute_runtime(
            "CHKOBJINT",
            &["OBJ(QSYS/SCREENLIB)".into(), "OBJTYPE(*LIB)".into()],
        )
        .unwrap();
    for _ in 0..3 {
        key(&mut library_auth, KeyCode::Down);
    }
    key(&mut library_auth, KeyCode::Char('4'));
    key(&mut library_auth, KeyCode::Enter);
    assert!(rendered(&mut library_auth).contains("Revoke authority"));
    assert!(rendered(&mut library_auth).contains("NOGROUP"));
    key(&mut library_auth, KeyCode::Enter);
    assert!(!rendered(&mut library_auth).contains("NOGROUP"));
    assert!(rendered(&mut library_auth).contains("NOBODY"));
    session
        .execute_runtime("CRTPF", &["FILE(QGPL/SCREENAUTH)".into()])
        .unwrap();
    let mut authority =
        ObjectAuthority::new(Some("DSPOBJAUT OBJ(QGPL/SCREENAUTH)"), session.clone());
    key(&mut authority, KeyCode::Char('1'));
    key(&mut authority, KeyCode::Enter);
    type_command(&mut authority, "NOBODY *USE");
    assert!(rendered(&mut authority).contains("NOBODY"));
    key(&mut authority, KeyCode::Down);
    key(&mut authority, KeyCode::Char('4'));
    key(&mut authority, KeyCode::Enter);
    assert!(rendered(&mut authority).contains("Revoke authority"));
    assert!(rendered(&mut authority).contains("NOBODY"));
    key(&mut authority, KeyCode::Enter);
    assert!(!rendered(&mut authority).contains("NOBODY"));
    key(&mut authority, KeyCode::Char('1'));
    key(&mut authority, KeyCode::Enter);
    type_command(&mut authority, "GROUP:NOGROUP *USE");
    assert!(rendered(&mut authority).contains("NOGROUP"));
    key(&mut authority, KeyCode::Down);
    key(&mut authority, KeyCode::Char('4'));
    key(&mut authority, KeyCode::Enter);
    assert!(rendered(&mut authority).contains("Revoke authority"));
    assert!(rendered(&mut authority).contains("NOGROUP"));
    key(&mut authority, KeyCode::Enter);
    assert!(!rendered(&mut authority).contains("NOGROUP"));
    // Exercise the entire batch against PostgreSQL and the authenticated service.
    session
        .execute_runtime("CRTPF", &["FILE(QGPL/AUTHBATCH)".into()])
        .unwrap();
    for subject in ["USER(NOBODY)", "GROUP(NOGROUP)"] {
        session
            .execute_runtime(
                "GRTOBJAUT",
                &[
                    "OBJ(QGPL/AUTHBATCH)".into(),
                    "OBJTYPE(*FILE)".into(),
                    subject.into(),
                    "AUT(*USE)".into(),
                ],
            )
            .unwrap();
    }
    let auth_rows = || {
        session
            .catalog_objects(
                "DSPOBJAUT",
                &["OBJ(QGPL/AUTHBATCH)".into(), "OBJTYPE(*FILE)".into()],
            )
            .unwrap()
    };
    let mut batch = ObjectAuthority::new(Some("DSPOBJAUT OBJ(QGPL/AUTHBATCH)"), session.clone());
    let mark_both = |batch: &mut ObjectAuthority| {
        for subject in ["NOBODY", "NOGROUP"] {
            let index = auth_rows()
                .iter()
                .position(|row| row.get("PROFILE").is_some_and(|value| value == subject))
                .unwrap();
            for _ in 0..256 {
                key(batch, KeyCode::Up);
            }
            for _ in 0..index {
                key(batch, KeyCode::Down);
            }
            key(batch, KeyCode::Char('4'));
        }
    };
    mark_both(&mut batch);
    key(&mut batch, KeyCode::Enter);
    assert!(batch.contextual_help()[0].contains("revokes"));
    key(&mut batch, KeyCode::F(12));
    assert!(
        auth_rows()
            .iter()
            .any(|row| row.get("PROFILE").is_some_and(|value| value == "NOBODY"))
    );
    assert!(
        auth_rows()
            .iter()
            .any(|row| row.get("PROFILE").is_some_and(|value| value == "NOGROUP"))
    );
    mark_both(&mut batch);
    key(&mut batch, KeyCode::Enter);
    key(&mut batch, KeyCode::Enter);
    let rows = auth_rows();
    assert_eq!(
        rows.iter()
            .filter(|row| row
                .get("PROFILE")
                .is_some_and(|value| value == "NOBODY" || value == "NOGROUP"))
            .count(),
        1
    );
    key(&mut batch, KeyCode::Enter);
    assert!(!auth_rows().iter().any(|row| {
        row.get("PROFILE")
            .is_some_and(|value| value == "NOBODY" || value == "NOGROUP")
    }));
    // A replaced PF with the same name must not receive the old confirmation.
    session
        .execute_runtime(
            "GRTOBJAUT",
            &[
                "OBJ(QGPL/AUTHBATCH)".into(),
                "OBJTYPE(*FILE)".into(),
                "USER(NOBODY)".into(),
                "AUT(*USE)".into(),
            ],
        )
        .unwrap();
    key(&mut batch, KeyCode::F(5));
    let index = auth_rows()
        .iter()
        .position(|row| row.get("PROFILE").is_some_and(|value| value == "NOBODY"))
        .unwrap();
    for _ in 0..256 {
        key(&mut batch, KeyCode::Up);
    }
    for _ in 0..index {
        key(&mut batch, KeyCode::Down);
    }
    key(&mut batch, KeyCode::Char('4'));
    key(&mut batch, KeyCode::Enter);
    session
        .execute_runtime(
            "DLTOBJ",
            &[
                "OBJ(QGPL/AUTHBATCH)".into(),
                "OBJTYPE(*FILE)".into(),
                "CONFIRM(*YES)".into(),
            ],
        )
        .unwrap();
    session
        .execute_runtime("CRTPF", &["FILE(QGPL/AUTHBATCH)".into()])
        .unwrap();
    session
        .execute_runtime(
            "GRTOBJAUT",
            &[
                "OBJ(QGPL/AUTHBATCH)".into(),
                "OBJTYPE(*FILE)".into(),
                "USER(NOBODY)".into(),
                "AUT(*USE)".into(),
            ],
        )
        .unwrap();
    key(&mut batch, KeyCode::Enter);
    assert!(rendered(&mut batch).contains("changed"));
    assert!(
        auth_rows()
            .iter()
            .any(|row| row.get("PROFILE").is_some_and(|value| value == "NOBODY"))
    );
    println!(
        "PASS TUI authority batches confirm each subject, cancel together and reject replaced PostgreSQL objects"
    );
    key(&mut browser, KeyCode::Char('4'));
    key(&mut browser, KeyCode::Enter);
    key(&mut browser, KeyCode::Enter);
    assert!(rendered(&mut browser).contains("No objects found"));
    assert!(
        session
            .execute_runtime("DSPPFM", &["FILE(QTEMP/RENAMED)".into()])
            .is_err()
    );
    key(&mut browser, KeyCode::F(6));
    type_command(&mut browser, "SCREEN");
    key(&mut browser, KeyCode::Enter);
    assert!(rendered(&mut browser).contains("SCREEN"));
    assert_eq!(
        session.snapshot().runtime_job_id.as_deref(),
        Some(job.as_str())
    );
    session.sign_off();
    session.execute_runtime("SESSION", &[]).unwrap();
    assert_ne!(
        session.snapshot().runtime_job_id.as_deref(),
        Some(job.as_str())
    );
    assert!(
        session
            .execute_runtime("DSPPFM", &["FILE(QTEMP/SCREEN)".into()])
            .is_err()
    );
    let source_job = session.snapshot().runtime_job_id.unwrap();
    session
        .execute_runtime("CRTSRCPF", &["FILE(QTEMP/SOURCES)".into()])
        .unwrap();
    session
        .execute_runtime("CRTSRCPF", &["FILE(QTEMP/ZSOURCES)".into()])
        .unwrap();
    let mut library_browser =
        os400_tui::screens::pdm_browser::PdmBrowser::with_session(session.clone());
    assert!(rendered(&mut library_browser).contains("QTEMP"));
    let selection = library_browser.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(selection.next, None);
    assert!(rendered(&mut library_browser).contains("Select a source file"));
    key(&mut library_browser, KeyCode::Down);
    assert_eq!(
        library_browser
            .handle_key(KeyEvent::from(KeyCode::Enter))
            .data
            .as_deref(),
        Some("QTEMP/ZSOURCES")
    );
    key(&mut library_browser, KeyCode::Up);
    let selection = library_browser.handle_key(KeyEvent::from(KeyCode::Enter));
    assert_eq!(selection.next, Some(ScreenId::WrkMbrPdm));
    assert_eq!(selection.data.as_deref(), Some("QTEMP/SOURCES"));
    let mut pdm = WrkMbrPdm::with_session("QTEMP".into(), "SOURCES".into(), session.clone());
    key(&mut pdm, KeyCode::F(6));
    type_command(&mut pdm, "DATA.PF");
    assert!(rendered(&mut pdm).contains("DATA"));
    let mut editor = StrSeu::from_member_spec_with_session(
        "QTEMP",
        "SOURCES",
        "DATA.PF",
        ScreenId::WrkMbrPdm,
        None,
        session.clone(),
    );
    let source = format!(
        "     A          R REC\n     A            {:<10} {:>5}A\n",
        "ID", "10"
    );
    for line in source.lines() {
        type_command(&mut editor, line);
    }
    key(&mut editor, KeyCode::F(14));
    assert!(
        rendered(&mut editor).contains("DDS file created"),
        "{}",
        rendered(&mut editor)
    );
    assert!(
        session
            .execute_runtime("DSPFFD", &["FILE(QTEMP/DATA)".into()])
            .is_ok()
    );
    let saved = session
        .source_document("QTEMP/SOURCES", "DATA.PF", None)
        .unwrap();
    assert_eq!(saved.content, source);
    session
        .execute_runtime(
            "ADDPFM",
            &["FILE(QTEMP/SOURCES)".into(), "MBR(PDM.PF)".into()],
        )
        .unwrap();
    let document = session
        .source_document("QTEMP/SOURCES", "PDM.PF", None)
        .unwrap();
    session
        .source_document(
            "QTEMP/SOURCES",
            "PDM.PF",
            Some((&source, &document.revision)),
        )
        .unwrap();
    key(&mut pdm, KeyCode::F(5));
    key(&mut pdm, KeyCode::Down);
    key(&mut pdm, KeyCode::F(14));
    assert!(
        rendered(&mut pdm).contains("DDS file created"),
        "{}",
        rendered(&mut pdm)
    );
    assert!(
        session
            .execute_runtime("DSPFFD", &["FILE(QTEMP/PDM)".into()])
            .is_ok()
    );
    session
        .source_document(
            "QTEMP/SOURCES",
            "DATA.PF",
            Some((&format!("{source}     A* Other editor\n"), &saved.revision)),
        )
        .unwrap();
    key(&mut editor, KeyCode::Char('X'));
    assert!(
        editor
            .handle_key(KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE))
            .next
            .is_none()
    );
    assert!(
        rendered(&mut editor).contains("reload before saving"),
        "{}",
        rendered(&mut editor)
    );
    key(&mut editor, KeyCode::F(5));
    assert!(rendered(&mut editor).contains("Discard changes and reload"));
    key(&mut editor, KeyCode::Enter);
    assert!(rendered(&mut editor).contains("Other editor"));
    assert_eq!(
        session.snapshot().runtime_job_id.as_deref(),
        Some(source_job.as_str())
    );
    key(&mut pdm, KeyCode::F(5));
    key(&mut pdm, KeyCode::Up);
    key(&mut pdm, KeyCode::Char('3'));
    key(&mut pdm, KeyCode::Enter);
    type_command(&mut pdm, "COPY.PF");
    assert!(
        rendered(&mut pdm).contains("Member copied"),
        "{}",
        rendered(&mut pdm)
    );
    assert!(
        session
            .source_document("QTEMP/SOURCES", "COPY.PF", None)
            .is_ok()
    );
    key(&mut pdm, KeyCode::Up);
    key(&mut pdm, KeyCode::Char('7'));
    key(&mut pdm, KeyCode::Enter);
    for _ in 0..200 {
        key(&mut pdm, KeyCode::Backspace);
    }
    type_command(&mut pdm, "TXT Copied source");
    assert!(rendered(&mut pdm).contains("Member description changed"));
    assert_eq!(
        session
            .source_document("QTEMP/SOURCES", "COPY.PF", None)
            .unwrap()
            .source_type,
        "TXT"
    );
    key(&mut pdm, KeyCode::Char('4'));
    key(&mut pdm, KeyCode::Enter);
    key(&mut pdm, KeyCode::F(12));
    assert!(
        session
            .source_document("QTEMP/SOURCES", "COPY.PF", None)
            .is_ok()
    );
    key(&mut pdm, KeyCode::Char('4'));
    key(&mut pdm, KeyCode::Enter);
    key(&mut pdm, KeyCode::Enter);
    assert!(rendered(&mut pdm).contains("Member removed"));
    assert!(
        session
            .source_document("QTEMP/SOURCES", "COPY.PF", None)
            .is_err()
    );
    // The displayed DATA member is selected after removal. A concurrent save
    // must invalidate the destructive selection, even if its name is unchanged.
    let latest = session
        .source_document("QTEMP/SOURCES", "DATA.PF", None)
        .unwrap();
    session
        .source_document(
            "QTEMP/SOURCES",
            "DATA.PF",
            Some((
                &format!("{}     A* New revision\n", latest.content),
                &latest.revision,
            )),
        )
        .unwrap();
    key(&mut pdm, KeyCode::Char('4'));
    key(&mut pdm, KeyCode::Enter);
    key(&mut pdm, KeyCode::Enter);
    assert!(
        rendered(&mut pdm).contains("refresh the selection"),
        "{}",
        rendered(&mut pdm)
    );
    assert!(
        session
            .source_document("QTEMP/SOURCES", "DATA.PF", None)
            .is_ok()
    );
    println!("PASS TUI PDM copy, change, remove, cancellation and stale selection");
    println!("PASS TUI PDM and SEU create, edit, compile DDS and reject stale saves in one job");
    println!("PASS TUI command, SQL, PF, catalog and authority screens share one real job");
}
