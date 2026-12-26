//! Marked private own-UID fixture: real captured build inputs, never a symbol graph.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, str_seu::StrSeu, wrk_mbr_pdm::WrkMbrPdm},
};
use ratatui::{Terminal, backend::TestBackend};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
const MAIN: &str =
    "#include \"H\"\n#include <stdio.h>\nint main(void){printf(\"REF-%d\\n\",VALUE);return 0;}\n";
fn key(s: &mut dyn Screen, c: KeyCode) {
    s.handle_key(KeyEvent::new(c, KeyModifiers::NONE));
}
fn text(s: &mut dyn Screen, value: &str) {
    for c in value.chars() {
        key(s, KeyCode::Char(c));
    }
}
fn view(s: &mut dyn Screen, width: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(width, 24)).unwrap();
    t.draw(|f| s.render(f)).unwrap();
    t.backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn check(label: &str, ok: bool) {
    assert!(ok, "{label}");
    println!("PASS {label}");
    io::stdout().flush().unwrap();
}
fn call(s: &SessionContext, c: &str, a: &[&str]) -> l400::service::Response {
    s.execute_runtime(c, &a.iter().map(|v| v.to_string()).collect::<Vec<_>>())
        .unwrap()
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
fn open(s: &SessionContext, file: &str, m: &str) -> StrSeu {
    let mut e = editor(s, file, m);
    key(&mut e, KeyCode::F(7));
    e
}
fn filter(e: &mut dyn Screen, value: &str) {
    key(e, KeyCode::F(8));
    text(e, value);
    key(e, KeyCode::Enter);
}
fn count(p: &Path) -> usize {
    fs::read_to_string(p).unwrap_or_default().lines().count()
}
fn set(p: &Path, n: &str, v: &[u8]) {
    let p = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
    let n = CString::new(n).unwrap();
    assert_eq!(
        unsafe { libc::setxattr(p.as_ptr(), n.as_ptr(), v.as_ptr().cast(), v.len(), 0) },
        0
    );
}
fn attrs(p: &Path) -> BTreeMap<String, Vec<u8>> {
    let path = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
    let mut names = vec![0u8; 16384];
    let size = unsafe { libc::listxattr(path.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
    assert!(size >= 0);
    names[..size as usize]
        .split(|b| *b == 0)
        .filter(|n| !n.is_empty())
        .map(|name| {
            let n = CString::new(name).unwrap();
            let mut data = vec![0u8; 16384];
            let len = unsafe {
                libc::getxattr(
                    path.as_ptr(),
                    n.as_ptr(),
                    data.as_mut_ptr().cast(),
                    data.len(),
                )
            };
            assert!(len >= 0);
            data.truncate(len as usize);
            (String::from_utf8(name.to_vec()).unwrap(), data)
        })
        .collect()
}
fn restore(p: &Path, original: &BTreeMap<String, Vec<u8>>) {
    for name in attrs(p).keys().filter(|n| !original.contains_key(*n)) {
        let path = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
        let n = CString::new(name.as_bytes()).unwrap();
        assert_eq!(unsafe { libc::removexattr(path.as_ptr(), n.as_ptr()) }, 0);
    }
    for (n, v) in original {
        set(p, n, v);
    }
}
fn build(s: &SessionContext, name: &str, replace: bool) {
    let mut args = vec![
        format!("PGM(QGPL/{name})"),
        "SRCFILE(QGPL/REFSRC)".into(),
        "SRCMBR(MAIN)".into(),
        "INCSRCFILE(QGPL/HEADERS)".into(),
        "INCSRCMBR(H)".into(),
    ];
    if replace {
        args.push("REPLACE(*YES)".into());
    }
    s.execute_runtime("CRTPGM", &args).unwrap();
}
fn main() {
    let mut args = std::env::args().skip(1);
    let socket = PathBuf::from(args.next().unwrap());
    let root = PathBuf::from(args.next().unwrap());
    let counter = PathBuf::from(args.next().unwrap());
    let mode = args.next().unwrap_or_default();
    assert_eq!(
        fs::read(root.join(".source-reference-fixture")).unwrap(),
        b"private own-UID source reference fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, socket);
    call(&s, "SESSION", &[]);
    let job = s.snapshot().runtime_job_id;
    call(&s, "CRTSRCPF", &["FILE(QGPL/REFSRC)"]);
    create(&s, "QGPL/REFSRC", "MAIN", MAIN, "C");
    if mode == "baseline" {
        let mut e = editor(&s, "REFSRC", "MAIN");
        let mut p = WrkMbrPdm::with_session("QGPL".into(), "REFSRC".into(), s);
        key(&mut e, KeyCode::F(7));
        key(&mut p, KeyCode::F(7));
        assert!(
            !view(&mut e, 80).contains("Build References")
                && !view(&mut p, 80).contains("Build References")
        );
        println!("OBSERVED_MISSING_FEATURE PDM/SEU F7 has no source reference view");
        return;
    }
    call(&s, "CRTSRCPF", &["FILE(QGPL/HEADERS)"]);
    create(&s, "QGPL/HEADERS", "H", "#define VALUE 42\n", "C");
    build(&s, "RP1", false);
    build(&s, "RP2", false);
    let h = root.join("QGPL/HEADERS");
    let pgm = root.join("QGPL/RP1");
    let pgm_bytes = fs::read(&pgm).unwrap();
    let pgm_attrs = attrs(&pgm);
    let source_bytes = fs::read(h.join("H")).unwrap();
    let source_attrs = attrs(&h);
    let before = count(&counter);
    let rp2 = root.join("QGPL/RP2");
    let rp2_bytes = fs::read(&rp2).unwrap();
    let rp2_attrs = attrs(&rp2);
    let mut e = open(&s, "HEADERS", "H");
    let v = view(&mut e, 80);
    check(
        "SEU F7 shows two declared include references with MATCH at80x24",
        v.contains("Build References")
            && v.contains("QGPL/RP1")
            && v.contains("QGPL/RP2")
            && v.matches("MATCH").count() == 2
            && v.contains("2 direct refs"),
    );
    check(
        "genuine raw CLI legacy record is counted as incomplete without invented references",
        v.contains("1 without snapshots") && v.contains("PARTIAL"),
    );
    key(&mut e, KeyCode::Enter);
    let details = view(&mut e, 132);
    let sha = l400::spool::digest(b"#define VALUE 42\n");
    check(
        "132x24 details show exact captured and current hashes and identities without source payload",
        details.matches(&sha).count() == 2
            && details.contains("Captured file ID")
            && details.contains("Observed program SHA256")
            && !details.contains("#define"),
    );
    key(&mut e, KeyCode::Enter);
    filter(&mut e, "qgpl/rp2");
    let v = view(&mut e, 80);
    check(
        "explicit program filter narrows with canonical name",
        v.contains("QGPL/RP2") && !v.contains("QGPL/RP1") && v.contains("1 direct refs"),
    );
    filter(&mut e, "../SECRET");
    let v = view(&mut e, 80);
    check(
        "invalid pattern purges displayed rows before correction or cancel",
        v.contains("Program pattern>")
            && !v
                .chars()
                .skip(5 * 80)
                .take(14 * 80)
                .collect::<String>()
                .contains("QGPL/RP2")
            && v.contains("CPF0006"),
    );
    key(&mut e, KeyCode::F(12));
    filter(&mut e, "QGPL/RP*");
    check(
        "read-only references preserve source and program bytes attributes compiler count and job",
        fs::read(&pgm).unwrap() == pgm_bytes
            && attrs(&pgm) == pgm_attrs
            && fs::read(h.join("H")).unwrap() == source_bytes
            && attrs(&h) == source_attrs
            && count(&counter) == before
            && s.snapshot().runtime_job_id == job,
    );
    if mode == "disconnect" {
        println!("READY-DISCONNECT");
        io::stdout().flush().unwrap();
        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        key(&mut e, KeyCode::F(5));
        let v = view(&mut e, 80);
        check(
            "disconnected refresh purges references without fallback compile or source write",
            v.contains("CPF0001")
                && !v.contains("QGPL/RP1")
                && !v.contains("QGPL/RP2")
                && count(&counter) == before
                && fs::read(h.join("H")).unwrap() == source_bytes
                && fs::read(&pgm).unwrap() == pgm_bytes,
        );
        return;
    }
    let mut p = WrkMbrPdm::with_session("QGPL".into(), "HEADERS".into(), s.clone());
    key(&mut p, KeyCode::F(7));
    let v = view(&mut p, 80);
    check(
        "PDM selected member shares direct reference viewer and preserves selection on return",
        v.contains("QGPL/RP1") && v.contains("QGPL/RP2"),
    );
    key(&mut p, KeyCode::F(12));
    check(
        "PDM return restores same member list",
        view(&mut p, 80).contains("Work with Members"),
    );
    let mut modified = editor(&s, "HEADERS", "H");
    key(&mut modified, KeyCode::Char(' '));
    key(&mut modified, KeyCode::F(7));
    let v = view(&mut modified, 80);
    check(
        "unsaved SEU refuses references and preserves buffer without query save or compile",
        !v.contains("Build References")
            && v.contains("Save/reload")
            && v.contains("Modified")
            && count(&counter) == before,
    );
    write(&s, "QGPL/HEADERS", "H", "#define VALUE 43\n");
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "pinned source revision change purges old report until explicit reload",
        v.contains("Source changed") && !v.contains("QGPL/RP1"),
    );
    e = open(&s, "HEADERS", "H");
    check(
        "fresh source compares captured historical hashes without silent rebuilding",
        view(&mut e, 80).matches("CHANGED").count() == 2 && count(&counter) == before,
    );
    build(&s, "RP1", true);
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "explicit rebuild updates only rebuilt capture",
        v.matches("MATCH").count() == 1 && v.matches("CHANGED").count() == 1,
    );
    set(&h, "user.l400.id", b"synthetic-prior-file");
    key(&mut e, KeyCode::F(5));
    check(
        "source FILE_ID mutation invalidates pinned view",
        !view(&mut e, 80).contains("QGPL/RP1"),
    );
    e = open(&s, "HEADERS", "H");
    check(
        "fresh view labels old source identities PRIOR_FILE",
        view(&mut e, 80).matches("PRIOR_FILE").count() == 2,
    );
    restore(&h, &source_attrs);
    e = open(&s, "HEADERS", "H");
    let saved = attrs(&pgm);
    let bytes = fs::read(&pgm).unwrap();
    call(
        &s,
        "GRTOBJAUT",
        &[
            "OBJ(QGPL/RP1)",
            "OBJTYPE(*PGM)",
            "USER(*PUBLIC)",
            "AUT(*USE)",
        ],
    );
    set(&pgm, "user.l400.owner", b"SYNTHETICOWNER");
    set(&pgm, "user.l400.owner_uid", b"4294967294");
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "synthetic private USE visible program with denied ALL is unavailable and coverage PARTIAL",
        !v.contains("QGPL/RP1")
            && v.contains("QGPL/RP2")
            && v.contains("1 unavailable")
            && v.contains("PARTIAL"),
    );
    restore(&pgm, &saved);
    set(
        &pgm,
        "user.l400.toolchain.manifest",
        b"broken-private-fixture",
    );
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "corrupt program record is partial and never repaired",
        !v.contains("QGPL/RP1")
            && v.contains("PARTIAL")
            && attrs(&pgm)["user.l400.toolchain.manifest"] == b"broken-private-fixture"
            && fs::read(&pgm).unwrap() == bytes,
    );
    restore(&pgm, &saved);
    let cmd = root.join("QSYS/DSPPGM");
    let command_schema = attrs(&cmd)["user.l400.cmd.schema"].clone();
    set(&cmd, "user.l400.cmd.schema", b"78");
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "stale DSPPGM command purges all report rows without metadata repair",
        v.contains("CPF0001")
            && !v.contains("QGPL/RP2")
            && attrs(&cmd)["user.l400.cmd.schema"] == b"78",
    );
    set(&cmd, "user.l400.cmd.schema", &command_schema);
    call(
        &s,
        "GRTOBJAUT",
        &[
            "OBJ(QGPL/HEADERS)",
            "OBJTYPE(*FILE)",
            "USER(*PUBLIC)",
            "AUT(*EXCLUDE)",
        ],
    );
    set(&h, "user.l400.owner", b"SYNTHETICOWNER");
    set(&h, "user.l400.owner_uid", b"4294967294");
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "synthetic private current source authority revocation clears report",
        v.contains("CPF0001") && !v.contains("QGPL/RP2"),
    );
    restore(&h, &source_attrs);
    e = open(&s, "HEADERS", "H");
    set(&pgm, "user.l400.size", b"134217729");
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "observed catalog size admission budget refuses scan before program inspection",
        v.contains("exceed 128 MiB") && !v.contains("QGPL/RP2") && fs::read(&pgm).unwrap() == bytes,
    );
    restore(&pgm, &saved);
    for i in 0..31 {
        let path = root.join(format!("QGPL/CAP{i:02}"));
        fs::write(&path, b"private synthetic tagged catalog fixture").unwrap();
        for (n, v) in &saved {
            set(&path, n, v);
        }
        set(
            &path,
            "user.l400.id",
            format!("synthetic-cap-{i}").as_bytes(),
        );
        set(&path, "user.l400.size", b"39");
    }
    key(&mut e, KeyCode::F(5));
    let v = view(&mut e, 80);
    check(
        "more than32 visible programs fails without silent truncation",
        v.contains("More than 32") && !v.contains("QGPL/RP2"),
    );
    filter(&mut e, "QGPL/RP1");
    check(
        "explicit narrowing recovers references within observed scope",
        view(&mut e, 80).contains("QGPL/RP1") && view(&mut e, 80).contains("1 direct refs"),
    );
    for (kind, member, command, program, source) in [
        ("C", "PLAINC", "CRTPGM", "PC", "int main(void){return 0;}\n"),
        (
            "CLP",
            "PLAINCL",
            "CRTCLPGM",
            "PCL",
            "PGM\nSNDPGMMSG MSG('REF-CL')\nENDPGM\n",
        ),
        (
            "CBL",
            "PLAINCBL",
            "CRTCBLPGM",
            "PCB",
            "identification division.\nprogram-id. plain.\nprocedure division.\n display 'REF-COBOL'\n goback.\n",
        ),
    ] {
        create(&s, "QGPL/REFSRC", member, source, kind);
        call(
            &s,
            command,
            &[
                &format!("PGM(QGPL/{program})"),
                "SRCFILE(QGPL/REFSRC)",
                &format!("SRCMBR({member})"),
            ],
        );
        let mut plain = open(&s, "REFSRC", member);
        filter(&mut plain, &format!("QGPL/{program}"));
        let v = view(&mut plain, 80);
        check(
            &format!("plain authenticated {kind} captures main source without include or module"),
            v.contains("MATCH") && v.contains("1 direct refs"),
        );
        let response = call(&s, "CALL", &[&format!("PGM(QGPL/{program})")]);
        check(
            &format!("new captured {kind} remains executable in authenticated job"),
            response.code == "CPF0000",
        );
    }
    check(
        "reference queries did not mutate retained historical program",
        fs::read(&rp2).unwrap() == rp2_bytes && attrs(&rp2) == rp2_attrs,
    );
}
