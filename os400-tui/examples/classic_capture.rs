//! Reproducible terminal display captures, including cell attributes.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::SessionContext;
use os400_tui::screens::{Screen, with_screen_area_override};
use os400_tui::screens::{
    ScreenId, admin_views::AdminCommandView, pdm_browser::PdmBrowser, str_seu::StrSeu,
    wrk_mbr_pdm::WrkMbrPdm,
};
use os400_tui::screens::{cmd_line::CommandLine, main_menu::MainMenu, sign_on::SignOnScreen};
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use std::{fs, path::Path};

fn capture(
    screen: &mut dyn Screen,
    name: &str,
    width: u16,
    height: u16,
    output: &Path,
) -> anyhow::Result<()> {
    let mut terminal = Terminal::new(TestBackend::new(width, height))?;
    terminal.draw(|frame| {
        with_screen_area_override(Rect::new(0, 0, width, height - 1), || screen.render(frame))
    })?;
    let buffer = terminal.backend().buffer();
    let lines = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    fs::write(
        output.join(format!("{name}.txt")),
        format!("{}\n", lines.join("\n")),
    )?;
    let cells = (0..height).map(|y| (0..width).map(|x| {
        let cell = &buffer[(x,y)];
        serde_json::json!({"text": cell.symbol(), "fg": format!("{:?}", cell.fg), "bg": format!("{:?}", cell.bg), "underline": cell.modifier.contains(ratatui::style::Modifier::UNDERLINED)})
    }).collect::<Vec<_>>()).collect::<Vec<_>>();
    fs::write(
        output.join(format!("{name}.json")),
        serde_json::to_vec(&serde_json::json!({"width":width,"height":height,"cells":cells}))?,
    )?;
    Ok(())
}
fn main() -> anyhow::Result<()> {
    let destination = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "output/validation/classic-display".into());
    let output = Path::new(&destination);
    fs::create_dir_all(output)?;
    let session = SessionContext::new(std::process::id() as u64);
    capture(&mut SignOnScreen::new(), "sign-on-80x24", 80, 24, output)?;
    capture(
        &mut MainMenu::with_session(session.clone()),
        "main-80x24",
        80,
        24,
        output,
    )?;
    capture(
        &mut MainMenu::with_session(session.clone()),
        "main-132x27",
        132,
        27,
        output,
    )?;
    capture(
        &mut CommandLine::with_command(session, Some("CALL PGM(QGPL/HELLO)"), true),
        "prompt-80x24",
        80,
        24,
        output,
    )?;
    let root = tempfile::tempdir()?;
    unsafe {
        std::env::set_var("L400_ROOT", root.path());
    }
    let library = root.path().join("DEVLIB");
    fs::create_dir(&library)?;
    l400::object::catalog_object(&library, "*LIB", None, None)?;
    for (name, text) in [
        ("QCLSRC", "Control language sources"),
        ("QCSRC", "C sources"),
    ] {
        let file = library.join(name);
        fs::create_dir(&file)?;
        l400::object::catalog_object(&file, "*FILE", Some("SRC"), Some(text))?;
    }
    fs::write(
        library.join("QCLSRC/HELLO.CLP"),
        "PGM\nSNDPGMMSG MSG('Hello Linux/400')\nENDPGM\n",
    )?;
    let spool = root.path().join("spool");
    fs::create_dir(&spool)?;
    unsafe {
        std::env::set_var("L400_SPOOL_DIR", &spool);
    }
    fs::write(
        spool.join("QPRINT_000001"),
        "spool_version=1 status=READY job=DAILY user=QPGMR\nDaily operations report\nAll records processed\n",
    )?;
    l400::storage::write_string_attr(
        &spool.join("QPRINT_000001"),
        l400::L400_SPOOL_STATUS_ATTR,
        "HELD",
    )?;
    let session = SessionContext::new(std::process::id() as u64);
    for (width, height) in [(80, 24), (132, 27)] {
        let suffix = format!("{width}x{height}");
        let mut pdm = PdmBrowser::with_session(session.clone());
        pdm.handle_key(KeyEvent::from(KeyCode::Enter));
        capture(
            &mut pdm,
            &format!("pdm-files-{suffix}"),
            width,
            height,
            output,
        )?;
        let mut members =
            WrkMbrPdm::with_session("DEVLIB".into(), "QCLSRC".into(), session.clone());
        members.handle_key(KeyEvent::from(KeyCode::Char('5')));
        capture(
            &mut members,
            &format!("pdm-members-{suffix}"),
            width,
            height,
            output,
        )?;
        let mut editor =
            StrSeu::from_member_spec("DEVLIB", "QCLSRC", "HELLO.CLP", ScreenId::WrkMbrPdm, None);
        capture(&mut editor, &format!("seu-{suffix}"), width, height, output)?;
        editor.handle_key(KeyEvent::from(KeyCode::Char('X')));
        editor.handle_key(KeyEvent::from(KeyCode::F(12)));
        capture(
            &mut editor,
            &format!("seu-discard-{suffix}"),
            width,
            height,
            output,
        )?;
        let mut spools = AdminCommandView::spool_outq(None, session.clone());
        capture(
            &mut spools,
            &format!("spool-list-{suffix}"),
            width,
            height,
            output,
        )?;
        spools.handle_key(KeyEvent::from(KeyCode::Char('5')));
        spools.handle_key(KeyEvent::from(KeyCode::Enter));
        capture(
            &mut spools,
            &format!("spool-viewer-{suffix}"),
            width,
            height,
            output,
        )?;
    }
    Ok(())
}
