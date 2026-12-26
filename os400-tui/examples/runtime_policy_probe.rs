//! Actual bound-session runtime policy query/render and no ambient loader/CLI fallback.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, dsp_policy::DspPolicy},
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
fn main() {
    assert!(std::env::var_os("L400_RUNTIME_SOCKET").is_none());
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap();
    let absent = args.next().unwrap();
    let session = SessionContext::with_runtime(std::process::id() as u64, endpoint.into());
    session.execute_runtime("SESSION", &[]).unwrap();
    let job = session.snapshot().runtime_job_id;
    let query = "DSPPOLICY SCOPE(*RUNTIME)";
    let mut view = DspPolicy::with_command(Some(query), session.clone());
    let first = render(&mut view, 132);
    assert!(
        first.contains("Configured runtime policy")
            && first.contains("BATCH_ADMISSION_HOST_SECONDS: 45"),
        "{first}"
    );
    let mut all = first;
    for _ in 0..10 {
        view.handle_key(KeyEvent::from(KeyCode::PageDown));
        all.push_str(&render(&mut view, 132));
    }
    assert!(all.contains("KERNEL_GUARD: NOT_CONFIGURED"), "{all}");
    assert!(!all.contains("POLICY-FORGED-FULL") && !all.contains("Expected eBPF v1.0"));
    let prompt = view.handle_key(KeyEvent::from(KeyCode::F(4)));
    assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
    assert_eq!(prompt.data.as_deref(), Some(query));
    view.handle_key(KeyEvent::from(KeyCode::F(5)));
    assert!(render(&mut view, 80).contains("Configured runtime policy"));
    assert_eq!(session.snapshot().runtime_job_id, job);
    let mut dead = DspPolicy::with_command(
        Some(query),
        SessionContext::with_runtime(999, absent.into()),
    );
    assert!(!render(&mut dead, 132).contains("Configured runtime policy"));
    println!(
        "PASS policy bound-session132/80, actual host45, unconfigured kernel guard, F4/F5 and dead transport no fallback"
    );
}
