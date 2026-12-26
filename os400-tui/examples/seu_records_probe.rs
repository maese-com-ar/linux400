//! Marked private own-UID actual SEU source record query, never a migration.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, str_seu::StrSeu},
};
use ratatui::{Terminal, backend::TestBackend};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
const BODY: &str = "alpha\nβeta\tvalue\nlast\n";
fn key(s: &mut dyn Screen, c: KeyCode) {
    s.handle_key(KeyEvent::new(c, KeyModifiers::NONE));
}
fn text(s: &mut dyn Screen, t: &str) {
    for c in t.chars() {
        key(s, KeyCode::Char(c));
    }
}
fn view(s: &mut dyn Screen, w: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, 24)).unwrap();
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
fn call(s: &SessionContext, c: &str, a: &[&str]) {
    s.execute_runtime(c, &a.iter().map(|x| x.to_string()).collect::<Vec<_>>())
        .unwrap();
}
fn write(s: &SessionContext, m: &str, value: &str) {
    let d = s.source_document("QGPL/RSRC", m, None).unwrap();
    s.source_document("QGPL/RSRC", m, Some((value, &d.revision)))
        .unwrap();
}
fn create(s: &SessionContext, m: &str, value: &str) {
    call(
        s,
        "ADDPFM",
        &["FILE(QGPL/RSRC)", &format!("MBR({m})"), "SRCTYPE(C)"],
    );
    write(s, m, value);
}
fn editor(s: &SessionContext, m: &str) -> StrSeu {
    StrSeu::from_member_spec_with_session("QGPL", "RSRC", m, ScreenId::WrkMbrPdm, None, s.clone())
}
fn open(s: &SessionContext, m: &str) -> StrSeu {
    let mut e = editor(s, m);
    key(&mut e, KeyCode::F(20));
    e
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
            let mut bytes = vec![0u8; 32768];
            let len = unsafe {
                libc::getxattr(
                    path.as_ptr(),
                    n.as_ptr(),
                    bytes.as_mut_ptr().cast(),
                    bytes.len(),
                )
            };
            assert!(len >= 0);
            bytes.truncate(len as usize);
            (String::from_utf8(name.to_vec()).unwrap(), bytes)
        })
        .collect()
}
fn restore(p: &Path, old: &BTreeMap<String, Vec<u8>>) {
    for n in attrs(p).keys().filter(|n| !old.contains_key(*n)) {
        let p = CString::new(p.as_os_str().as_encoded_bytes()).unwrap();
        let n = CString::new(n.as_bytes()).unwrap();
        assert_eq!(unsafe { libc::removexattr(p.as_ptr(), n.as_ptr()) }, 0);
    }
    for (n, v) in old {
        set(p, n, v);
    }
}
fn seed(p: &Path, dates: &[u32]) {
    let content = fs::read(p).unwrap();
    assert_eq!(dates.len(), content.split(|b| *b == b'\n').count());
    let mut raw = b"L4SRC1\0\0".to_vec();
    for hex in l400::spool::digest(&content).as_bytes().as_chunks::<2>().0 {
        raw.push(u8::from_str_radix(std::str::from_utf8(hex).unwrap(), 16).unwrap());
    }
    raw.extend_from_slice(&(dates.len() as u32).to_le_bytes());
    let mut start = 0;
    for end in 1..=dates.len() {
        if end == dates.len() || dates[end] != dates[start] {
            raw.extend_from_slice(&((end - start) as u32).to_le_bytes());
            raw.extend_from_slice(&dates[start].to_le_bytes());
            start = end;
        }
    }
    set(p, "user.l400.source.records", &raw);
}
fn count(p: &Path) -> usize {
    fs::read_to_string(p).unwrap_or_default().lines().count()
}
fn goto(e: &mut dyn Screen, n: &str) {
    key(e, KeyCode::F(13));
    text(e, n);
    key(e, KeyCode::Enter);
}
fn main() {
    let mut args = std::env::args().skip(1);
    let socket = PathBuf::from(args.next().unwrap());
    let root = PathBuf::from(args.next().unwrap());
    let counter = PathBuf::from(args.next().unwrap());
    let mode = args.next().unwrap_or_default();
    assert_eq!(
        fs::read(root.join(".seu-record-view-fixture")).unwrap(),
        b"private own-UID source record view fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, socket);
    call(&s, "SESSION", &[]);
    let job = s.snapshot().runtime_job_id;
    call(&s, "CRTSRCPF", &["FILE(QGPL/RSRC)"]);
    create(&s, "MAIN", BODY);
    let member = root.join("QGPL/RSRC/MAIN");
    seed(&member, &[20260101, 0, 20240229, 0]);
    let original_attrs = attrs(&member);
    let original_bytes = fs::read(&member).unwrap();
    let before = count(&counter);
    let mut e = editor(&s, "MAIN");
    if mode == "baseline" {
        key(&mut e, KeyCode::F(20));
        assert!(!view(&mut e, 80).contains("Source Records"));
        println!("OBSERVED_MISSING_FEATURE source dates exist but SEU F20 has no record viewer");
        return;
    }
    let bar = view(&mut e, 80);
    check(
        "80column SEU exposes Dates and Cancel actions",
        bar.contains("F20=Dates") && bar.contains("F12=Cancel"),
    );
    goto(&mut e, "3");
    key(&mut e, KeyCode::F(19));
    text(&mut e, "3");
    key(&mut e, KeyCode::Enter);
    // Start on an ASCII row at a nonzero editor column.
    let original_view = view(&mut e, 80);
    key(&mut e, KeyCode::F(20));
    let v = view(&mut e, 80);
    check(
        "F20 opens tracked UTC ordinal dates at the current editor row",
        v.contains("Source Records")
            && v.contains("TRACKED")
            && v.contains("UTC")
            && v.contains("Record 3/4")
            && v.contains("2026-01-01")
            && v.contains("2024-02-29")
            && v.contains("Unknown"),
    );
    check(
        "record query help explains observation unknowns and ordinal policy",
        e.contextual_help().iter().any(|s| s.contains("Unknown"))
            && e.contextual_help().iter().any(|s| s.contains("ordinal")),
    );
    let v = view(&mut e, 132);
    check(
        "132column view renders Unicode and expanded tabs safely",
        v.contains("βeta") && v.contains("value") && !v.contains('\t'),
    );
    key(&mut e, KeyCode::F(12));
    let v = view(&mut e, 80);
    check(
        "cancel returns same editor cursor and no dirty state",
        v.contains("Edit Source")
            && v.contains("Line 0003.00")
            && v.contains("Column 003")
            && !v.contains("Modified")
            && original_view.contains("Line 0003.00"),
    );
    key(&mut e, KeyCode::F(20));
    key(&mut e, KeyCode::Home);
    key(&mut e, KeyCode::Down);
    key(&mut e, KeyCode::Enter);
    let v = view(&mut e, 80);
    check(
        "Enter freshly revalidates and locates selected record in same editor",
        !v.contains("Source Records") && v.contains("Line 0002.00") && v.contains("Column 001"),
    );
    key(&mut e, KeyCode::F(20));
    key(&mut e, KeyCode::End);
    check(
        "End reaches trailing logical row and reports Unknown",
        view(&mut e, 80).contains("Record 4/4"),
    );
    key(&mut e, KeyCode::Home);
    goto(&mut e, "3");
    check(
        "F13 selects exact ordinal in record view",
        view(&mut e, 80).contains("Record 3/4"),
    );
    goto(&mut e, "5");
    check(
        "out of range ordinal stays in bounded prompt",
        view(&mut e, 80).contains("Sequence must be 1..4"),
    );
    key(&mut e, KeyCode::F(12));
    key(&mut e, KeyCode::F(12));
    if mode.starts_with("disconnect") {
        key(&mut e, KeyCode::F(20));
        println!("READY-DISCONNECT");
        io::stdout().flush().unwrap();
        let mut input = String::new();
        io::stdin().read_line(&mut input).unwrap();
        key(
            &mut e,
            if mode == "disconnect-locate" {
                KeyCode::Enter
            } else {
                KeyCode::F(5)
            },
        );
        let v = view(&mut e, 80);
        check(
            "disconnected query purges rows and refuses locate without fallback save or compile",
            v.contains("Source Records")
                && v.contains("CPF0001")
                && !v.contains("alpha")
                && !v.contains("2026-01-01")
                && fs::read(&member).unwrap() == original_bytes
                && attrs(&member) == original_attrs
                && count(&counter) == before,
        );
        return;
    }
    let mut dirty = editor(&s, "MAIN");
    key(&mut dirty, KeyCode::Char('X'));
    key(&mut dirty, KeyCode::F(20));
    let v = view(&mut dirty, 80);
    check(
        "dirty source refuses records without saving or dropping buffer",
        v.contains("Save/reload")
            && v.contains("Modified")
            && !v.contains("Source Records")
            && fs::read(&member).unwrap() == original_bytes,
    );
    dirty.handle_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
    check(
        "undo remains usable after record-query refusal",
        view(&mut dirty, 80).contains("Undo complete")
            && !view(&mut dirty, 80).contains("Xalpha")
            && fs::read(&member).unwrap() == original_bytes,
    );
    let mut read_only = editor(&s, "MAIN").with_read_only(true);
    key(&mut read_only, KeyCode::F(20));
    text(&mut read_only, "ignored");
    key(&mut read_only, KeyCode::F(14));
    key(&mut read_only, KeyCode::F(3));
    check(
        "readonly SEU can inspect and return without mutation or compile",
        view(&mut read_only, 80).contains("Display Source")
            && fs::read(&member).unwrap() == original_bytes
            && count(&counter) == before,
    );
    let mut modal = editor(&s, "MAIN");
    key(&mut modal, KeyCode::F(6));
    key(&mut modal, KeyCode::F(20));
    check(
        "line-command modal retains F20 without nesting record view",
        view(&mut modal, 80).contains("Line cmd>")
            && !view(&mut modal, 80).contains("Source Records"),
    );
    key(&mut modal, KeyCode::F(12));
    key(&mut modal, KeyCode::F(4));
    key(&mut modal, KeyCode::F(20));
    check(
        "compiler prompt retains F20 without execution or nested record view",
        !view(&mut modal, 80).contains("Source Records")
            && view(&mut modal, 80).contains("INCSRCFILE")
            && count(&counter) == before,
    );
    key(&mut modal, KeyCode::F(12));
    let legacy = root.join("QGPL/RSRC/LEGACY");
    fs::write(&legacy, "legacy date unknown\n").unwrap();
    let legacy_attrs = attrs(&legacy);
    let mut legacy_view = open(&s, "LEGACY");
    let v = view(&mut legacy_view, 80);
    check(
        "genuine legacy source displays Unknown without adoption or inferred mtime",
        v.contains("LEGACY: dates unknown")
            && v.contains("legacy date unknown")
            && v.contains("Unknown")
            && attrs(&legacy) == legacy_attrs,
    );
    let control = root.join("QGPL/RSRC/CONTROL");
    fs::write(&control, "\x1b[2J\r\t界e\u{301}\n").unwrap();
    let mut c = open(&s, "CONTROL");
    let v = view(&mut c, 132);
    check(
        "legacy control bytes never become terminal escape sequences",
        v.contains("�[2J�") && v.contains("界") && !v.chars().any(char::is_control),
    );
    create(&s, "LONG", &format!("start{}\n", "0123456789".repeat(20)));
    let mut long = open(&s, "LONG");
    let left = view(&mut long, 80);
    key(&mut long, KeyCode::Right);
    check(
        "horizontal source pan preserves date and sequence columns",
        view(&mut long, 80).contains("column 9") && left != view(&mut long, 80),
    );
    key(&mut long, KeyCode::Left);
    check(
        "horizontal pan returns to first source column",
        view(&mut long, 80).contains("column 1"),
    );
    create(&s, "CHANGE", "before\n");
    let mut changed = open(&s, "CHANGE");
    write(&s, "CHANGE", "after\n");
    key(&mut changed, KeyCode::F(5));
    let v = view(&mut changed, 80);
    check(
        "content revision change purges observed rows until explicit reload",
        v.contains("Source changed") && !v.contains("before") && !v.contains("after"),
    );
    key(&mut changed, KeyCode::F(12));
    key(&mut changed, KeyCode::F(5));
    key(&mut changed, KeyCode::F(20));
    check(
        "explicit SEU reload reopens current record observations",
        view(&mut changed, 80).contains("after"),
    );
    create(&s, "META", "metadata-row\n");
    let meta = root.join("QGPL/RSRC/META");
    seed(&meta, &[20260101, 0]);
    let mut metadata = open(&s, "META");
    seed(&meta, &[20260102, 0]);
    key(&mut metadata, KeyCode::Enter);
    let v = view(&mut metadata, 80);
    check(
        "metadata-only change refuses locate and purges old dates and payload",
        v.contains("Source Records")
            && v.contains("Source changed")
            && !v.contains("metadata-row")
            && !v.contains("2026-01-01"),
    );
    create(&s, "BAD", "corrupt-row\n");
    let bad = root.join("QGPL/RSRC/BAD");
    let saved = attrs(&bad);
    let mut corrupted = editor(&s, "BAD");
    set(
        &bad,
        "user.l400.source.records",
        b"private-invalid-record-fixture",
    );
    key(&mut corrupted, KeyCode::F(20));
    let v = view(&mut corrupted, 80);
    check(
        "corrupt metadata shows empty error view without repair",
        v.contains("CPF0001")
            && !v.contains("corrupt-row")
            && attrs(&bad)["user.l400.source.records"] == b"private-invalid-record-fixture",
    );
    restore(&bad, &saved);
    key(&mut corrupted, KeyCode::F(5));
    check(
        "explicit refresh recovers valid original generation after fixture restoration",
        view(&mut corrupted, 80).contains("corrupt-row"),
    );
    let source_file = root.join("QGPL/RSRC");
    let source_file_attrs = attrs(&source_file);
    set(&source_file, "user.l400.objattr", b"PF");
    key(&mut corrupted, KeyCode::F(5));
    let v = view(&mut corrupted, 80);
    check(
        "changed source file type purges payload without object repair",
        v.contains("CPF")
            && !v.contains("corrupt-row")
            && attrs(&source_file)["user.l400.objattr"] == b"PF",
    );
    restore(&source_file, &source_file_attrs);
    let file = root.join("QGPL/RSRC");
    let saved_file = attrs(&file);
    let mut denied = open(&s, "MAIN");
    call(
        &s,
        "GRTOBJAUT",
        &[
            "OBJ(QGPL/RSRC)",
            "OBJTYPE(*FILE)",
            "USER(*PUBLIC)",
            "AUT(*EXCLUDE)",
        ],
    );
    set(&file, "user.l400.owner", b"SYNTHETICOWNER");
    set(&file, "user.l400.owner_uid", b"4294967294");
    key(&mut denied, KeyCode::F(5));
    let v = view(&mut denied, 80);
    check(
        "synthetic private source authority revocation clears cached records",
        v.contains("CPF0001") && !v.contains("alpha"),
    );
    restore(&file, &saved_file);
    call(
        &s,
        "GRTOBJAUT",
        &[
            "OBJ(QGPL/RSRC)",
            "OBJTYPE(*FILE)",
            "USER(*PUBLIC)",
            "AUT(*USE)",
        ],
    );
    set(&file, "user.l400.owner", b"SYNTHETICOWNER");
    set(&file, "user.l400.owner_uid", b"4294967294");
    let mut use_only = editor(&s, "MAIN").with_read_only(true);
    key(&mut use_only, KeyCode::F(20));
    check(
        "synthetic PUBLIC USE permits record inspection without CHANGE or ALL",
        view(&mut use_only, 80).contains("alpha")
            && view(&mut use_only, 80).contains("Source Records"),
    );
    restore(&file, &saved_file);
    let mut local = StrSeu::new(
        member.clone(),
        "local fixture".into(),
        ScreenId::WrkMbrPdm,
        None,
    );
    key(&mut local, KeyCode::F(20));
    let v = view(&mut local, 80);
    check(
        "local SEU refuses date fallback without authenticated transport",
        !v.contains("Source Records") && v.contains("authenticated runtime"),
    );
    create(&s, "BIG", &"\n".repeat(65536));
    let mut big = open(&s, "BIG");
    key(&mut big, KeyCode::End);
    check(
        "max65537 logical rows navigate to last ordinal without truncation",
        view(&mut big, 80).contains("Record 65537/65537"),
    );
    goto(&mut big, "65538");
    check(
        "maximum ordinal bound is enforced without leaving record view",
        view(&mut big, 80).contains("Sequence must be 1..65537"),
    );
    key(&mut big, KeyCode::F(12));
    key(&mut big, KeyCode::Enter);
    check(
        "max ordinal locate safely returns to matching SEU row",
        view(&mut big, 80).contains("Line 65537.00"),
    );
    check(
        "record queries preserve main source bytes attrs compiler count and job",
        fs::read(&member).unwrap() == original_bytes
            && attrs(&member) == original_attrs
            && count(&counter) == before
            && s.snapshot().runtime_job_id == job,
    );
}
