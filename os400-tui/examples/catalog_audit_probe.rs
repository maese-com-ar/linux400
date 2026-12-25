//! Authenticated read-only catalog view and no ambient CLI fallback integration probe.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, admin_views::AdminCommandView},
};
use ratatui::{Terminal, backend::TestBackend};
fn render(screen: &mut dyn Screen, width: u16) -> String {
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
    assert!(std::env::var_os("L400_RUNTIME_SOCKET").is_none());
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap();
    let dead = args.next().unwrap();
    let session = SessionContext::with_runtime(std::process::id() as u64, endpoint.into());
    session.execute_runtime("SESSION", &[]).unwrap();
    let job = session.snapshot().runtime_job_id;
    let command = "DSPAUD SCOPE(*CATALOG) CMD(CHGOBJD) LIMIT(1)";
    let mut screen = AdminCommandView::policy_audit(Some(command), session.clone());
    let text = render(&mut screen, 132);
    assert!(
        text.contains("Completed catalog changes")
            && text.contains("Command: CHGOBJD")
            && text.contains("QGPL/AUDITOBJ"),
        "{text}"
    );
    assert!(!text.contains("SECRET-AUDIT-TEXT") && !text.contains(".catalog-stage"));
    let prompt = screen.handle_key(KeyEvent::from(KeyCode::F(4)));
    assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
    assert_eq!(prompt.data.as_deref(), Some(command));
    screen.handle_key(KeyEvent::from(KeyCode::F(5)));
    assert!(render(&mut screen, 80).contains("Completed catalog changes"));
    assert_eq!(session.snapshot().runtime_job_id, job);
    let dead_session = SessionContext::with_runtime(999, dead.into());
    let mut failure = AdminCommandView::policy_audit(Some("DSPAUD"), dead_session);
    let text = render(&mut failure, 132);
    assert!(!text.contains("Completed catalog changes"));
    println!(
        "PASS bound runtime query/render132/80, F4/F5 same-session and dead transport without ambient CLI fallback"
    );
}
