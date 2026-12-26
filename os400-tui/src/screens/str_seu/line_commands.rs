//! Buffer-only line edits. Validate the complete plan before cloning any payload.
use super::buffer::{MAX_BYTES, validate_lines};
const MAX_ROWS: usize = MAX_BYTES + 1;

pub(super) struct Edit {
    pub lines: Vec<String>,
    pub row: usize,
}

fn positive(text: &str, max: usize) -> Result<usize, &'static str> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Positive decimal count/destination required");
    }
    text.parse::<usize>()
        .ok()
        .filter(|n| *n > 0 && *n <= max)
        .ok_or("Count/destination out of range")
}

pub(super) fn apply(
    source: &[String],
    row: usize,
    command: &str,
) -> Result<Option<Edit>, &'static str> {
    if source.is_empty() || row >= source.len() {
        return Err("No current source row");
    }
    let command = command.to_ascii_uppercase();
    let tokens: Vec<_> = command.split_whitespace().collect();
    let head = tokens.first().ok_or("Line command required")?;
    let op = head.as_bytes()[0];
    if !matches!(op, b'I' | b'D' | b'R' | b'C' | b'M') {
        return Err("Use I[n], D[n], R[n], C[n] Aline/Bline or M[n] Aline/Bline");
    }
    let count = if head.len() == 1 {
        1
    } else {
        positive(&head[1..], 999)?
    };
    let transfer = matches!(op, b'C' | b'M');
    if tokens.len() != if transfer { 2 } else { 1 } {
        return Err(
            "Copy/move require one Aline/Bline destination; other commands take no destination",
        );
    }
    let end = row.checked_add(count).ok_or("Source range overflow")?;
    if matches!(op, b'D' | b'C' | b'M') && end > source.len() {
        return Err("Source range extends past last row");
    }
    let rows = match op {
        b'D' => source.len().saturating_sub(count).max(1),
        b'M' => source.len(),
        _ => source
            .len()
            .checked_add(count)
            .ok_or("Result row count overflow")?,
    };
    if rows > MAX_ROWS {
        return Err("Result exceeds 65537 source rows");
    }
    let destination = if transfer {
        let token = tokens[1];
        let side = token.as_bytes()[0];
        if !matches!(side, b'A' | b'B') {
            return Err("Destination requires Aline (after) or Bline (before)");
        }
        let target = positive(&token[1..], source.len())? - 1;
        if op == b'M' && (row..end).contains(&target) {
            return Err("Move destination is inside the source range");
        }
        target + usize::from(side == b'A')
    } else {
        0
    };
    // This bounded plan stores only indices/blank markers, not repeated source bytes.
    let mut plan = Vec::with_capacity(rows);
    let cursor = match op {
        b'I' | b'R' => {
            plan.extend((0..=row).map(Some));
            plan.extend(std::iter::repeat_n(
                if op == b'I' { None } else { Some(row) },
                count,
            ));
            plan.extend((row + 1..source.len()).map(Some));
            row + 1
        }
        b'D' => {
            plan.extend((0..row).map(Some));
            plan.extend((end..source.len()).map(Some));
            if plan.is_empty() {
                plan.push(None);
            }
            row.min(rows - 1)
        }
        b'C' => {
            plan.extend((0..destination).map(Some));
            plan.extend((row..end).map(Some));
            plan.extend((destination..source.len()).map(Some));
            destination
        }
        b'M' => {
            plan.extend((0..source.len()).map(Some));
            let moved: Vec<_> = plan.drain(row..end).collect();
            let insertion = if destination >= end {
                destination - count
            } else {
                destination
            };
            plan.splice(insertion..insertion, moved);
            insertion
        }
        _ => unreachable!(),
    };
    let mut bytes = plan.len() - 1;
    for index in plan.iter().flatten() {
        bytes = bytes
            .checked_add(source[*index].len())
            .ok_or("Source size overflow")?;
        if bytes > MAX_BYTES {
            return Err("Result exceeds 65536 UTF8 bytes");
        }
    }
    let lines: Vec<_> = plan
        .into_iter()
        .map(|index| index.map(|i| source[i].clone()).unwrap_or_default())
        .collect();
    validate_lines(&lines)?;
    if lines == source {
        return Ok(None);
    }
    Ok(Some(Edit { lines, row: cursor }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(text: &str) -> Vec<String> {
        text.split('\n').map(str::to_owned).collect()
    }
    #[test]
    fn a_line_result_cannot_introduce_or_retain_nul_source() {
        let s = source("a\0b\ngood");
        assert!(apply(&s, 0, "R").is_err());
        assert!(apply(&s, 1, "M B1").is_err());
        let edit = apply(&s, 0, "D").unwrap().unwrap();
        assert_eq!(edit.lines, ["good"]);
        assert_eq!(s, source("a\0b\ngood"));
    }
    #[test]
    fn all_five_operations_preserve_original_destination_anchors_and_row_order() {
        let s = source("A\nB\nC\nD");
        for (row, command, expected, cursor) in [
            (0, "I2", "A\n\n\nB\nC\nD", 1),
            (1, "D2", "A\nD", 1),
            (1, "r2", "A\nB\nB\nB\nC\nD", 2),
            (0, "C2 A4", "A\nB\nC\nD\nA\nB", 4),
            (2, "C2 B1", "C\nD\nA\nB\nC\nD", 0),
            (0, "M2 A4", "C\nD\nA\nB", 2),
            (2, "M2 B1", "C\nD\nA\nB", 0),
        ] {
            let result = apply(&s, row, command).unwrap().unwrap();
            assert_eq!(result.lines, source(expected), "{command}");
            assert_eq!(result.row, cursor);
        }
    }
    #[test]
    fn malformed_ranges_counts_and_move_overlap_are_refused_without_modifying_input() {
        let s = source("A\nB\nC\nD");
        let original = s.clone();
        for cmd in [
            "",
            "D0",
            "R1000",
            "D9",
            "I99999999999999999999999",
            "C",
            "M1",
            "C1 A0",
            "C2 B9",
            "M2 B2",
            "C2A3",
            "R2 X",
            "C1 A3 X",
            "Ｄ1",
            "C1 é2",
        ] {
            assert!(apply(&s, 0, cmd).is_err(), "{cmd}");
            assert_eq!(s, original);
        }
        assert!(apply(&[], 0, "I").is_err());
        assert!(apply(&s, 4, "D").is_err());
    }
    #[test]
    fn byte_limit_counts_utf8_and_newline_separators_before_payload_expansion() {
        let s = vec!["X".repeat(65535)];
        assert_eq!(
            apply(&s, 0, "I").unwrap().unwrap().lines.join("\n").len(),
            65536
        );
        assert!(apply(&["X".repeat(65536)], 0, "I").is_err());
        assert!(apply(&["é".repeat(32768)], 0, "R999").is_err());
        let empty = vec![String::new(); 65537];
        assert!(apply(&empty, 0, "I").is_err());
        assert_eq!(
            apply(&empty, 0, "D999").unwrap().unwrap().lines.len(),
            64538
        );
    }
    #[test]
    fn whole_line_unicode_copy_self_and_noop_moves_keep_exact_content() {
        let s = source("é\tONE\n界TWO\nEND");
        assert_eq!(
            apply(&s, 0, "C2 A1").unwrap().unwrap().lines,
            source("é\tONE\né\tONE\n界TWO\n界TWO\nEND")
        );
        assert!(apply(&s, 0, "M1 B2").unwrap().is_none());
        assert!(apply(&s, 1, "M1 A1").unwrap().is_none());
    }
    #[test]
    fn deleting_all_and_inserting_or_repeating_empty_source_remain_valid() {
        assert_eq!(
            apply(&source("A\nB"), 0, "D2").unwrap().unwrap().lines,
            vec![String::new()]
        );
        assert!(apply(&[String::new()], 0, "D").unwrap().is_none());
        assert_eq!(
            apply(&[String::new()], 0, "I999")
                .unwrap()
                .unwrap()
                .lines
                .len(),
            1000
        );
        assert_eq!(
            apply(&source("A"), 0, "R").unwrap().unwrap().lines,
            source("A\nA")
        );
    }
}
