//! Native operator capture against disposable synthetic runtime only.
use crossterm::event::{KeyCode, KeyEvent};
use os400_tui::{
    SessionContext,
    screens::{Screen, ScreenId, writer_config::WriterConfig, writers::WriterView},
};
use ratatui::{Terminal, backend::TestBackend};
fn main() {
    let a: Vec<_> = std::env::args().collect();
    assert_eq!(a.len(), 4, "socket mode writer");
    let session = SessionContext::with_runtime(720021, a[1].clone().into());
    if a[2] == "configure" {
        let mut form = WriterConfig::new(session);
        for (i, value) in [a[3].as_str(), "QSYS/LIFEQ", "SINK"]
            .into_iter()
            .enumerate()
        {
            if i > 0 {
                form.handle_key(KeyEvent::from(KeyCode::Tab));
            }
            for c in value.chars() {
                form.handle_key(KeyEvent::from(KeyCode::Char(c)));
            }
        }
        form.handle_key(KeyEvent::from(KeyCode::Enter));
        let mut captures = vec![];
        for (w, h) in [(80, 24), (132, 27)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|f| form.render(f)).unwrap();
            let b = t.backend().buffer();
            let cells=(0..h).map(|y|(0..w).map(|x|{let c=&b[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
            captures.push(serde_json::json!({"width":w,"height":h,"cells":cells}));
        }
        assert_eq!(
            form.handle_key(KeyEvent::from(KeyCode::Enter)).next,
            Some(ScreenId::Back)
        );
        println!(
            "{}",
            serde_json::json!({"result":"passed","captures":captures})
        );
        return;
    }
    let mut view = WriterView::new(Some(&format!("WRKWTR WTR({})", a[3])), session);
    if a[2] == "denied" {
        assert_eq!(view.cached_count(), 0);
    } else {
        assert_eq!(view.cached_count(), 1);
        view.handle_key(KeyEvent::from(KeyCode::Char('5')));
        view.handle_key(KeyEvent::from(KeyCode::Enter));
    }
    let mut captures = vec![];
    for (w, h) in [(80, 24), (132, 27)] {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| view.render(f)).unwrap();
        let b = t.backend().buffer();
        let cells=(0..h).map(|y|(0..w).map(|x|{let c=&b[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
        captures.push(serde_json::json!({"width":w,"height":h,"cells":cells}));
    }
    println!(
        "{}",
        serde_json::json!({"result":"passed","captures":captures})
    );
}
