//! Deterministic component demo, no terminal, service or installed files.
use crossterm::event::{KeyCode, KeyEvent};
use l400_format_file::{Kind, RecordBinding};
use l400_rpg_frontend::{
    debug::{Command, Options, SiteKind, Status},
    io::{InputFile, IoProgram},
};
use l400_source_tools::debugger::{IoDebugger, Pane};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::collections::BTreeMap;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("../../rpg_frontend/examples/debug_records.rpgle");
    let lines = source.split('\n').map(str::to_string).collect::<Vec<_>>();
    let program = IoProgram::compile(source)?;
    let layout = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../rpg_frontend/examples/record_input.dds"),
        "LINE",
    )?;
    let binding = program.bind_file("Orders", "Row", &layout, &["DEPT", "ID"])?;
    let row = layout.encode(&BTreeMap::from([
        ("DEPT".into(), "A".into()),
        ("ID".into(), "1".into()),
        ("AMOUNT".into(), "1.00".into()),
    ]))?;
    let mut debugger = IoDebugger::new(
        &lines,
        "RPGLE",
        Options::default(),
        vec![InputFile::from_records(&binding, &[row])?],
    )?;
    let mut count = 0;
    let mut preview = None;
    let result = debugger.run(&lines, &BTreeMap::new(), |view| {
        if view.snapshot().unwrap().site.kind == SiteKind::RecordIo {
            count += 1;
            if count == 2 {
                for _ in 0..5 {
                    if view.pane() == Pane::Files {
                        break;
                    }
                    view.handle(KeyEvent::from(KeyCode::Tab));
                }
                let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 16));
                view.render(buffer.area, &mut buffer);
                preview = Some(
                    buffer
                        .content
                        .chunks(80)
                        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
        }
        Command::StepInto
    })?;
    assert_eq!(result.status, Status::Completed);
    assert_eq!(count, 8);
    let rows = debugger.records("Orders")?;
    assert_eq!(rows.len(), 1);
    let row = layout.decode(&rows[0])?;
    assert_eq!(row["AMOUNT"], "2.00");
    println!(
        "{}\nWorking records: {} ID={} AMOUNT={} N={}\nMemory component only; no installed execution.",
        preview.unwrap(),
        rows.len(),
        row["ID"],
        row["AMOUNT"],
        result.globals.text("N")?
    );
    Ok(())
}
