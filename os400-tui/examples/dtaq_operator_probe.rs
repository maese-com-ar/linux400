//! Native authenticated DTAQ UI probe; invoked only in a disposable fixture.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, dtaq_viewer::DataQueueViewer},
};
use ratatui::{Terminal, backend::TestBackend};
fn key(screen: &mut DataQueueViewer, code: KeyCode) {
    screen.handle_key(KeyEvent::from(code));
}
fn capture(screen: &mut DataQueueViewer, width: u16, height: u16) -> serde_json::Value {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| screen.render(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let lines = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    serde_json::json!({"width":width,"height":height,"lines":lines})
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(2).is_some_and(|m| m.starts_with("order-")) {
        assert_eq!(args.len(), 4);
        let variant = args[2].strip_prefix("order-").unwrap();
        let order = variant.split('-').next().unwrap();
        let denied = variant.ends_with("-denied");
        let paused = variant.ends_with("-paused") || denied;
        let wanted = order.parse::<l400::dtaq::KeyOrder>().unwrap();
        let session = SessionContext::with_runtime(700122, args[1].clone().into());
        let mut screen =
            DataQueueViewer::with_session(Some(&format!("DSPDTAQ DTAQ({})", args[3])), session);
        key(&mut screen, KeyCode::F(8));
        for c in "474747".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
        let choices = [
            l400::dtaq::KeyOrder::Eq,
            l400::dtaq::KeyOrder::Ne,
            l400::dtaq::KeyOrder::Lt,
            l400::dtaq::KeyOrder::Le,
            l400::dtaq::KeyOrder::Gt,
            l400::dtaq::KeyOrder::Ge,
        ];
        for _ in 0..choices.iter().position(|o| *o == wanted).unwrap() {
            key(&mut screen, KeyCode::Tab);
        }
        key(&mut screen, KeyCode::Enter);
        let before = capture(&mut screen, 80, 24);
        assert!(
            before["lines"]
                .to_string()
                .contains(&format!("{order}=474747"))
        );
        key(&mut screen, KeyCode::Down);
        key(&mut screen, KeyCode::F(7));
        let confirm = capture(&mut screen, 80, 24);
        assert!(
            confirm["lines"]
                .to_string()
                .contains(if wanted == l400::dtaq::KeyOrder::Eq {
                    "Enter confirms"
                } else {
                    "Enter consumes"
                })
        );
        if paused {
            println!("READY");
            let mut input = String::new();
            std::io::stdin().read_line(&mut input).unwrap();
            assert_eq!(input.trim(), "continue");
        }
        key(&mut screen, KeyCode::Enter);
        let after = capture(&mut screen, 132, 27);
        if denied {
            let text = after["lines"].to_string();
            assert!(
                text.contains("Effect not confirmed") && !text.contains("Authenticated service")
            );
            println!(
                "{}",
                serde_json::json!({"result":"passed","order":order,"captures":[before,confirm,after]})
            );
            return;
        }

        assert!(
            after["lines"]
                .to_string()
                .contains(&format!("{order}=474747"))
        );
        assert!(after["lines"].to_string().contains("Consumed key"));
        println!(
            "{}",
            serde_json::json!({"result":"passed","order":order,"captures":[before,confirm,after]})
        );
        return;
    }
    assert_eq!(args.len(), 3);
    if args[2] == "rows" {
        let mut client = l400::service::Client::connect(std::path::Path::new(&args[1])).unwrap();
        let result = client
            .command_with_format("DSPDTAQ", &["DTAQ(QGPL/UIQ)".into()], true)
            .unwrap();
        assert!(result.succeeded());
        println!("{}", serde_json::to_string(&result).unwrap());
        return;
    }
    let mode = args[2].as_str();
    let keyed = mode.starts_with("keyed-");
    let mode = mode.strip_prefix("keyed-").unwrap_or(mode);
    let session = SessionContext::with_runtime(700120, args[1].clone().into());
    let mut screen = DataQueueViewer::with_session(
        Some(if keyed {
            "DSPDTAQ DTAQ(QGPL/KEYEDEQ)"
        } else {
            "DSPDTAQ DTAQ(QGPL/UIQ)"
        }),
        session,
    );
    if keyed {
        key(&mut screen, KeyCode::F(6));
        key(&mut screen, KeyCode::F(8));
        if mode == "invalid" {
            for c in "00ggff".chars() {
                key(&mut screen, KeyCode::Char(c));
            }
            key(&mut screen, KeyCode::Enter);
            assert!(
                capture(&mut screen, 80, 24)["lines"]
                    .to_string()
                    .contains("Correct invalid")
            );
            key(&mut screen, KeyCode::F(12));
        } else {
            for c in "00ff".chars() {
                key(&mut screen, KeyCode::Char(c));
            }
            key(&mut screen, KeyCode::Enter);
            key(&mut screen, KeyCode::F(5));
            assert!(
                capture(&mut screen, 80, 24)["lines"]
                    .to_string()
                    .contains("00ff")
            );
        }
    }
    let initial = capture(&mut screen, 80, 24);
    assert!(
        initial["lines"]
            .to_string()
            .contains("Authenticated service")
    );
    if mode.starts_with("send") {
        key(&mut screen, KeyCode::F(6));
        for c in "native ' ✓".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
    }
    if mode.starts_with("receive") {
        if keyed {
            key(&mut screen, KeyCode::Down);
        }
        key(&mut screen, KeyCode::F(7));
        assert!(
            capture(&mut screen, 80, 24)["lines"]
                .to_string()
                .contains("Enter confirms")
        );
    }
    if mode.ends_with("paused") || mode == "refresh-paused" {
        println!("READY");
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).unwrap();
        assert_eq!(input.trim(), "continue");
    }
    match mode {
        "send" | "send-paused" | "receive" | "receive-paused" => key(&mut screen, KeyCode::Enter),
        "receive-cancel" => key(&mut screen, KeyCode::F(12)),
        "refresh-paused" => key(&mut screen, KeyCode::F(5)),
        "read" | "invalid" => {}
        _ => panic!("Unknown synthetic UI probe"),
    }
    let captures = vec![capture(&mut screen, 80, 24), capture(&mut screen, 132, 27)];
    let text = captures[1]["lines"].to_string();
    if mode == "refresh-paused" {
        assert!(!text.contains("native-head") && !text.contains("Authenticated service"));
    }
    if mode.ends_with("paused") && mode != "refresh-paused" {
        assert!(
            text.contains("Effect not confirmed")
                && !text.contains("native-head")
                && !text.contains("keyed-head")
        );
    }
    println!(
        "{}",
        serde_json::json!({"result":"passed","mode":mode,"captures":captures,"help":screen.contextual_help()})
    );
}
