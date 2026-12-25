//! Actual same-session message severity list/detail query, without receipt effects.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, message_queue::MessageQueue},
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
        .map(|c| c.symbol())
        .collect()
}
fn key(screen: &mut dyn Screen, code: KeyCode) {
    screen.handle_key(KeyEvent::from(code));
}
fn main() {
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap();
    let number = args.next().unwrap();
    assert!(std::env::var_os("L400_RUNTIME_SOCKET").is_none());
    let session = SessionContext::with_runtime(std::process::id() as u64, endpoint.into());
    session.execute_runtime("SESSION", &[]).unwrap();
    let job = session.snapshot().runtime_job_id;
    let query = format!("DSPMSG MSGQ(QGPL/SEVQ) MSGKEY({number})");
    let mut screen = MessageQueue::new(Some(&query), session.clone());
    let list = render(&mut screen, 132);
    assert!(
        list.contains("Sev") && list.contains("severe-detail"),
        "{list}"
    );
    key(&mut screen, KeyCode::Char('5'));
    key(&mut screen, KeyCode::Enter);
    let detail = render(&mut screen, 132);
    assert!(
        detail.contains("Severity: 99") && detail.contains("severe-detail"),
        "{detail}"
    );
    key(&mut screen, KeyCode::F(12));
    key(&mut screen, KeyCode::F(5));
    key(&mut screen, KeyCode::Char('5'));
    key(&mut screen, KeyCode::Enter);
    let small = render(&mut screen, 80);
    assert!(small.contains("Severity: 99"), "{small}");
    assert_eq!(session.snapshot().runtime_job_id, job);
    println!(
        "PASS message SEV99 list/detail132/80, F5 same-session and no receipt or consume effects"
    );
}
