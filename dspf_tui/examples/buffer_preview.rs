use crossterm::event::{KeyCode, KeyEvent};
use l400_dspf_tui::{Palette, paint, translate_key};
use l400_ordapp_memory::{App, Program, Step, fixture};
use ratatui_core::{buffer::Buffer, layout::Rect};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = Program::embedded()?;
    let mut app = App::new(&program, fixture())?;
    for code in "Same".chars().map(KeyCode::Char).chain([KeyCode::Enter]) {
        let step = app.event(translate_key(KeyEvent::from(code))?.expect("press key"))?;
        if let Step::Found(count) = step {
            println!("Found {count} synthetic articles");
        }
    }
    app.event(translate_key(KeyEvent::from(KeyCode::PageDown))?.expect("navigation"))?;
    let frame = app.frame().expect("browse image");
    let mut buffer = Buffer::empty(Rect::new(0, 0, 136, 30));
    let cursor = paint(
        &frame,
        Rect::new(2, 1, 132, 27),
        &mut buffer,
        Palette::default(),
    )?;
    println!(
        "Page {}/{}, selected {:?}, absolute cursor {:?}",
        frame.page, frame.pages, frame.selected_id, cursor
    );
    for row in 6..9 {
        let line = (2..134)
            .map(|column| buffer[(column, row)].symbol())
            .collect::<String>();
        println!("{}", line.trim_end());
    }
    println!("PASS: Crossterm key -> DSPF -> Ratatui Buffer; no terminal/backend initialized");
    Ok(())
}
