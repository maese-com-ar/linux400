//! Marked own-UID source fixture: actual line-edit keys, saving and compilation.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, str_seu::StrSeu},
};
use ratatui::{
    Terminal,
    backend::{Backend, TestBackend},
};
use std::{
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
const SOURCE: &str = "ALPHA\nBETA\nGAMMA\nDELTA\n";
fn key(s: &mut dyn Screen, c: KeyCode) {
    s.handle_key(KeyEvent::new(c, KeyModifiers::NONE));
}
fn text(s: &mut dyn Screen, t: &str) {
    for c in t.chars() {
        key(s, KeyCode::Char(c));
    }
}
fn view(s: &mut dyn Screen, w: u16) -> (String, (u16, u16)) {
    let mut t = Terminal::new(TestBackend::new(w, 24)).unwrap();
    t.draw(|f| s.render(f)).unwrap();
    let p = t.backend_mut().get_cursor_position().unwrap();
    (
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect(),
        (p.x, p.y),
    )
}
fn check(label: &str, ok: bool) {
    assert!(ok, "{label}");
    println!("PASS {label}");
    io::stdout().flush().unwrap();
}
fn read(s: &SessionContext, m: &str) -> String {
    s.source_document("QGPL/LINESRC", m, None).unwrap().content
}
fn write(s: &SessionContext, m: &str, value: &str) {
    let d = s.source_document("QGPL/LINESRC", m, None).unwrap();
    s.source_document("QGPL/LINESRC", m, Some((value, &d.revision)))
        .unwrap();
}
fn create(s: &SessionContext, m: &str, value: &str, kind: &str) {
    s.execute_runtime(
        "ADDPFM",
        &[
            "FILE(QGPL/LINESRC)".into(),
            format!("MBR({m})"),
            format!("SRCTYPE({kind})"),
        ],
    )
    .unwrap();
    write(s, m, value);
}
fn editor(s: &SessionContext, m: &str) -> StrSeu {
    StrSeu::from_member_spec_with_session(
        "QGPL",
        "LINESRC",
        m,
        ScreenId::WrkMbrPdm,
        None,
        s.clone(),
    )
}
fn line(e: &mut StrSeu, n: usize) {
    key(e, KeyCode::F(13));
    text(e, &n.to_string());
    key(e, KeyCode::Enter);
}
fn command(e: &mut StrSeu, t: &str) {
    key(e, KeyCode::F(6));
    text(e, t);
    key(e, KeyCode::Enter);
}
fn count(p: &Path) -> usize {
    fs::read_to_string(p).unwrap_or_default().lines().count()
}
fn set_attr(path: &Path, name: &str, value: &str) {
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
fn main() {
    let mut a = std::env::args().skip(1);
    let socket = PathBuf::from(a.next().unwrap());
    let root = PathBuf::from(a.next().unwrap());
    let counter = PathBuf::from(a.next().unwrap());
    let mode = a.next().unwrap_or_default();
    assert_eq!(
        fs::read(root.join(".seu-line-fixture")).unwrap(),
        b"private own-UID SEU line fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, socket);
    s.execute_runtime("SESSION", &[]).unwrap();
    let job = s.snapshot().runtime_job_id;
    s.execute_runtime("CRTSRCPF", &["FILE(QGPL/LINESRC)".into()])
        .unwrap();
    create(&s, "LINES", SOURCE, "TXT");
    let mut e = editor(&s, "LINES");
    if mode == "baseline" {
        command(&mut e, "D2");
        key(&mut e, KeyCode::F(3));
        let actual = read(&s, "LINES");
        assert_eq!(actual, format!("D2\n{SOURCE}"));
        println!(
            "OBSERVED_MISSING_FEATURE F6 ignored; D2 inserted into source: {}",
            serde_json::json!({"before":SOURCE,"after":actual})
        );
        return;
    }
    let v = view(&mut e, 80).0;
    check(
        "80x24 editor retains full help with F6 and prior editing/navigation keys",
        ["F6", "F12", "F15", "F18", "F8", "F19"]
            .iter()
            .all(|k| v.contains(k)),
    );
    for (name, row, cmd, expected, destrow) in [
        ("INSERT", 1, "I2", "ALPHA\n\n\nBETA\nGAMMA\nDELTA\n", 2),
        ("DELETE", 2, "D2", "ALPHA\nDELTA\n", 2),
        (
            "REPEAT",
            2,
            "r2",
            "ALPHA\nBETA\nBETA\nBETA\nGAMMA\nDELTA\n",
            3,
        ),
        (
            "COPYA",
            1,
            "C2 A4",
            "ALPHA\nBETA\nGAMMA\nDELTA\nALPHA\nBETA\n",
            5,
        ),
        (
            "COPYB",
            2,
            "C2 B1",
            "BETA\nGAMMA\nALPHA\nBETA\nGAMMA\nDELTA\n",
            1,
        ),
        ("MOVEA", 1, "M2 A4", "GAMMA\nDELTA\nALPHA\nBETA\n", 3),
        ("MOVEB", 3, "M2 B1", "GAMMA\nDELTA\nALPHA\nBETA\n", 1),
        ("DEFAULT", 1, "R", "ALPHA\nALPHA\nBETA\nGAMMA\nDELTA\n", 2),
    ] {
        create(&s, name, SOURCE, "TXT");
        let mut e = editor(&s, name);
        let origin = view(&mut e, 80).1;
        line(&mut e, row);
        command(&mut e, cmd);
        let (v, p) = view(&mut e, 80);
        check(
            &format!("{cmd} changes only buffer and positions its resulting row"),
            read(&s, name) == SOURCE
                && v.contains("Modified")
                && p.1 == origin.1 + destrow - 1
                && count(&counter) == 0,
        );
        key(&mut e, KeyCode::F(3));
        check(
            &format!("{cmd} authenticated save preserves exact row order and bytes"),
            read(&s, name) == expected,
        );
    }
    create(&s, "UNICODE", "é\tONE\n界TWO\nEND\n", "TXT");
    let mut e = editor(&s, "UNICODE");
    command(&mut e, "C2 A3");
    key(&mut e, KeyCode::F(3));
    check(
        "whole-line copy preserves Unicode and tabs without column interpretation",
        read(&s, "UNICODE") == "é\tONE\n界TWO\nEND\né\tONE\n界TWO\n",
    );
    create(&s, "EMPTY", "ONE\nTWO", "TXT");
    let mut e = editor(&s, "EMPTY");
    command(&mut e, "D2");
    key(&mut e, KeyCode::F(3));
    check(
        "delete all rows leaves valid empty member",
        read(&s, "EMPTY").is_empty(),
    );
    let mut e = editor(&s, "EMPTY");
    command(&mut e, "I");
    key(&mut e, KeyCode::F(3));
    check(
        "default insertion works on empty member",
        read(&s, "EMPTY") == "\n",
    );
    let mut e = editor(&s, "LINES");
    for bad in [
        "", "D0", "R1000", "D9", "C", "M1", "C1 A0", "C1 A999", "M2 B2", "C1A2", "I2 EXTRA",
        "C1 A3 X", "Ｄ1",
    ] {
        let before = view(&mut e, 80).1;
        command(&mut e, bad);
        let (v, p) = view(&mut e, 80);
        check(
            &format!("invalid line command {bad:?} is atomic"),
            p == before
                && !v.contains("Modified")
                && read(&s, "LINES") == SOURCE
                && v.contains("CPF0006"),
        );
    }
    let before = view(&mut e, 80).1;
    key(&mut e, KeyCode::F(6));
    text(&mut e, "D2");
    key(&mut e, KeyCode::F(12));
    check(
        "cancelled command preserves cursor dirty state and source",
        view(&mut e, 80).1 == before
            && !view(&mut e, 80).0.contains("Modified")
            && read(&s, "LINES") == SOURCE,
    );
    command(&mut e, "M1 B2");
    check(
        "already-positioned move does not dirty source or reset cursor",
        view(&mut e, 80).1 == before && !view(&mut e, 80).0.contains("Modified"),
    );
    command(&mut e, "C2 A4");
    e.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    key(&mut e, KeyCode::F(3));
    check(
        "undo restores exact pre-edit source after block copy",
        read(&s, "LINES") == SOURCE,
    );
    let mut e = editor(&s, "LINES").with_read_only(true);
    key(&mut e, KeyCode::F(6));
    check(
        "read-only refuses line-command entry",
        view(&mut e, 80).0.contains("read only") && read(&s, "LINES") == SOURCE,
    );
    create(&s, "BIG", &format!("{}\nT\n", "X".repeat(65530)), "TXT");
    let mut e = editor(&s, "BIG");
    let hash = l400::spool::digest(read(&s, "BIG").as_bytes());
    command(&mut e, "R999");
    check(
        "expanded payload is refused before buffer mutation",
        !view(&mut e, 80).0.contains("Modified")
            && l400::spool::digest(read(&s, "BIG").as_bytes()) == hash,
    );
    key(&mut e, KeyCode::F(3));
    check(
        "rejected oversized operation preserves exact saved payload",
        l400::spool::digest(read(&s, "BIG").as_bytes()) == hash,
    );
    let c = "#include <stdio.h>\nint main(void) {\nputs(\"LINE-COMMAND-PGM\");\nreturn 0;\n}\n";
    create(&s, "CPGM", c, "C");
    let mut e = editor(&s, "CPGM");
    line(&mut e, 3);
    command(&mut e, "R");
    let before = count(&counter);
    key(&mut e, KeyCode::F(14));
    check(
        "line-edited C source compiles exactly once through authenticated SEU",
        count(&counter) == before + 1 && view(&mut e, 132).0.contains("Program created:"),
    );
    let result = s
        .execute_runtime("CALL", &["PGM(QGPL/CPGM)".into()])
        .unwrap();
    check(
        "actual program executes duplicated source statements in same job",
        result.message.matches("LINE-COMMAND-PGM").count() == 2
            && s.snapshot().runtime_job_id == job,
    );
    let pgm = root.join("QGPL/CPGM");
    let bytes = fs::read(&pgm).unwrap();
    let id = l400::storage::read_string_attr(&pgm, "user.l400.id").unwrap();
    line(&mut e, 6);
    command(&mut e, "D");
    key(&mut e, KeyCode::F(14));
    check(
        "bad line edit compile preserves prior useful program and diagnostics",
        fs::read(&pgm).unwrap() == bytes
            && l400::storage::read_string_attr(&pgm, "user.l400.id").unwrap() == id
            && !s.source_diagnostics().is_empty()
            && s.execute_runtime("CALL", &["PGM(QGPL/CPGM)".into()])
                .unwrap()
                .message
                .matches("LINE-COMMAND-PGM")
                .count()
                == 2,
    );
    key(&mut e, KeyCode::F(15));
    check(
        "line command workflow retains D07Y source error navigation",
        view(&mut e, 80).0.contains("line "),
    );
    write(&s, "CPGM", c);
    let mut e = editor(&s, "CPGM");
    line(&mut e, 3);
    command(&mut e, "R");
    e.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    key(&mut e, KeyCode::F(14));
    check(
        "undo of unsaved line operation permits explicit corrected rebuild",
        view(&mut e, 80).0.contains("Program created:") && s.source_diagnostics().is_empty(),
    );
    if mode == "disconnect" {
        println!("READY-DISCONNECT");
        io::stdout().flush().unwrap();
        let mut go = String::new();
        io::stdin().read_line(&mut go).unwrap();
        command(&mut e, "R");
        let before = count(&counter);
        key(&mut e, KeyCode::F(14));
        check(
            "disconnected line edit cannot save compile reconnect or fall back",
            count(&counter) == before && view(&mut e, 80).0.contains("Error saving"),
        );
        return;
    }
    let mut stale = editor(&s, "CPGM");
    write(&s, "CPGM", &(c.to_string() + "\n"));
    command(&mut stale, "D");
    let before = count(&counter);
    key(&mut stale, KeyCode::F(14));
    check(
        "stale source revision retains line-edited buffer and prevents compile",
        count(&counter) == before
            && view(&mut stale, 80).0.contains("Error saving")
            && read(&s, "CPGM") == c.to_string() + "\n",
    );
    let mut denied = editor(&s, "CPGM");
    command(&mut denied, "R");
    let file = root.join("QGPL/LINESRC");
    let owner = l400::storage::read_string_attr(&file, "user.l400.owner")
        .unwrap()
        .unwrap();
    let uid = l400::storage::read_string_attr(&file, "user.l400.owner_uid")
        .unwrap()
        .unwrap();
    set_attr(&file, "user.l400.owner", "SYNTHETICOWNER");
    set_attr(&file, "user.l400.owner_uid", "4294967294");
    let before = count(&counter);
    key(&mut denied, KeyCode::F(14));
    let v = view(&mut denied, 80).0;
    set_attr(&file, "user.l400.owner", &owner);
    set_attr(&file, "user.l400.owner_uid", &uid);
    check(
        "synthetic ownUID authority revocation denies line-edit save before compile",
        count(&counter) == before && v.contains("Error saving") && v.contains("Modified"),
    );
}
