/// Borrow complete display rows. The data can include explicit line breaks,
/// aligned columns and tokens longer than the window (job logs, SQL, help).
pub(crate) fn wrapped_rows<'a>(
    records: impl IntoIterator<Item = &'a str>,
    width: usize,
) -> Vec<&'a str> {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthStr;

    let mut rows = Vec::new();
    for line in records.into_iter().flat_map(|s| s.split('\n')) {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.len() <= width {
            rows.push(line);
            continue;
        }
        let (mut start, mut used) = (0, 0);
        let mut space = None;
        // Ratatui omits control characters. Count the same visible cells,
        // but always take the byte offset from the original line.
        for (end, glyph) in line.grapheme_indices(true) {
            if glyph.contains(char::is_control) {
                continue;
            }
            let cells = glyph.width();
            if used + cells > width {
                if let Some((split, count)) = space.take() {
                    rows.push(&line[start..split]);
                    start = split;
                    used -= count;
                }
                // A wide cell can still overflow after moving a long word.
                if start < end && used + cells > width {
                    rows.push(&line[start..end]);
                    start = end;
                    used = 0;
                }
            }
            used += cells;
            if glyph == " " {
                space = Some((end + glyph.len(), used));
            }
        }
        rows.push(&line[start..]);
    }
    rows
}

/// Truncate text to a display-width budget using an ASCII ellipsis.
pub fn ellipsize(value: impl AsRef<str>, max_chars: usize) -> String {
    let value = value.as_ref();
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_string();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    format!(
        "{}...",
        value
            .chars()
            .take(max_chars.saturating_sub(3))
            .collect::<String>()
    )
}

pub fn sanitize_runtime_message(value: impl AsRef<str>) -> String {
    value
        .as_ref()
        .lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            !lower.contains("stack backtrace") && !lower.starts_with("   ")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_logs_with_control_characters_always_break_on_a_utf8_boundary() {
        use unicode_width::UnicodeWidthStr;
        for value in ["a\t界界x", "b\u{85}c \u{1b}áá 👩‍🔧", "🔧e\u{301}\r界\t👩‍💻"]
        {
            for width in 2..=12 {
                let rows = wrapped_rows([value], width);
                assert_eq!(rows.concat(), value);
                for row in rows {
                    let visible = row.replace(char::is_control, "");
                    assert!(visible.width() <= width, "{row:?} at width {width}");
                    assert!(!row.starts_with(['\u{301}', '\u{200d}']));
                }
            }
        }
    }

    #[test]
    fn wrapped_text_keeps_explicit_rows_columns_and_whole_cells() {
        use unicode_width::UnicodeWidthStr;
        assert_eq!(
            wrapped_rows(["one two\r\n\n  end\n", ""], 4),
            ["one ", "two", "", "  ", "end", "", ""]
        );
        let example = "  \u{0065}\u{301}界".repeat(155) + "XYZ";
        for width in [2, 3, 4, 5, 78, 130] {
            let rows = wrapped_rows([example.as_str()], width);
            assert_eq!(rows.concat(), example);
            assert!(
                rows.iter()
                    .all(|s| s.width() <= width && !s.starts_with('\u{301}'))
            );
        }
        assert_eq!(wrapped_rows([" aaaa界"], 5), [" ", "aaaa", "界"]);
    }

    #[test]
    fn ellipsize_uses_ascii_ellipsis() {
        assert_eq!(ellipsize("ABCDEFGHIJ", 6), "ABC...");
        assert_eq!(ellipsize("ABC", 6), "ABC");
    }

    #[test]
    fn runtime_message_sanitizer_removes_backtrace_lines() {
        let message = "CPF9898 failed\nstack backtrace:\n   0: frame";
        assert_eq!(sanitize_runtime_message(message), "CPF9898 failed");
    }
}
