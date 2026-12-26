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
    if a[2] == "batch-registry" {
        let mut captures = vec![];
        for (mode, command) in [
            ("list", "L400WRKSBS".to_string()),
            ("detail", format!("L400DSPSBS SBS({})", a[3])),
        ] {
            let mut view = os400_tui::screens::batch_registry::BatchRegistry::new(
                Some(&command),
                session.clone(),
            );
            view.handle_key(KeyEvent::from(KeyCode::F(5)));
            for (w, h) in [(80, 24), (132, 27)] {
                let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
                t.draw(|f| view.render(f)).unwrap();
                let b = t.backend().buffer();
                let cells=(0..h).map(|y|(0..w).map(|x|{let c=&b[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
                let text = cells
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|c| c["text"].as_str().unwrap())
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(text.contains(&a[3]));
                if mode == "detail" {
                    assert!(text.contains("JOBQ: QSYS/LIFEJOBQ") && text.contains("OBJID:"));
                }
                captures.push(serde_json::json!({"mode":mode,"width":w,"height":h,"cells":cells}));
            }
            let back = view.handle_key(KeyEvent::from(KeyCode::F(12)));
            if mode == "detail" {
                assert!(back.next.is_none());
                assert_eq!(
                    view.handle_key(KeyEvent::from(KeyCode::F(12))).next,
                    Some(ScreenId::Back)
                );
            } else {
                assert_eq!(back.next, Some(ScreenId::Back));
            }
        }
        println!(
            "{}",
            serde_json::json!({"result":"passed","captures":captures})
        );
        return;
    }
    if [
        "batch-f4",
        "revision-f4",
        "routing-f4",
        "budget-f4",
        "calendar-f4",
        "series-f4",
    ]
    .contains(&a[2].as_str())
    {
        let mut form =
            os400_tui::screens::cmd_line::CommandLine::with_command(session, Some(&a[3]), true);
        // Review all conditional fields by keyword at both geometries.
        for code in [KeyCode::F(10), KeyCode::F(11)] {
            assert!(form.handle_key(KeyEvent::from(code)).next.is_none());
        }
        let mut captures = vec![];
        for (w, h) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            terminal.draw(|f| form.render(f)).unwrap();
            let buffer = terminal.backend().buffer();
            let cells=(0..h).map(|y|(0..w).map(|x|{let c=&buffer[(x,y)];serde_json::json!({"text":c.symbol(),"fg":format!("{:?}",c.fg),"bg":format!("{:?}",c.bg),"underline":false})}).collect::<Vec<_>>()).collect::<Vec<_>>();
            let text = cells
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| cell["text"].as_str().unwrap())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n");
            if a[2] == "series-f4" {
                assert!(
                    text.contains("SERIES")
                        && text.contains("ACTION")
                        && text.contains("REVIEW")
                        && text.contains("CONFIRM")
                );
            } else if a[2] == "calendar-f4" {
                assert!(
                    text.contains("AT")
                        && text.contains("TIMEZONE")
                        && text.contains("FOLD")
                        && text.contains("MISSED")
                        && text.contains("GRACE")
                        && text.contains("REPEAT")
                        && text.contains("COUNT")
                );
            } else if a[2] == "budget-f4" {
                assert!(
                    text.contains("SCOPE")
                        && text.contains("OBJID")
                        && text.contains("ASMB")
                        && text.contains("CONFIRM")
                );
            } else if a[2] == "routing-f4" {
                assert!(
                    text.contains("RTG")
                        && text.contains("CMPVAL")
                        && text.contains("SBSID")
                        && text.contains("CLSDIGEST")
                        && text.contains("CONFIRM")
                );
            } else if a[2] == "revision-f4" {
                assert!(
                    text.contains("FROMJOBD")
                        && text.contains("CLSDIGEST")
                        && text.contains("QUEUEID")
                        && text.contains("CONFIRM")
                );
            } else {
                assert!(text.contains("OBJID") && text.contains("SBSID"), "{text}");
            }
            captures.push(serde_json::json!({"width":w,"height":h,"cells":cells}));
        }
        assert_eq!(
            form.handle_key(KeyEvent::from(KeyCode::F(12))).next,
            Some(ScreenId::Back)
        );
        println!(
            "{}",
            serde_json::json!({"result":"passed","schema":l400::cmd::COMMAND_METADATA_SCHEMA_VERSION,"captures":captures})
        );
        return;
    }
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
