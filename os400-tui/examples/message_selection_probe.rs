//! Actual same-session selection/refresh/revalidation, with private fixture only.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, message_queue::MessageQueue},
};
use ratatui::{Terminal, backend::TestBackend};
fn render(screen: &mut dyn Screen, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 27)).unwrap();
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
    let query =
        format!("DSPMSG MSGQ(QGPL/SELECTQ) MSGKEY({number}) MSGTYPE(*INFO) ATTENDED(*NO) SEV(99)");
    let mut screen = MessageQueue::new(Some(&query), session.clone());
    for width in [80, 132] {
        let view = render(&mut screen, width);
        assert!(
            view.contains("MSGTYPE(*INFO) ATTENDED(*NO) SEV(99)") && view.contains("select-high"),
            "{view}"
        );
        key(&mut screen, KeyCode::F(5));
    }
    key(&mut screen, KeyCode::Char('5'));
    key(&mut screen, KeyCode::Enter);
    let detail = render(&mut screen, 132);
    assert!(
        detail.contains("Severity: 99") && detail.contains("select-high"),
        "{detail}"
    );
    key(&mut screen, KeyCode::F(12));
    session
        .execute_runtime(
            "L400ACKMSG",
            &[
                "MSGQ(QGPL/SELECTQ)".into(),
                format!("MSGKEY({number})"),
                "KEY(explicit-probe-peer-attendance)".into(),
            ],
        )
        .unwrap();
    key(&mut screen, KeyCode::Char('7'));
    key(&mut screen, KeyCode::Enter);
    let stopped = render(&mut screen, 132);
    assert!(
        !stopped.contains("select-high")
            && !stopped.contains("Mark attended and keep message/reply history?"),
        "{stopped}"
    );
    assert_eq!(session.snapshot().runtime_job_id, job);
    println!(
        "PASS actual DSPMSG selection80/132, detail/F5 same session; concurrent attendance stops UI action without extra confirmation"
    );
}
