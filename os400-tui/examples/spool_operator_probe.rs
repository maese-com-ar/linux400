//! Native UI probe for the explicit synthetic spool fixture only.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, output_queues::OutputQueues, spool::SpoolView},
};
use ratatui::{Terminal, backend::TestBackend};
use std::io::{self, Write};
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 5, "socket mode number expected-content");
    let n = a[3].parse::<u64>().unwrap();
    assert!(n > 0);
    let session = SessionContext::with_runtime(720020, a[1].clone().into());
    let query = if a[2] == "queues" {
        let mut queues = OutputQueues::new(Some("WRKOUTQ OUTQ(QSYS/FIXOUTQ)"), session.clone());
        for (w, h) in [(80, 24), (132, 27)] {
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|frame| queues.render(frame)).unwrap();
            let text = term
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect::<String>();
            assert!(
                text.contains("WRKOUTQ")
                    && text.contains("QSYS/FIXOUTQ")
                    && text.contains("Visible files")
            );
        }
        queues.handle_key(KeyCode::Char('5').into());
        let selection = queues.handle_key(KeyCode::Enter.into());
        assert_eq!(selection.next, Some(ScreenId::SpoolOutq));
        let query = selection.data.unwrap();
        assert!(query.contains("OUTQID('synthetic-spool-outq')"));
        query
    } else {
        format!("WRKSPLF SPLF({n})")
    };
    let mut s = SpoolView::new(Some(&query), session);
    let key = |s: &mut SpoolView, k| {
        s.handle_key(KeyEvent::from(k));
    };
    if a[2] == "denied" {
        assert_eq!(s.cached_count(), 0);
        assert!(s.visible_content().is_none());
    } else {
        assert_eq!(s.cached_count(), 1);
        let option = match a[2].as_str() {
            "hold" => '2',
            "release" => '3',
            "cancel-review" => '4',
            _ => '5',
        };
        key(&mut s, KeyCode::Char(option));
        key(&mut s, KeyCode::Enter);
        if option == '5' {
            assert_eq!(s.visible_content(), Some(a[4].as_str()));
        }
        if matches!(a[2].as_str(), "revoked" | "cancel-review") {
            println!("READY");
            io::stdout().flush().unwrap();
            let mut line = String::new();
            io::stdin().read_line(&mut line).unwrap();
            key(
                &mut s,
                if a[2] == "revoked" {
                    KeyCode::F(5)
                } else {
                    KeyCode::Enter
                },
            );
            assert_eq!(s.cached_count(), 0);
            assert!(s.visible_content().is_none());
        }
    }
    let mut captures = vec![];
    for (w, h) in [(80, 24), (132, 27)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| s.render(f)).unwrap();
        let b = t.backend().buffer();
        let text = b.content().iter().map(|c| c.symbol()).collect::<String>();
        if matches!(a[2].as_str(), "denied" | "revoked" | "cancel-review") {
            assert!(!text.contains(&a[4]));
        }
        let cells=(0..h).map(|y|(0..w).map(|x|{let c=&b[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
        captures.push(serde_json::json!({"width":w,"height":h,"cells":cells}));
    }
    println!(
        "{}",
        serde_json::json!({"result":"passed","mode":a[2],"captures":captures})
    );
}
