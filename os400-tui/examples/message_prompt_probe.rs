//! Actual F4 read-only operator flow with a shared authenticated private session.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, cmd_line::CommandLine, message_queue::MessageQueue},
};
use ratatui::{Terminal, backend::TestBackend};
use std::collections::BTreeMap;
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
fn key(screen: &mut dyn Screen, code: KeyCode) -> os400_tui::screens::ScreenResult {
    screen.handle_key(KeyEvent::from(code))
}
fn fields(command: &str) -> BTreeMap<String, String> {
    let tokens = l400::cl::tokenize(command).unwrap();
    l400::cl::parse_fields(&tokens[1..].join(" ")).unwrap()
}
fn main() {
    let mut args = std::env::args().skip(1);
    let endpoint = args.next().unwrap();
    let number = args.next().unwrap();
    let dead = args.next().as_deref() == Some("--dead");
    assert!(std::env::var_os("L400_RUNTIME_SOCKET").is_none());
    let session = SessionContext::with_runtime(std::process::id() as u64, endpoint.into());
    let query =
        format!("DSPMSG MSGQ(QGPL/PROMPTQ) MSGKEY({number}) MSGTYPE(*INFO) ATTENDED(*NO) SEV(99)");
    let mut checks = vec![];
    if dead {
        assert!(session.execute_runtime("SESSION", &[]).is_err());
        let mut view = MessageQueue::new(Some(&query), session.clone());
        let prompt = key(&mut view, KeyCode::F(4));
        assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
        let mut form = CommandLine::with_command(session.clone(), prompt.data.as_deref(), true);
        let route = key(&mut form, KeyCode::Enter);
        assert_eq!(route.next, Some(ScreenId::MessageQueue));
        let mut failed = MessageQueue::new(route.data.as_deref(), session);
        let text = render(&mut failed, 132);
        assert!(
            !text.contains("FAKE_LOCAL_PROMPT_BODY") && !text.contains("prompt-high"),
            "{text}"
        );
        checks.push("bound dead endpoint cannot load local canary through F4 or submitted query");
    } else {
        session.execute_runtime("SESSION", &[]).unwrap();
        let job = session.snapshot().runtime_job_id;
        let mut view = MessageQueue::new(Some(&query), session.clone());
        let prompt = key(&mut view, KeyCode::F(4));
        assert_eq!(prompt.next, Some(ScreenId::CommandPrompt));
        let args = fields(prompt.data.as_deref().unwrap());
        assert_eq!(args.len(), 5);
        for (key, value) in [
            ("MSGQ", "QGPL/PROMPTQ"),
            ("MSGKEY", number.as_str()),
            ("MSGTYPE", "*INFO"),
            ("ATTENDED", "*NO"),
            ("SEV", "99"),
        ] {
            assert_eq!(args[key], value);
        }
        checks.push("F4 preserves actual queue key and all current selection criteria");
        let mut form = CommandLine::with_command(session.clone(), prompt.data.as_deref(), true);
        key(&mut form, KeyCode::F(10));
        key(&mut form, KeyCode::F(11));
        for width in [80, 132] {
            let text = render(&mut form, width);
            for fragment in [
                "MSGTYPE",
                "ATTENDED",
                "SEV",
                "QGPL/PROMPTQ",
                "*INFO",
                "99",
                "STATUS",
            ] {
                assert!(text.contains(fragment), "{fragment}: {text}");
            }
        }
        checks.push("shared parameter form renders current fields80/132");
        assert_eq!(key(&mut form, KeyCode::F(12)).next, Some(ScreenId::Back));
        assert!(view.activate().next.is_none());
        assert!(render(&mut view, 132).contains("prompt-high"));
        assert_eq!(session.snapshot().runtime_job_id, job);
        checks.push("F12 returns and revalidates original selection with same runtime job");
        let prompt = key(&mut view, KeyCode::F(4));
        let mut form = CommandLine::with_command(session.clone(), prompt.data.as_deref(), true);
        key(&mut form, KeyCode::Tab);
        key(&mut form, KeyCode::Tab);
        for code in [
            KeyCode::Home,
            KeyCode::Delete,
            KeyCode::Delete,
            KeyCode::Char('4'),
            KeyCode::Char('0'),
        ] {
            key(&mut form, code);
        }
        let route = key(&mut form, KeyCode::Enter);
        assert_eq!(route.next, Some(ScreenId::MessageQueue));
        let edited = fields(route.data.as_deref().unwrap());
        assert_eq!(edited["SEV"], "40");
        assert_eq!(edited["MSGKEY"], number);
        checks.push("editing severity99 to40 preserves explicit durable key on Enter");
        let mut edited_view = MessageQueue::new(route.data.as_deref(), session.clone());
        let text = render(&mut edited_view, 132);
        assert!(
            text.contains("SEV(40)")
                && text.contains("prompt-high")
                && !text.contains("prompt-edge"),
            "{text}"
        );
        assert_eq!(session.snapshot().runtime_job_id, job);
        checks.push("submitted edited query runs on current shared session and keeps exact key");
        let prompt = key(&mut edited_view, KeyCode::F(4));
        let mut form = CommandLine::with_command(session.clone(), prompt.data.as_deref(), true);
        for _ in 0..4 {
            key(&mut form, KeyCode::Tab);
        }
        key(&mut form, KeyCode::Home);
        for _ in number.chars() {
            key(&mut form, KeyCode::Delete);
        }
        let route = key(&mut form, KeyCode::Enter);
        assert_eq!(route.next, Some(ScreenId::MessageQueue));
        let edited = fields(route.data.as_deref().unwrap());
        assert!(!edited.contains_key("MSGKEY"));
        assert_eq!(edited["SEV"], "40");
        checks.push("only explicit key-field clearing broadens the submitted selection");
        let mut broad = MessageQueue::new(route.data.as_deref(), session.clone());
        let text = render(&mut broad, 132);
        assert!(
            text.contains("prompt-high") && text.contains("prompt-edge"),
            "{text}"
        );
        assert_eq!(session.snapshot().runtime_job_id, job);
        checks
            .push("current authority query shows both inclusive40 and99 messages without effects");
    }
    println!(
        "{}",
        serde_json::json!({"result":"PASS","checks":checks,"actual_uid":unsafe{libc::getuid()}})
    );
}
