//! Real typed index and Ratatui Frame over a synthetic buffer; no terminal or source execution.
use crossterm::event::{KeyCode, KeyEvent};
use l400_source_tools::{Action, RpgReferences};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = include_str!("../../rpg_frontend/examples/sql_records.rpgle").replacen(
        "**free\n",
        "**free\n// unsaved buffer edit\n",
        1,
    );
    let lines = source.split('\n').map(str::to_owned).collect::<Vec<_>>();
    let mut view = RpgReferences::new(&lines, "SQLRPGLE")?;
    view.handle(KeyEvent::from(KeyCode::Char('5')), &lines);
    if let Some(error) = view.error() {
        return Err(error.into());
    }
    for _ in 0..view.entries().count() {
        if view.selected().is_some_and(|e| e.kind == "RES/Fetch") {
            break;
        }
        view.handle(KeyEvent::from(KeyCode::Down), &lines);
    }
    let selected = view.selected().ok_or("No selected source occurrence")?;
    assert_eq!(selected.kind, "RES/Fetch");
    assert_eq!(selected.identity.label(), "CURSOR/C");
    assert_eq!((selected.position.line, selected.position.column), (59, 28));
    view.handle(KeyEvent::from(KeyCode::Tab), &lines);
    assert_eq!(view.entries().count(), 4);
    let mut terminal = Terminal::new(TestBackend::new(80, 14))?;
    terminal.draw(|frame| frame.render_widget(&mut view, frame.area()))?;
    for row in terminal.backend().buffer().content.chunks(80) {
        println!(
            "{}",
            row.iter()
                .map(|cell| cell.symbol())
                .collect::<String>()
                .trim_end()
        );
    }
    let action = view.handle(KeyEvent::from(KeyCode::Enter), &lines);
    assert_eq!(
        action,
        Action::Locate {
            row: 58,
            column: 27
        }
    );
    assert_eq!(lines.join("\n"), source);
    println!(
        "PASS: unsaved buffer CURSOR/C RES/Fetch at59:28 -> row58/column27; filter4, source unchanged; component only, no installed acceptance"
    );
    Ok(())
}
