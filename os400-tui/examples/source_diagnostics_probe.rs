//! Own-UID marked fixture: real compiler failures and PDM/SEU source navigation.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, str_seu::StrSeu, wrk_mbr_pdm::WrkMbrPdm},
};
use ratatui::{
    Terminal,
    backend::{Backend, TestBackend},
};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn key(screen: &mut dyn Screen, code: KeyCode) {
    screen.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}
fn view(screen: &mut dyn Screen, width: u16) -> (String, (u16, u16)) {
    let mut t = Terminal::new(TestBackend::new(width, 24)).unwrap();
    t.draw(|f| screen.render(f)).unwrap();
    let pos = t.backend_mut().get_cursor_position().unwrap();
    let text = t
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    (text, (pos.x, pos.y))
}
fn check(label: &str, valid: bool) {
    assert!(valid, "{label}");
    println!("PASS {label}");
    io::stdout().flush().unwrap();
}
fn command(s: &SessionContext, name: &str, args: &[String]) {
    s.execute_runtime(name, args).unwrap();
}
fn write(s: &SessionContext, file: &str, member: &str, text: &str) {
    let old = s.source_document(file, member, None).unwrap();
    s.source_document(file, member, Some((text, &old.revision)))
        .unwrap();
}
fn metadata(path: &Path) -> BTreeMap<String, Option<String>> {
    [
        "user.l400.id",
        "user.l400.objtype",
        "user.l400.objattr",
        "user.l400.owner",
        "user.l400.owner_uid",
        "user.l400.auth",
        "user.l400.auth.manifest",
        "user.l400.text",
        "user.l400.toolchain.manifest",
    ]
    .into_iter()
    .map(|n| (n.into(), l400::storage::read_string_attr(path, n).unwrap()))
    .collect()
}
fn set_attr(path: &Path, name: &str, value: &[u8]) {
    let p = CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    let n = CString::new(name).unwrap();
    assert_eq!(
        unsafe {
            libc::setxattr(
                p.as_ptr(),
                n.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        },
        0
    );
}
fn counter(path: &Path) -> usize {
    fs::read_to_string(path).unwrap_or_default().lines().count()
}
fn editor(s: &SessionContext, file: &str, member: &str) -> StrSeu {
    StrSeu::from_member_spec_with_session(
        "QGPL",
        file,
        member,
        ScreenId::WrkMbrPdm,
        None,
        s.clone(),
    )
}
fn main() {
    let mut args = std::env::args().skip(1);
    let socket = PathBuf::from(args.next().expect("socket"));
    let root = PathBuf::from(args.next().expect("fixture root"));
    let counter_file = PathBuf::from(args.next().expect("compiler counter"));
    let mode = args.next().unwrap_or_default();
    assert_eq!(
        fs::read(root.join(".compiler-diagnostic-fixture")).unwrap(),
        b"private own-UID compiler diagnostic fixture"
    );
    let session = SessionContext::with_runtime(std::process::id() as u64, socket);
    command(&session, "SESSION", &[]);
    check(
        "new authenticated session has no persisted compiler diagnostics",
        session.source_diagnostics().is_empty(),
    );
    let job = session.snapshot().runtime_job_id.clone();
    for (file, member, kind, compiler, good, bad, line) in [
        (
            "NAVC",
            "NVC",
            "C",
            "CRTPGM",
            "#include <stdio.h>\nint main(void){puts(\"GOOD-C\");return 0;}\n",
            "int main(void) {\n return missing_name;\n}\n",
            2,
        ),
        (
            "NAVCL",
            "NVCL",
            "CLP",
            "CRTCLPGM",
            "PGM\nSNDPGMMSG MSG('GOOD-CL')\nENDPGM\n",
            "PGM\nCHGVAR VAR(&MISSING) VALUE(1)\nENDPGM\n",
            2,
        ),
        (
            "NAVCBL",
            "NVCBL",
            "CBL",
            "CRTCBLPGM",
            "identification division.\nprogram-id. navcbl.\nprocedure division.\n display \"GOOD-CBL\"\n goback.\n",
            "identification division.\nprogram-id. navcbl.\nprocedure division.\n display NOT-DEFINED-NAME\n goback.\n",
            4,
        ),
    ] {
        let spec = format!("QGPL/{file}");
        command(&session, "CRTSRCPF", &[format!("FILE({spec})")]);
        command(
            &session,
            "ADDPFM",
            &[
                format!("FILE({spec})"),
                format!("MBR({member})"),
                format!("SRCTYPE({kind})"),
            ],
        );
        write(&session, &spec, member, good);
        command(
            &session,
            compiler,
            &[
                format!("PGM(QGPL/{member})"),
                format!("SRCFILE({spec})"),
                format!("SRCMBR({member})"),
                "TEXT('diagnostic fixture description')".into(),
            ],
        );
        let pgm = root.join("QGPL").join(member);
        let original = fs::read(&pgm).unwrap();
        let original_attrs = metadata(&pgm);
        write(&session, &spec, member, bad);
        let compile_count_before = counter(&counter_file);
        let mut pdm = WrkMbrPdm::with_session("QGPL".into(), file.into(), session.clone());
        key(&mut pdm, KeyCode::F(14));
        let pdm_screen = view(&mut pdm, 80).0;
        let records = session.source_diagnostics();
        let reference = format!("{spec}({member})");
        let actual = records
            .iter()
            .find(|d| d.source == reference && d.level == "ERROR")
            .expect("real compiler source error");
        check(
            &format!("{kind} failed PDM compile captures bounded source line/hash in same job"),
            actual.line == line
                && actual.source_sha256 == l400::spool::digest(bad.as_bytes())
                && !actual.file_id.is_empty()
                && pdm_screen.contains("source diagnostics")
                && session.snapshot().runtime_job_id == job,
        );
        check(
            &format!("{kind} failure preserves previous useful program bytes and captured attrs"),
            fs::read(&pgm).unwrap() == original
                && metadata(&pgm) == original_attrs
                && session
                    .execute_runtime("CALL", &[format!("PGM(QGPL/{member})")])
                    .unwrap()
                    .message
                    .contains("GOOD-"),
        );
        let mut seu = editor(&session, file, member);
        let base = view(&mut seu, 80).1;
        key(&mut seu, KeyCode::F(15));
        let (text, pos) = view(&mut seu, 80);
        check(
            &format!("{kind} SEU F15 opens compiler location from PDM cache at80x24"),
            pos.1 == base.1 + (line as u16 - 1)
                && text.contains(&format!("line {line}"))
                && text.contains("F15")
                && text.contains("F18"),
        );
        key(&mut seu, KeyCode::F(18));
        check(
            &format!("{kind} previous diagnostic navigation does not recompile"),
            counter(&counter_file) == compile_count_before + 1,
        );
        if mode == "disconnect" {
            let count_before_disconnect = counter(&counter_file);
            println!("READY-DISCONNECT");
            io::stdout().flush().unwrap();
            let mut go = String::new();
            io::stdin().read_line(&mut go).unwrap();
            let before = view(&mut seu, 80).1;
            key(&mut seu, KeyCode::F(15));
            let (text, after) = view(&mut seu, 80);
            check(
                "disconnected source access refuses cached navigation without fallback or recompile",
                before == after
                    && text.contains("unavailable")
                    && counter(&counter_file) == count_before_disconnect,
            );
            let result = session.execute_runtime(
                "CRTPGM",
                &[
                    "PGM(QGPL/NVC)".into(),
                    "SRCFILE(QGPL/NAVC)".into(),
                    "SRCMBR(NVC)".into(),
                    "REPLACE(*YES)".into(),
                ],
            );
            check(
                "new compile on lost transport clears old diagnostics without fallback",
                result.is_err()
                    && session.source_diagnostics().is_empty()
                    && counter(&counter_file) == count_before_disconnect,
            );
            return;
        }
        let mut wide = editor(&session, file, member);
        let origin = view(&mut wide, 132).1;
        key(&mut wide, KeyCode::F(15));
        let (text, pos) = view(&mut wide, 132);
        check(
            &format!("{kind} navigation also locates source at132columns"),
            pos.1 == origin.1 + (line as u16 - 1) && text.contains(&reference),
        );
        key(&mut seu, KeyCode::Char('x'));
        let before = view(&mut seu, 80).1;
        key(&mut seu, KeyCode::F(15));
        let (text, after) = view(&mut seu, 80);
        check(
            &format!("{kind} modified editor refuses stale diagnostic jump"),
            before == after && text.contains("Save and compile"),
        );
        key(&mut seu, KeyCode::F(5));
        key(&mut seu, KeyCode::Enter);
        key(&mut seu, KeyCode::F(15));
        write(&session, &spec, member, &format!("{bad}\n"));
        let before = view(&mut seu, 80).1;
        key(&mut seu, KeyCode::F(15));
        let (text, after) = view(&mut seu, 80);
        check(
            &format!(
                "{kind} fresh source read rejects external content change without overwriting editor"
            ),
            before == after && text.contains("Source changed"),
        );
        write(&session, &spec, member, bad);
        let source = root.join("QGPL").join(file);
        let owner = l400::storage::read_string_attr(&source, "user.l400.owner")
            .unwrap()
            .unwrap();
        let uid = l400::storage::read_string_attr(&source, "user.l400.owner_uid")
            .unwrap()
            .unwrap();
        set_attr(&source, "user.l400.owner", b"SYNTHETICOWNER");
        set_attr(&source, "user.l400.owner_uid", b"4294967294");
        let before = view(&mut seu, 80).1;
        key(&mut seu, KeyCode::F(15));
        let (text, after) = view(&mut seu, 80);
        set_attr(&source, "user.l400.owner", owner.as_bytes());
        set_attr(&source, "user.l400.owner_uid", uid.as_bytes());
        check(
            &format!(
                "{kind} synthetic private source revocation blocks navigation with no fallback"
            ),
            before == after
                && text.contains("unavailable")
                && counter(&counter_file) == compile_count_before + 1,
        );
        write(&session, &spec, member, good);
        command(
            &session,
            compiler,
            &[
                format!("PGM(QGPL/{member})"),
                format!("SRCFILE({spec})"),
                format!("SRCMBR({member})"),
                "REPLACE(*YES)".into(),
            ],
        );
        check(
            &format!("{kind} successful explicit rebuild clears prior diagnostic cache"),
            session.source_diagnostics().is_empty()
                && session
                    .execute_runtime("CALL", &[format!("PGM(QGPL/{member})")])
                    .unwrap()
                    .message
                    .contains("GOOD-"),
        );
    }
    // An explicitly selected include can be opened through the same session cache.
    let file = "QGPL/NAVC";
    command(
        &session,
        "ADDPFM",
        &[
            format!("FILE({file})"),
            "MBR(BADH)".into(),
            "SRCTYPE(C)".into(),
        ],
    );
    write(&session, file, "BADH", "UNKNOWN_TYPE value;\n");
    write(
        &session,
        file,
        "NVC",
        "#include \"BADH\"\nint main(void){return 0;}\n",
    );
    let before = counter(&counter_file);
    assert!(
        session
            .execute_runtime(
                "CRTPGM",
                &[
                    "PGM(QGPL/NVC)".into(),
                    format!("SRCFILE({file})"),
                    "SRCMBR(NVC)".into(),
                    format!("INCSRCFILE({file})"),
                    "INCSRCMBR(BADH)".into(),
                    "REPLACE(*YES)".into()
                ]
            )
            .is_err()
    );
    check(
        "declared include error maps to logical member and its exact source snapshot",
        session.source_diagnostics().iter().any(|d| {
            d.source == "QGPL/NAVC(BADH)"
                && d.line == 1
                && d.source_sha256 == l400::spool::digest(b"UNKNOWN_TYPE value;\n")
        }),
    );
    let mut header = editor(&session, "NAVC", "BADH");
    key(&mut header, KeyCode::F(15));
    check(
        "SEU opens captured include diagnostic without compiler replay",
        view(&mut header, 80).0.contains("QGPL/NAVC(BADH)") && counter(&counter_file) == before + 1,
    );
    write(
        &session,
        file,
        "NVC",
        "#warning intentional diagnostic fixture\nint main(void){return 0;}\n",
    );
    command(
        &session,
        "CRTPGM",
        &[
            "PGM(QGPL/NVC)".into(),
            format!("SRCFILE({file})"),
            "SRCMBR(NVC)".into(),
            "REPLACE(*YES)".into(),
            "TEXT('description remains independent of diagnostics')".into(),
        ],
    );
    check(
        "successful warning report preserves caller object TEXT independently",
        session
            .source_diagnostics()
            .iter()
            .any(|d| d.level == "WARNING")
            && l400::storage::read_string_attr(&root.join("QGPL/NVC"), "user.l400.text")
                .unwrap()
                .as_deref()
                == Some("description remains independent of diagnostics"),
    );
    let count_before_signoff = counter(&counter_file);
    session.sign_off();
    command(&session, "SESSION", &[]);
    check(
        "sign off clears diagnostic cache before a different authenticated runtime job",
        session.source_diagnostics().is_empty()
            && session.snapshot().runtime_job_id != job
            && counter(&counter_file) == count_before_signoff,
    );
}
