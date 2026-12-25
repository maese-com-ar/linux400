//! Actual metadata79 compiler prompt in PDM/SEU; marked private own-UID root only.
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
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
const MAIN: &str = "#include \"H\"\n#include <stdio.h>\nextern int answer(void);\nint main(void){printf(\"OPTIONS-%d\\n\",VALUE+answer());return 0;}\n";
fn key(s: &mut dyn Screen, c: KeyCode) {
    s.handle_key(KeyEvent::new(c, KeyModifiers::NONE));
}
fn text(s: &mut dyn Screen, t: &str) {
    for c in t.chars() {
        key(s, KeyCode::Char(c));
    }
}
fn view(s: &mut dyn Screen, w: u16) -> (String, String) {
    let mut t = Terminal::new(TestBackend::new(w, 24)).unwrap();
    t.draw(|f| s.render(f)).unwrap();
    let p = t.backend_mut().get_cursor_position().unwrap();
    let b = t.backend().buffer();
    let label = (0..37).map(|x| b[(x, p.y)].symbol()).collect::<String>();
    (
        b.content().iter().map(|c| c.symbol()).collect(),
        label.split_whitespace().next().unwrap_or("").to_string(),
    )
}
fn field(s: &mut dyn Screen, name: &str, value: &str) {
    for _ in 0..24 {
        if view(s, 80).1 == name {
            key(s, KeyCode::Home);
            for _ in 0..512 {
                key(s, KeyCode::Delete);
            }
            text(s, value);
            return;
        }
        key(s, KeyCode::Tab);
    }
    panic!("Parameter {name} unavailable: {}", view(s, 80).0);
}
fn check(label: &str, ok: bool) {
    assert!(ok, "{label}");
    println!("PASS {label}");
    io::stdout().flush().unwrap();
}
fn call(s: &SessionContext, c: &str, args: &[&str]) -> l400::service::Response {
    s.execute_runtime(c, &args.iter().map(|x| x.to_string()).collect::<Vec<_>>())
        .unwrap()
}
fn read(s: &SessionContext, file: &str, m: &str) -> String {
    s.source_document(file, m, None).unwrap().content
}
fn write(s: &SessionContext, file: &str, m: &str, value: &str) {
    let d = s.source_document(file, m, None).unwrap();
    s.source_document(file, m, Some((value, &d.revision)))
        .unwrap();
}
fn create(s: &SessionContext, file: &str, m: &str, value: &str, kind: &str) {
    call(
        s,
        "ADDPFM",
        &[
            &format!("FILE({file})"),
            &format!("MBR({m})"),
            &format!("SRCTYPE({kind})"),
        ],
    );
    write(s, file, m, value);
}
fn editor(s: &SessionContext, file: &str, m: &str) -> StrSeu {
    StrSeu::from_member_spec_with_session("QGPL", file, m, ScreenId::WrkMbrPdm, None, s.clone())
}
fn count(p: &Path) -> usize {
    fs::read_to_string(p).unwrap_or_default().lines().count()
}
fn options(s: &mut dyn Screen, target: &str) {
    field(s, "PGM", target);
    field(s, "INCSRCFILE", "QGPL/OPTSRC");
    field(s, "INCSRCMBR", "H");
    field(s, "MODULE", "QGPL/HELP");
    field(s, "OUTPUT", "*PRINT");
    field(s, "OUTQ", "QUSRSYS/QPRINT");
}
fn set_attr(p: &Path, n: &str, v: &str) {
    let p = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
    let n = CString::new(n).unwrap();
    assert_eq!(
        unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), v.as_ptr().cast(), v.len(), 0) },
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
        fs::read(root.join(".source-options-fixture")).unwrap(),
        b"private own-UID compiler options fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, socket);
    call(&s, "SESSION", &[]);
    let job = s.snapshot().runtime_job_id;
    call(&s, "CRTSRCPF", &["FILE(QGPL/OPTSRC)"]);
    create(&s, "QGPL/OPTSRC", "MAIN", MAIN, "C");
    let mut e = editor(&s, "OPTSRC", "MAIN");
    let mut p = WrkMbrPdm::with_session("QGPL".into(), "OPTSRC".into(), s.clone());
    if mode == "baseline" {
        key(&mut e, KeyCode::F(4));
        key(&mut p, KeyCode::F(4));
        assert!(
            !view(&mut e, 80).0.contains("INCSRCFILE")
                && !view(&mut p, 80).0.contains("INCSRCFILE")
        );
        println!("OBSERVED_MISSING_FEATURE F4 in SEU/PDM does not open compiler parameter prompt");
        return;
    }
    create(&s, "QGPL/OPTSRC", "H", "#define VALUE 17\n", "C");
    create(
        &s,
        "QGPL/OPTSRC",
        "CMOD",
        "int answer(void){return 25;}\n",
        "C",
    );
    call(
        &s,
        "CRTCMOD",
        &["MODULE(QGPL/HELP)", "SRCFILE(QGPL/OPTSRC)", "SRCMBR(CMOD)"],
    );
    key(&mut e, KeyCode::Char(' '));
    let before = count(&counter);
    key(&mut e, KeyCode::F(4));
    let v = view(&mut e, 80).0;
    check(
        "SEU metadata79 prompt exposes include module listing fields at80x24 without saving",
        [
            "INCSRCFILE",
            "INCSRCMBR",
            "MODULE",
            "OUTPUT",
            "OUTQ",
            "SRCFILE",
            "SRCMBR",
        ]
        .iter()
        .all(|x| v.contains(x))
            && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN
            && count(&counter) == before,
    );
    let mut labels = Vec::new();
    for _ in 0..12 {
        labels.push(view(&mut e, 80).1);
        key(&mut e, KeyCode::Tab);
    }
    check(
        "source file/member fields stay visible but cannot receive editing focus",
        !labels.iter().any(|x| x == "SRCFILE" || x == "SRCMBR"),
    );
    field(&mut e, "INCSRCFILE", "QGPL/OPTSRC");
    key(&mut e, KeyCode::Enter);
    check(
        "invalid include pair is refused before source save or compiler invocation",
        view(&mut e, 80).0.contains("required together")
            && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN
            && count(&counter) == before,
    );
    key(&mut e, KeyCode::F(12));
    check(
        "cancel returns same unsaved SEU buffer and undo state",
        view(&mut e, 80).0.contains("Modified") && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN,
    );
    key(&mut e, KeyCode::F(4));
    field(&mut e, "OUTPUT", "*PRINT");
    key(&mut e, KeyCode::Enter);
    check(
        "PRINT enum accepts metadata description but requires explicit OUTQ before save",
        view(&mut e, 80).0.contains("requires explicit OUTQ")
            && count(&counter) == before
            && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN,
    );
    key(&mut e, KeyCode::F(12));
    key(&mut e, KeyCode::F(4));
    field(&mut e, "REPLACE", "INVALID");
    key(&mut e, KeyCode::Enter);
    check(
        "invalid enum retains prompt without source write",
        view(&mut e, 80).0.contains("CPF0002") && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN,
    );
    field(&mut e, "REPLACE", "*YES");
    field(&mut e, "TEXT", "'unterminated");
    key(&mut e, KeyCode::Enter);
    check(
        "malformed CL quoting is refused before source write and compile",
        view(&mut e, 80).0.contains("CPF0006")
            && read(&s, "QGPL/OPTSRC", "MAIN") == MAIN
            && count(&counter) == before,
    );
    key(&mut e, KeyCode::F(12));
    key(&mut e, KeyCode::F(4));
    options(&mut e, "QGPL/FROMSEU");
    field(&mut e, "TEXT", "'Prompted description'");
    key(&mut e, KeyCode::Enter);
    check(
        "SEU saves modified source then compiles native C include plus catalog module exactly once",
        view(&mut e, 132).0.contains("Program created:")
            && count(&counter) == before + 1
            && read(&s, "QGPL/OPTSRC", "MAIN") == format!(" {MAIN}"),
    );
    check(
        "prompted SEU artifact executes module and include in caller job",
        call(&s, "CALL", &["PGM(QGPL/FROMSEU)"])
            .message
            .contains("OPTIONS-42")
            && s.snapshot().runtime_job_id == job,
    );
    let pgm = root.join("QGPL/FROMSEU");
    let manifest = l400::storage::read_string_attr(&pgm, "user.l400.toolchain.manifest")
        .unwrap()
        .unwrap();
    check(
        "collector captures declared input and module while TEXT remains caller description",
        manifest.contains("QGPL/OPTSRC(H)")
            && manifest.contains("QGPL/HELP")
            && l400::storage::read_string_attr(&pgm, "user.l400.text")
                .unwrap()
                .as_deref()
                == Some("Prompted description"),
    );
    let listed = call(&s, "WRKSPLF", &["OUTQ(QUSRSYS/QPRINT)"]);
    check(
        "one explicit PRINT creates one retained held compilation listing",
        listed.tables[0].rows.len() == 1 && listed.tables[0].rows[0][8].as_deref() == Some("Held"),
    );
    if mode == "disconnect" {
        let mut e = editor(&s, "OPTSRC", "MAIN");
        key(&mut e, KeyCode::Char(' '));
        key(&mut e, KeyCode::F(4));
        options(&mut e, "QGPL/FROMSEU");
        println!("READY-DISCONNECT");
        io::stdout().flush().unwrap();
        let mut go = String::new();
        io::stdin().read_line(&mut go).unwrap();
        let before = count(&counter);
        key(&mut e, KeyCode::Enter);
        check(
            "disconnected prompt confirmation refuses save compile reconnect and fallback",
            count(&counter) == before && view(&mut e, 80).0.contains("CPF0006"),
        );
        key(&mut e, KeyCode::F(12));
        check(
            "disconnected cancellation retains unsaved editor buffer",
            view(&mut e, 80).0.contains("Modified"),
        );
        return;
    }
    call(&s, "CRTSRCPF", &["FILE(QGPL/PDMSRC)"]);
    create(&s, "QGPL/PDMSRC", "PDMMAIN", MAIN, "C");
    let mut p = WrkMbrPdm::with_session("QGPL".into(), "PDMSRC".into(), s.clone());
    let before = count(&counter);
    key(&mut p, KeyCode::F(4));
    check(
        "PDM opens same metadata prompt for captured selected member",
        view(&mut p, 132).0.contains("INCSRCFILE") && count(&counter) == before,
    );
    key(&mut p, KeyCode::F(12));
    check(
        "PDM cancel retains member selection and does not compile",
        view(&mut p, 80).0.contains("PDMMAIN") && count(&counter) == before,
    );
    key(&mut p, KeyCode::F(4));
    options(&mut p, "QGPL/FROMPDM");
    key(&mut p, KeyCode::Enter);
    check(
        "PDM options compile C header/module/listing exactly once",
        view(&mut p, 80).0.contains("Program created:")
            && count(&counter) == before + 1
            && call(&s, "CALL", &["PGM(QGPL/FROMPDM)"])
                .message
                .contains("OPTIONS-42"),
    );
    create(
        &s,
        "QGPL/OPTSRC",
        "CLMAIN",
        "PGM\nSNDPGMMSG MSG('OPTIONS-CL')\nENDPGM\n",
        "CLP",
    );
    let mut cl = editor(&s, "OPTSRC", "CLMAIN");
    key(&mut cl, KeyCode::F(4));
    field(&mut cl, "INCSRCFILE", "QGPL/OPTSRC");
    field(&mut cl, "INCSRCMBR", "H");
    let before = count(&counter);
    key(&mut cl, KeyCode::Enter);
    check(
        "unsupported CL include combination is refused without compiler",
        view(&mut cl, 80).0.contains("CL programs") && count(&counter) == before,
    );
    field(&mut cl, "INCSRCFILE", "");
    field(&mut cl, "INCSRCMBR", "");
    field(&mut cl, "OUTPUT", "*PRINT");
    field(&mut cl, "OUTQ", "QUSRSYS/QPRINT");
    key(&mut cl, KeyCode::Enter);
    check(
        "CL listing prompt compiles and executes in same runtime",
        view(&mut cl, 80).0.contains("Program created:")
            && count(&counter) == before + 1
            && call(&s, "CALL", &["PGM(QGPL/CLMAIN)"])
                .message
                .contains("OPTIONS-CL"),
    );
    create(
        &s,
        "QGPL/OPTSRC",
        "CPY",
        "01 RESULT pic 99 value 42.\n",
        "CBL",
    );
    create(
        &s,
        "QGPL/OPTSRC",
        "CBLMAIN",
        "identification division.\nprogram-id. optcbl.\ndata division.\nworking-storage section.\ncopy \"CPY\".\nprocedure division.\n display \"OPTIONS-CBL-\" RESULT\n goback.\n",
        "CBL",
    );
    let mut cbl = editor(&s, "OPTSRC", "CBLMAIN");
    key(&mut cbl, KeyCode::F(4));
    field(&mut cbl, "INCSRCFILE", "QGPL/OPTSRC");
    field(&mut cbl, "INCSRCMBR", "CPY");
    field(&mut cbl, "MODULE", "QGPL/HELP");
    field(&mut cbl, "SRCFMT", "*FREE");
    field(&mut cbl, "OUTPUT", "*PRINT");
    field(&mut cbl, "OUTQ", "QUSRSYS/QPRINT");
    let before = count(&counter);
    key(&mut cbl, KeyCode::Enter);
    check(
        "COBOL COPY module format and held listing work through shared prompt",
        view(&mut cbl, 80).0.contains("Program created:")
            && count(&counter) == before + 1
            && call(&s, "CALL", &["PGM(QGPL/CBLMAIN)"])
                .message
                .contains("OPTIONS-CBL-42"),
    );
    create(
        &s,
        "QGPL/OPTSRC",
        "SAFE",
        "int main(void){return 0;}\n",
        "C",
    );
    let command = root.join("QSYS/CRTPGM");
    let schema = l400::storage::read_string_attr(&command, "user.l400.cmd.schema")
        .unwrap()
        .unwrap();
    let mut e = editor(&s, "OPTSRC", "SAFE").with_read_only(true);
    let before = count(&counter);
    key(&mut e, KeyCode::F(4));
    check(
        "read-only rejects compiler options without action",
        view(&mut e, 80).0.contains("read only") && count(&counter) == before,
    );
    for phase in ["open", "confirm"] {
        let mut e = editor(&s, "OPTSRC", "SAFE");
        key(&mut e, KeyCode::Char(' '));
        if phase == "confirm" {
            key(&mut e, KeyCode::F(4));
        }
        set_attr(&command, "user.l400.cmd.schema", "78");
        let before = count(&counter);
        key(
            &mut e,
            if phase == "open" {
                KeyCode::F(4)
            } else {
                KeyCode::Enter
            },
        );
        let v = view(&mut e, 80).0;
        set_attr(&command, "user.l400.cmd.schema", &schema);
        check(
            &format!("synthetic stale CMD rejected on {phase} before save or compilation"),
            v.contains("definition differs")
                && count(&counter) == before
                && read(&s, "QGPL/OPTSRC", "SAFE") == "int main(void){return 0;}\n",
        );
        if phase == "confirm" {
            key(&mut e, KeyCode::F(12));
        }
        check(
            &format!("{phase} CMD rejection retains original unsaved buffer"),
            view(&mut e, 80).0.contains("Modified"),
        );
    }
    let mut e = editor(&s, "OPTSRC", "SAFE");
    key(&mut e, KeyCode::Char(' '));
    key(&mut e, KeyCode::F(4));
    write(&s, "QGPL/OPTSRC", "SAFE", "int main(void){return 1;}\n");
    let before = count(&counter);
    key(&mut e, KeyCode::Enter);
    check(
        "concurrent source revision prevents prompt save/compile",
        view(&mut e, 80).0.contains("Source changed")
            && count(&counter) == before
            && read(&s, "QGPL/OPTSRC", "SAFE") == "int main(void){return 1;}\n",
    );
    key(&mut e, KeyCode::F(12));
    check(
        "stale prompt cancellation never overwrites unsaved buffer",
        view(&mut e, 80).0.contains("Modified"),
    );
    let mut e = editor(&s, "OPTSRC", "SAFE");
    key(&mut e, KeyCode::Char(' '));
    key(&mut e, KeyCode::F(4));
    let file = root.join("QGPL/OPTSRC");
    let owner = l400::storage::read_string_attr(&file, "user.l400.owner")
        .unwrap()
        .unwrap();
    let uid = l400::storage::read_string_attr(&file, "user.l400.owner_uid")
        .unwrap()
        .unwrap();
    set_attr(&file, "user.l400.owner", "SYNTHETICOWNER");
    set_attr(&file, "user.l400.owner_uid", "4294967294");
    let before = count(&counter);
    key(&mut e, KeyCode::Enter);
    let v = view(&mut e, 80).0;
    set_attr(&file, "user.l400.owner", &owner);
    set_attr(&file, "user.l400.owner_uid", &uid);
    check(
        "synthetic source authority revocation rejects confirmation before save",
        v.contains("CPF0006")
            && count(&counter) == before
            && read(&s, "QGPL/OPTSRC", "SAFE") == "int main(void){return 1;}\n",
    );
    let prior = fs::read(&pgm).unwrap();
    write(
        &s,
        "QGPL/OPTSRC",
        "MAIN",
        "#error deliberate prompt fixture\nint main(void){return 0;}\n",
    );
    let mut e = editor(&s, "OPTSRC", "MAIN");
    key(&mut e, KeyCode::F(4));
    options(&mut e, "QGPL/FROMSEU");
    let before = count(&counter);
    key(&mut e, KeyCode::Enter);
    check(
        "actual prompted compiler failure preserves old useful PGM without retries",
        count(&counter) == before + 1
            && fs::read(&pgm).unwrap() == prior
            && !s.source_diagnostics().is_empty()
            && call(&s, "CALL", &["PGM(QGPL/FROMSEU)"])
                .message
                .contains("OPTIONS-42"),
    );
    key(&mut e, KeyCode::F(15));
    check(
        "prompted failure returns to authenticated D07Y source navigation",
        view(&mut e, 80).0.contains("line 1"),
    );
    let listed = call(&s, "WRKSPLF", &["OUTQ(QUSRSYS/QPRINT)"]);
    check(
        "all explicit success/error listings remain held and same job",
        listed.tables[0].rows.len() == 5
            && listed.tables[0]
                .rows
                .iter()
                .all(|r| r[8].as_deref() == Some("Held") && r[5] == s.snapshot().runtime_job_id),
    );
}
