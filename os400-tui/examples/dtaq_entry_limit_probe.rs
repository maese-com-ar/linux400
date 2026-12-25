//! Actual private-runtime DTAQ entry-bound viewer; no installation qualification.
use os400_tui::{
    SessionContext,
    screens::{Screen, dtaq_viewer::DataQueueViewer},
};
use ratatui::{Terminal, backend::TestBackend};
use std::{fs, path::PathBuf};
fn view(screen: &mut dyn Screen, width: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(width, 24)).unwrap();
    t.draw(|f| screen.render(f)).unwrap();
    t.backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn main() {
    let mut args = std::env::args().skip(1);
    let endpoint = PathBuf::from(args.next().unwrap());
    let root = PathBuf::from(args.next().unwrap());
    let capacity = args.next().map(|v| v.parse::<usize>().unwrap());
    let byte_capacity = args.next().map(|v| v.parse::<usize>().unwrap());
    assert_eq!(
        fs::read(root.join(".dtaq-entry-limit-fixture")).unwrap(),
        b"private own-UID entry limit fixture"
    );
    let s = SessionContext::with_runtime(std::process::id() as u64, endpoint);
    for (spec, maximum) in [("QGPL/FIFO", 4), ("QGPL/KEYED", 4)] {
        let mut screen = DataQueueViewer::with_session(Some(spec), s.clone());
        for width in [80, 132] {
            let rendered = view(&mut screen, width);
            assert!(
                rendered.contains(&format!("Entry max: {maximum} bytes")),
                "{rendered}"
            );
            if let Some(capacity) = capacity {
                assert!(
                    rendered.contains(&format!("Max entries: {capacity}")),
                    "{rendered}"
                );
            }
            if let Some(bytes) = byte_capacity {
                assert!(
                    rendered.contains(&format!("Max bytes: {bytes} bytes")),
                    "{rendered}"
                );
            }
            println!("PASS {width}column {spec} shows configured entry maximum");
        }
    }
}
