//! Native screen probe: only the disposable MSGQ fixture harness invokes this.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{
        Screen, ScreenId, cmd_line::CommandLine, message_queue::MessageQueue, wrk_job::WrkJob,
    },
};
use ratatui::{Terminal, backend::TestBackend};
use std::io::{self, Write};
fn key(screen: &mut MessageQueue, code: KeyCode) {
    screen.handle_key(KeyEvent::from(code));
}
fn render(screen: &mut impl Screen) -> String {
    let mut terminal = Terminal::new(TestBackend::new(132, 27)).unwrap();
    terminal.draw(|f| screen.render(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(args.len() >= 5, "socket mode number reply");
    let mode = &args[2];
    let number = args[3].parse::<u64>().unwrap();
    let session = SessionContext::with_runtime(710020, args[1].clone().into());
    if mode.starts_with("job-wait") {
        let mut screen = WrkJob::with_session(number, session);
        screen.handle_key(KeyEvent::from(KeyCode::F(11)));
        let display = render(&mut screen);
        if mode == "job-wait-denied" {
            assert!(display.contains("CPF0001"));
            assert!(!display.contains("QSYS/FIXMSG"));
        } else {
            assert!(display.contains(&format!("Wait state : {}", args[4])));
            assert!(!display.contains("Batch session inquiry"));
            if mode == "job-wait-revoked" {
                println!("READY");
                io::stdout().flush().unwrap();
                let mut line = String::new();
                io::stdin().read_line(&mut line).unwrap();
                screen.handle_key(KeyEvent::from(KeyCode::F(5)));
                let display = render(&mut screen);
                assert!(display.contains("CPF0001"));
                assert!(!display.contains("QSYS/FIXMSG"));
                assert!(!display.contains("Wait state : WAITING"));
            }
        }
        let mut captures = vec![];
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|f| screen.render(f)).unwrap();
            let b = terminal.backend().buffer();
            let cells=(0..height).map(|y|(0..width).map(|x|{let c=&b[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
            captures.push(serde_json::json!({"width":width,"height":height,"cells":cells}));
        }
        println!(
            "{}",
            serde_json::json!({"result":"passed","captures":captures})
        );
        return;
    }
    let command = format!("DSPMSG MSGQ(QSYS/FIXMSG) MSGKEY({number})");
    let mut entry = CommandLine::with_command(session.clone(), Some(&command), false);
    let route = entry.activate();
    assert_eq!(route.next, Some(ScreenId::MessageQueue));
    assert_eq!(route.data.as_deref(), Some(command.as_str()));
    let mut screen = MessageQueue::new(route.data.as_deref(), session);
    let mut captures = Vec::new();
    if mode == "denied-read" {
        let display = render(&mut screen);
        assert!(display.contains("CPF0001"));
        assert!(!display.contains("Continue native job?"));
    } else if mode == "inspect" {
        key(&mut screen, KeyCode::Char('5'));
        key(&mut screen, KeyCode::Enter);
        let display = render(&mut screen);
        assert!(display.contains("COMPILEUSER UID 1001"));
        assert!(display.contains(&args[4]));
        for (width, height) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|f| screen.render(f)).unwrap();
            let buffer = terminal.backend().buffer();
            let cells=(0..height).map(|y|(0..width).map(|x|{
                let cell=&buffer[(x,y)];serde_json::json!({"text":cell.symbol(),"fg":format!("{:?}",cell.fg),"bg":format!("{:?}",cell.bg),"underline":cell.modifier.contains(ratatui::style::Modifier::UNDERLINED)})
            }).collect::<Vec<_>>()).collect::<Vec<_>>();
            captures.push(serde_json::json!({"width":width,"height":height,"cells":cells}));
        }
    } else {
        key(&mut screen, KeyCode::Char('6'));
        key(&mut screen, KeyCode::Enter);
        for c in args[4].chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        key(&mut screen, KeyCode::Enter);
        assert!(render(&mut screen).contains("Confirm inquiry reply"));
        if matches!(mode.as_str(), "revoked" | "replaced") {
            println!("READY");
            io::stdout().flush().unwrap();
            let mut line = String::new();
            io::stdin().read_line(&mut line).unwrap();
        }
        key(
            &mut screen,
            if mode == "cancel" {
                KeyCode::F(12)
            } else {
                KeyCode::Enter
            },
        );
        let display = render(&mut screen);
        match mode.as_str() {
            "cancel" => assert!(display.contains("no reply sent")),
            "reply" => assert!(display.contains("ANSWERED")),
            "reply-denied" => assert!(display.contains("Reply not confirmed")),
            "revoked" | "replaced" => {
                assert!(display.contains("CPF0001"));
                assert!(!display.contains(&args[4]));
            }
            _ => panic!("unknown probe mode"),
        }
    }
    println!(
        "{}",
        serde_json::json!({"result":"passed","mode":mode,"checks":[format!("native operator screen {mode}")],"captures":captures})
    );
}
