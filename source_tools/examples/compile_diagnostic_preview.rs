//! Real driver observation -> same F21 Frame/action used by SEU, without a terminal.
use crossterm::event::{KeyCode, KeyEvent};
use l400_rpg_frontend::Program;
use l400_source_tools::{Action, RpgReferences};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use std::{io::Read, path::Path};
fn read(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut data = String::new();
    std::fs::File::open(path)?
        .take(65537)
        .read_to_string(&mut data)?;
    if data.len() > 65536 {
        return Err("Input exceeds64KiB".into());
    }
    Ok(data)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 3 {
        return Err(
            "Usage: compile_diagnostic_preview SOURCE CAPTURED_DRIVER_STDERR free|column".into(),
        );
    }
    let source = read(Path::new(&args[0]))?;
    let report = read(Path::new(&args[1]))?;
    let (result, profile) = match args[2].to_str() {
        Some("free") => (Program::compile(&source), '1'),
        Some("column") => (Program::compile_fixed(&source), '2'),
        _ => return Err("Choose free or column explicitly".into()),
    };
    let diagnostic = result
        .err()
        .ok_or("Expected a source diagnostic, not a valid program")?;
    let expected = diagnostic
        .compiler_output(&args[0].to_string_lossy())
        .ok_or("Alias unavailable")?;
    if report != format!("{expected}\n") {
        return Err(
            "Captured driver diagnostic does not match these source bytes/profile/alias".into(),
        );
    }
    let current = source.split('\n').map(str::to_string).collect::<Vec<_>>();
    let mut view = RpgReferences::new(&current, "RPGLE")?;
    view.handle(KeyEvent::from(KeyCode::Char(profile)), &current);
    let mut terminal = Terminal::new(TestBackend::new(80, 16))?;
    terminal.draw(|f| f.render_widget(&mut view, f.area()))?;
    let Action::Locate { row, column } = view.handle(KeyEvent::from(KeyCode::Enter), &current)
    else {
        return Err("F21 did not locate diagnostic".into());
    };
    let byte_offset = current[..row].iter().map(|l| l.len() + 1).sum::<usize>() + column;
    println!("LOCATE\t{}\t{}\t{}", row + 1, column + 1, byte_offset);
    let mut stale = current.clone();
    stale[row].push(' ');
    assert_eq!(
        view.handle(KeyEvent::from(KeyCode::Enter), &stale),
        Action::Continue
    );
    assert!(view.error().is_some_and(|e| e.contains("Buffer changed")));
    assert_eq!(
        view.handle(KeyEvent::from(KeyCode::F(12)), &stale),
        Action::Cancel
    );
    println!(
        "PASS: actual driver observation matched; real headless F21 Frame locates; stale source rejected; no service or terminal"
    );
    Ok(())
}
