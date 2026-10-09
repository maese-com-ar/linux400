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
    let session = SessionContext::with_runtime(700120, args[1].clone().into());
    let mut screen = DataQueueViewer::with_session(Some("DSPDTAQ DTAQ(QGPL/UIQ)"), session);
    let initial = capture(&mut screen, 80, 24);
    assert!(
        initial["lines"]
            .to_string()
            .contains("Authenticated service")
    );
    let mode = args[2].as_str();
    if mode.starts_with("send") {
        key(&mut screen, KeyCode::F(6));
        for c in "native ' ✓".chars() {
            key(&mut screen, KeyCode::Char(c));
        }
    }
    if mode.starts_with("receive") {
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
        "read" => {}
        _ => panic!("Unknown synthetic UI probe"),
    }
    let captures = vec![capture(&mut screen, 80, 24), capture(&mut screen, 132, 27)];
    let text = captures[1]["lines"].to_string();
    if mode == "refresh-paused" {
        assert!(!text.contains("native-head") && !text.contains("Authenticated service"));
    }
    if mode.ends_with("paused") && mode != "refresh-paused" {
        assert!(text.contains("Effect not confirmed") && !text.contains("native-head"));
    }
    println!(
        "{}",
        serde_json::json!({"result":"passed","mode":mode,"captures":captures,"help":screen.contextual_help()})
    );
}
