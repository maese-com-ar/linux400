use crate::AdapterError;
use l400_dspf::Frame;
use ratatui_core::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};

/// Presentation only; field editability remains enforced by the DSPF Session.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub base: Style,
    pub output: Style,
    pub input: Style,
    pub selected: Style,
    pub focused: Style,
    pub invalid: Style,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            base: Style::default().fg(Color::Green).bg(Color::Black),
            output: Style::default(),
            input: Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::UNDERLINED),
            selected: Style::default().add_modifier(Modifier::BOLD),
            focused: Style::default().fg(Color::Black).bg(Color::Green),
            invalid: Style::default().fg(Color::White).bg(Color::Red),
        }
    }
}
fn fail(message: impl Into<String>) -> AdapterError {
    AdapterError(message.into())
}

/// Paint an entire DSPF image into an owned Ratatui viewport and return its
/// absolute zero-based cursor. All shape/capacity checks precede buffer changes.
/// Insufficient space is an error, never a clipped form. No terminal I/O occurs.
pub fn paint(
    frame: &Frame,
    area: Rect,
    buffer: &mut Buffer,
    palette: Palette,
) -> Result<Option<(u16, u16)>, AdapterError> {
    let height = frame.lines.len();
    let width = match height {
        24 => 80,
        27 => 132,
        _ => return Err(fail("DSPF image requires 24x80 or 27x132")),
    };
    if frame
        .lines
        .iter()
        .any(|line| line.len() != width || !line.bytes().all(|b| (32..=126).contains(&b)))
    {
        return Err(fail("DSPF image requires complete printable ASCII rows"));
    }
    if frame.regions.len() > height * width
        || frame.regions.iter().any(|r| {
            r.line == 0
                || r.line > height
                || r.column == 0
                || r.column > width
                || r.width == 0
                || r.width > width - r.column + 1
        })
    {
        return Err(fail("DSPF region extends beyond its image"));
    }
    if frame.cursor.is_some_and(|(line, column)| {
        line == 0 || line > height || column == 0 || column > width || frame.closed
    }) {
        return Err(fail("DSPF cursor is outside an open image"));
    }
    if usize::from(area.width) < width || usize::from(area.height) < height {
        return Err(fail(format!(
            "DSPF requires {width}x{height}; viewport is {}x{}",
            area.width, area.height
        )));
    }
    let right = u32::from(area.x) + u32::from(area.width);
    let bottom = u32::from(area.y) + u32::from(area.height);
    let buffer_right = u32::from(buffer.area.x) + u32::from(buffer.area.width);
    let buffer_bottom = u32::from(buffer.area.y) + u32::from(buffer.area.height);
    if right > u32::from(u16::MAX)
        || bottom > u32::from(u16::MAX)
        || buffer_right > u32::from(u16::MAX)
        || buffer_bottom > u32::from(u16::MAX)
        || area.x < buffer.area.x
        || area.y < buffer.area.y
        || right > buffer_right
        || bottom > buffer_bottom
        || buffer.content.len() != usize::from(buffer.area.width) * usize::from(buffer.area.height)
    {
        return Err(fail("DSPF viewport is outside the Ratatui buffer"));
    }
    // Clear the complete viewport, including extra margins and old field styles.
    for y in area.y..bottom as u16 {
        for x in area.x..right as u16 {
            buffer[(x, y)].reset();
            buffer[(x, y)].set_style(palette.base);
        }
    }
    for (line, text) in frame.lines.iter().enumerate() {
        for (column, byte) in text.bytes().enumerate() {
            buffer[(area.x + column as u16, area.y + line as u16)].set_char(char::from(byte));
        }
    }
    for region in &frame.regions {
        let mut style = palette.base.patch(if region.usage.editable() {
            palette.input
        } else {
            palette.output
        });
        if region.selected {
            style = style.patch(palette.selected);
        }
        if region.focused && !frame.closed {
            style = style.patch(palette.focused);
        }
        if region.invalid {
            style = style.patch(palette.invalid);
        }
        for column in region.column - 1..region.column - 1 + region.width {
            buffer[(area.x + column as u16, area.y + region.line as u16 - 1)].set_style(style);
        }
    }
    Ok(frame
        .cursor
        .map(|(line, column)| (area.x + column as u16 - 1, area.y + line as u16 - 1)))
}
