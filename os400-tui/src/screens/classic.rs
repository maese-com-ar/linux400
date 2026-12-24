//! Borderless terminal display geometry. Coordinates are zero-based.
use crate::style::*;
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::Style,
    widgets::{Block, Paragraph},
};

pub fn line(
    frame: &mut Frame,
    area: Rect,
    row: u16,
    column: u16,
    text: impl Into<String>,
    style: Style,
) {
    if row >= area.height || column >= area.width {
        return;
    }
    let text = text.into();
    let width = (text.chars().count() as u16).min(area.width - column);
    if width == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new(text).style(style),
        Rect::new(area.x + column, area.y + row, width, 1),
    );
}

pub fn title(frame: &mut Frame, area: Rect, code: &str, title: &str) {
    title_on(frame, area, code, title, "L400")
}

pub fn title_on(frame: &mut Frame, area: Rect, code: &str, title: &str, system: &str) {
    frame.render_widget(Block::default().style(STYLE_NORMAL), area);
    if area.height == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new(title)
            .alignment(Alignment::Center)
            .style(STYLE_TITLE),
        Rect::new(area.x, area.y, area.width, 1),
    );
    line(frame, area, 0, 1, code, STYLE_NORMAL);
    let system = format!("System:   {system}");
    line(
        frame,
        area,
        2,
        area.width.saturating_sub(system.len() as u16 + 2),
        system,
        STYLE_NORMAL,
    );
}

pub fn field_area(area: Rect, row: u16, column: u16) -> Rect {
    if row >= area.height || column >= area.width {
        return Rect::new(area.x, area.y, 0, 0);
    }
    Rect::new(area.x + column, area.y + row, area.width - column, 1)
}
