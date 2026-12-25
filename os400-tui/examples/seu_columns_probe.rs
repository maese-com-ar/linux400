//! Marked own-UID fixture: actual SEU fixed-column editing and COBOL compilation.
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

const SOURCE: &str = "123456 ABCDEFGHIJ\n";
const FIXED: &str = "000100 identification division.\n000200 program-id. fixedcol.\n000300 procedure division.\n000400     display \"ORIGINAL-FIXED\".\n000500     goback.\n";
fn key(s: &mut dyn Screen, code: KeyCode) {
    s.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}
fn text(s: &mut dyn Screen, value: &str) {
    for c in value.chars() {
        key(s, KeyCode::Char(c));
    }
}
fn view(s: &mut dyn Screen, width: u16) -> (String, (u16, u16)) {
    let mut t = Terminal::new(TestBackend::new(width, 24)).unwrap();
    t.draw(|f| s.render(f)).unwrap();
    let pos = t.backend_mut().get_cursor_position().unwrap();
    (
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect(),
        (pos.x, pos.y),
    )
}
fn check(label: &str, ok: bool) {
    assert!(ok, "{label}");
    println!("PASS {label}");
    io::stdout().flush().unwrap();
}
fn source(s: &SessionContext, member: &str) -> String {
    s.source_document("QGPL/COLSRC", member, None)
        .unwrap()
        .content
}
fn write(s: &SessionContext, member: &str, value: &str) {
    let old = s.source_document("QGPL/COLSRC", member, None).unwrap();
    s.source_document("QGPL/COLSRC", member, Some((value, &old.revision)))
        .unwrap();
}
fn create(s: &SessionContext, member: &str, value: &str, kind: &str) {
    s.execute_runtime(
        "ADDPFM",
        &[
            "FILE(QGPL/COLSRC)".into(),
            format!("MBR({member})"),
            format!("SRCTYPE({kind})"),
        ],
    )
    .unwrap();
    write(s, member, value);
}
fn editor(s: &SessionContext, member: &str) -> StrSeu {
    StrSeu::from_member_spec_with_session(
        "QGPL",
        "COLSRC",
        member,
        ScreenId::WrkMbrPdm,
        None,
        s.clone(),
    )
}
fn column(s: &mut StrSeu, value: &str) {
    key(s, KeyCode::F(19));
    text(s, value);
    key(s, KeyCode::Enter);
}
fn line(s: &mut StrSeu, value: &str) {
    key(s, KeyCode::F(13));
    text(s, value);
    key(s, KeyCode::Enter);
}
fn count(p: &Path) -> usize {
    fs::read_to_string(p).unwrap_or_default().lines().count()
}
fn set_attr(path: &Path, name: &str, value: &str) {
    let path = CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
    let name = CString::new(name).unwrap();
    assert_eq!(
        unsafe {
            libc::setxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        },
        0
    );
}
fn main() {
    let mut args = std::env::args().skip(1);
    let socket = PathBuf::from(args.next().unwrap());
    let root = PathBuf::from(args.next().unwrap());
    let counter = PathBuf::from(args.next().unwrap());
    let mode = args.next().unwrap_or_default();
    assert_eq!(
        fs::read(root.join(".seu-column-fixture")).unwrap(),
        b"private own-UID SEU column fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, socket);
    s.execute_runtime("SESSION", &[]).unwrap();
    let job = s.snapshot().runtime_job_id;
    s.execute_runtime("CRTSRCPF", &["FILE(QGPL/COLSRC)".into()])
        .unwrap();
    create(&s, "CELLS", SOURCE, "CBL");
    let mut e = editor(&s, "CELLS");
    if mode == "baseline" {
        for _ in 0..7 {
            key(&mut e, KeyCode::Right);
        }
        key(&mut e, KeyCode::Insert);
        key(&mut e, KeyCode::Char('Z'));
        key(&mut e, KeyCode::F(3));
        let actual = source(&s, "CELLS");
        assert_eq!(actual, "123456 ZABCDEFGHIJ\n");
        println!(
            "OBSERVED_MISSING_FEATURE Insert ignored; suffix shifted: {}",
            serde_json::json!({"before":SOURCE,"after":actual})
        );
        return;
    }
    check(
        "default insertion mode and column ruler visible with complete help at80x24",
        {
            let (v, _) = view(&mut e, 80);
            v.contains("INS")
                && v.contains("1234567890")
                && v.contains("F19")
                && v.contains("F8")
                && v.contains("F12")
                && v.contains("F15")
                && v.contains("F18")
        },
    );
    let origin = view(&mut e, 80).1;
    column(&mut e, "8");
    key(&mut e, KeyCode::Insert);
    key(&mut e, KeyCode::Char('Z'));
    check(
        "overwrite replaces one ASCII cell without shifting sequence or suffix",
        {
            let (v, p) = view(&mut e, 80);
            v.contains("OVR") && v.contains("123456 ZBCDEFGHIJ") && p.0 == origin.0 + 8
        },
    );
    key(&mut e, KeyCode::Delete);
    key(&mut e, KeyCode::Backspace);
    key(&mut e, KeyCode::F(3));
    check(
        "overwrite delete and backspace blank cells preserving fixed columns",
        source(&s, "CELLS") == "123456   CDEFGHIJ\n",
    );
    write(&s, "CELLS", SOURCE);
    let mut e = editor(&s, "CELLS");
    let origin = view(&mut e, 132).1;
    column(&mut e, "18");
    key(&mut e, KeyCode::Insert);
    key(&mut e, KeyCode::Delete);
    key(&mut e, KeyCode::Char('K'));
    key(&mut e, KeyCode::F(3));
    check(
        "overwrite at line end appends and delete does not join following line",
        source(&s, "CELLS") == "123456 ABCDEFGHIJK\n" && view(&mut e, 132).1.0 == origin.0 + 18,
    );
    let mut e = editor(&s, "CELLS");
    let before = view(&mut e, 80).1;
    key(&mut e, KeyCode::Insert);
    key(&mut e, KeyCode::Backspace);
    check(
        "overwrite backspace at column1 cannot merge source rows",
        view(&mut e, 80).1 == before,
    );
    for invalid in ["0", "-1", "99999999999999999999", "65538", "999", "x"] {
        let before = view(&mut e, 80).1;
        column(&mut e, invalid);
        let (v, p) = view(&mut e, 80);
        check(
            &format!("invalid column {invalid} preserves cursor and source"),
            p == before && v.contains("Column") && source(&s, "CELLS") == "123456 ABCDEFGHIJK\n",
        );
    }
    key(&mut e, KeyCode::F(19));
    text(&mut e, "8");
    key(&mut e, KeyCode::F(12));
    check(
        "column prompt cancellation is not an edit",
        view(&mut e, 80).1 == before,
    );
    key(&mut e, KeyCode::Insert);
    column(&mut e, "8");
    key(&mut e, KeyCode::Char('Q'));
    key(&mut e, KeyCode::F(3));
    check(
        "explicit insertion retains existing suffix-shifting behavior",
        source(&s, "CELLS") == "123456 QABCDEFGHIJK\n",
    );
    for (member, value) in [("UNICODE", "123456 éTAIL\n"), ("TABS", "123456\tTAIL\n")] {
        create(&s, member, value, "CBL");
        let mut e = editor(&s, member);
        let before = view(&mut e, 80).1;
        key(&mut e, KeyCode::Insert);
        key(&mut e, KeyCode::Char('X'));
        key(&mut e, KeyCode::Delete);
        key(&mut e, KeyCode::Backspace);
        column(&mut e, "2");
        check(
            &format!("ambiguous {member} fixed-column edits are refused before mutation"),
            view(&mut e, 80).1 == before && source(&s, member) == value,
        );
        key(&mut e, KeyCode::F(3));
        check(
            &format!("refused {member} edits leave saved bytes exact"),
            source(&s, member) == value,
        );
    }
    let mut e = editor(&s, "CELLS");
    key(&mut e, KeyCode::Insert);
    key(&mut e, KeyCode::Char('é'));
    key(&mut e, KeyCode::F(3));
    check(
        "nonASCII input in overwrite mode cannot shift existing columns",
        source(&s, "CELLS") == "123456 QABCDEFGHIJK\n",
    );
    let mut e = editor(&s, "CELLS").with_read_only(true);
    let before = count(&counter);
    column(&mut e, "8");
    key(&mut e, KeyCode::Insert);
    key(&mut e, KeyCode::Char('X'));
    key(&mut e, KeyCode::Delete);
    key(&mut e, KeyCode::F(8));
    key(&mut e, KeyCode::F(14));
    check(
        "read-only permits positioning but refuses edits format and compilation",
        source(&s, "CELLS") == "123456 QABCDEFGHIJK\n"
            && count(&counter) == before
            && view(&mut e, 80).0.contains("read only"),
    );
    create(&s, "UNDO", SOURCE, "CBL");
    let mut undo = editor(&s, "UNDO");
    column(&mut undo, "8");
    key(&mut undo, KeyCode::Insert);
    key(&mut undo, KeyCode::Char('Z'));
    undo.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    key(&mut undo, KeyCode::F(3));
    check(
        "overwrite undo saves the original exact source snapshot",
        source(&s, "UNDO") == SOURCE,
    );
    let mut cancel = editor(&s, "UNDO");
    column(&mut cancel, "8");
    key(&mut cancel, KeyCode::Insert);
    key(&mut cancel, KeyCode::Char('Z'));
    key(&mut cancel, KeyCode::F(5));
    key(&mut cancel, KeyCode::F(12));
    check(
        "cancelled reload confirmation retains unsaved fixed-column edit",
        view(&mut cancel, 80).0.contains("123456 ZBCDEFGHIJ") && source(&s, "UNDO") == SOURCE,
    );
    key(&mut cancel, KeyCode::F(12));
    key(&mut cancel, KeyCode::Enter);
    check(
        "confirmed editor exit discards only the unsaved overwrite buffer",
        source(&s, "UNDO") == SOURCE,
    );
    create(&s, "FIXED", FIXED, "CBL");
    let mut fixed = editor(&s, "FIXED");
    key(&mut fixed, KeyCode::F(8));
    line(&mut fixed, "4");
    column(&mut fixed, "21");
    key(&mut fixed, KeyCode::Insert);
    text(&mut fixed, "MODIFIED");
    let before = count(&counter);
    key(&mut fixed, KeyCode::F(14));
    let screen = view(&mut fixed, 80).0;
    check(
        "SEU explicitly selects fixed COBOL format and compiles saved overwrite edit once",
        screen.contains("Program created:")
            && screen.contains("*FIXED")
            && count(&counter) == before + 1
            && source(&s, "FIXED").contains("MODIFIED-FIXED"),
    );
    check(
        "actual fixed COBOL program executes updated bytes in the same authenticated job",
        s.execute_runtime("CALL", &["PGM(QGPL/FIXED)".into()])
            .unwrap()
            .message
            .contains("MODIFIED-FIXED")
            && s.snapshot().runtime_job_id == job,
    );
    let pgm = root.join("QGPL/FIXED");
    let bytes = fs::read(&pgm).unwrap();
    let attrs = l400::storage::read_string_attr(&pgm, "user.l400.id").unwrap();
    line(&mut fixed, "4");
    column(&mut fixed, "12");
    text(&mut fixed, "broken ");
    key(&mut fixed, KeyCode::F(14));
    check(
        "bad fixed compile preserves prior useful program and exposes D07Y diagnostic cache",
        !s.source_diagnostics().is_empty()
            && fs::read(&pgm).unwrap() == bytes
            && l400::storage::read_string_attr(&pgm, "user.l400.id").unwrap() == attrs
            && s.execute_runtime("CALL", &["PGM(QGPL/FIXED)".into()])
                .unwrap()
                .message
                .contains("MODIFIED-FIXED"),
    );
    key(&mut fixed, KeyCode::F(15));
    check(
        "fixed-format compilation keeps authenticated source-error navigation",
        view(&mut fixed, 80).0.contains("line 4"),
    );
    if mode == "disconnect" {
        println!("READY-DISCONNECT");
        io::stdout().flush().unwrap();
        let mut go = String::new();
        io::stdin().read_line(&mut go).unwrap();
        let before = count(&counter);
        key(&mut fixed, KeyCode::Home);
        key(&mut fixed, KeyCode::Char('X'));
        key(&mut fixed, KeyCode::F(14));
        check(
            "disconnected save retains editor and cannot compile or fall back",
            count(&counter) == before && view(&mut fixed, 80).0.contains("Error saving"),
        );
        return;
    }
    create(
        &s,
        "FREE",
        "identification division.\nprogram-id. freecol.\nprocedure division.\n display \"FREE-COLUMN\"\n goback.\n",
        "CBL",
    );
    let mut free = editor(&s, "FREE");
    key(&mut free, KeyCode::F(14));
    check(
        "default free COBOL format remains useful",
        view(&mut free, 80).0.contains("Program created:")
            && s.execute_runtime("CALL", &["PGM(QGPL/FREE)".into()])
                .unwrap()
                .message
                .contains("FREE-COLUMN"),
    );
    let mut stale = editor(&s, "FREE");
    write(&s, "FREE", &(source(&s, "FREE") + "\n"));
    key(&mut stale, KeyCode::Insert);
    key(&mut stale, KeyCode::Char('X'));
    let before = count(&counter);
    key(&mut stale, KeyCode::F(14));
    check(
        "stale revision refuses overwrite save and prevents compilation",
        count(&counter) == before && view(&mut stale, 80).0.contains("Error saving"),
    );
    create(&s, "CMAIN", "int main(void){return 0;}\n", "C");
    let mut c = editor(&s, "CMAIN");
    key(&mut c, KeyCode::F(8));
    check(
        "COBOL format selection cannot alter C compilation",
        view(&mut c, 80).0.contains("COBOL"),
    );
    key(&mut c, KeyCode::F(14));
    check(
        "nonCOBOL compile remains unchanged",
        view(&mut c, 80).0.contains("Program created:"),
    );
    let mut denied = editor(&s, "CMAIN");
    key(&mut denied, KeyCode::Insert);
    key(&mut denied, KeyCode::Char('X'));
    let file = root.join("QGPL/COLSRC");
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
    let visible = view(&mut denied, 80).0;
    set_attr(&file, "user.l400.owner", &owner);
    set_attr(&file, "user.l400.owner_uid", &uid);
    check(
        "synthetic ownUID source authority revocation rejects save before compile and retains buffer",
        count(&counter) == before
            && visible.contains("Error saving")
            && visible.contains("Xnt main")
            && source(&s, "CMAIN") == "int main(void){return 0;}\n",
    );
}
