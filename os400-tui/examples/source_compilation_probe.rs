//! Real PDM/SEU compilation against a service configured with native compilers.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, str_seu::StrSeu, wrk_mbr_pdm::WrkMbrPdm},
};
use ratatui::{Terminal, backend::TestBackend};

fn key(screen: &mut dyn Screen, code: KeyCode) {
    screen.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}
fn rendered(screen: &mut dyn Screen) -> String {
    rendered_width(screen, 132)
}
fn rendered_width(screen: &mut dyn Screen, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 32)).unwrap();
    terminal.draw(|frame| screen.render(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}
fn main() {
    let socket = std::env::args().nth(1).expect("runtime socket");
    let session = SessionContext::with_runtime(std::process::id() as u64, socket.into());
    session.execute_runtime("SESSION", &[]).unwrap();
    let job = session.snapshot().runtime_job_id.clone();
    if std::env::args().nth(2).as_deref() == Some("--project-clone") {
        session
            .execute_runtime(
                "CPYOBJ",
                &[
                    "OBJ(QGPL/PROJECT)".into(),
                    "OBJTYPE(*FILE)".into(),
                    "TOOBJ(QGPL/TUIPROJ)".into(),
                ],
            )
            .unwrap();
        for width in [80, 132] {
            let mut pdm = WrkMbrPdm::with_session("QGPL".into(), "TUIPROJ".into(), session.clone());
            let shown = rendered_width(&mut pdm, width);
            assert!(
                shown.contains("CMAIN") && shown.contains("COBMAIN") && shown.contains("DRIVER"),
                "PDM cloned project{width}:{shown}"
            );
            // Compile the cloned CL driver; C/COBOL headers are selected
            // explicitly by the surrounding project workflow (D07D).
            key(&mut pdm, KeyCode::Down);
            key(&mut pdm, KeyCode::Down);
            key(&mut pdm, KeyCode::F(14));
            let shown = rendered_width(&mut pdm, width);
            assert!(
                shown.contains("Program created:"),
                "PDM clone compile{width}:{shown}"
            );
            let mut editor = StrSeu::from_member_spec_with_session(
                "QGPL",
                "TUIPROJ",
                "CMAIN",
                ScreenId::WrkMbrPdm,
                None,
                session.clone(),
            );
            let shown = rendered_width(&mut editor, width);
            assert!(shown.contains("VALUE.H"), "SEU clone{width}:{shown}");
        }
        let source = session
            .execute_runtime(
                "DSPOBJD",
                &["OBJ(QGPL/TUIPROJ)".into(), "OBJTYPE(*FILE)".into()],
            )
            .unwrap();
        assert!(!source.tables.is_empty());
        assert_eq!(session.snapshot().runtime_job_id, job);
        println!("PASS cloned SRC project PDM list/compile and SEU read80/132 samejob");
        return;
    }
    for (name, kind, source) in [
        ("NATIVEC", "C", "int main(void) { return 0; }\n"),
        ("NATIVECL", "CLP", "PGM\nENDPGM\n"),
        (
            "NATIVECBL",
            "CBL",
            "identification division.\nprogram-id. hello.\nprocedure division.\n stop run.\n",
        ),
    ] {
        session
            .execute_runtime("CRTSRCPF", &[format!("FILE(QTEMP/{kind})")])
            .unwrap();
        session
            .execute_runtime(
                "ADDPFM",
                &[
                    format!("FILE(QTEMP/{kind})"),
                    format!("MBR({name})"),
                    format!("SRCTYPE({kind})"),
                ],
            )
            .unwrap();
        let mut editor = StrSeu::from_member_spec_with_session(
            "QTEMP",
            kind,
            name,
            ScreenId::WrkMbrPdm,
            None,
            session.clone(),
        );
        for line in source.lines() {
            for character in line.chars() {
                key(&mut editor, KeyCode::Char(character));
            }
            key(&mut editor, KeyCode::Enter);
        }
        key(&mut editor, KeyCode::F(14));
        let screen = rendered(&mut editor);
        assert!(screen.contains("Program created:"), "{kind}: {screen}");
        let mut pdm = WrkMbrPdm::with_session("QTEMP".into(), kind.into(), session.clone());
        key(&mut pdm, KeyCode::F(14));
        let screen = rendered(&mut pdm);
        assert!(screen.contains("Program created:"), "{kind}: {screen}");
        session
            .execute_runtime("CHKOBJINT", &[format!("OBJ(QTEMP/{name})")])
            .unwrap();
        assert_eq!(session.snapshot().runtime_job_id, job);
        println!("PASS SEU save/compile and PDM recompile {kind} in the same job");
    }
}
