//! Existing source-member contract: at most 65536 UTF-8 bytes, including LF,
//! and no NUL. Only input validation/read bounding, no write or runtime service.
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub(super) const MAX_BYTES: usize = 65536;
const CAPACITY: &str = "Source exceeds 65536 UTF-8 bytes including line separators";
const NUL: &str = "Source contains NUL";

pub(super) fn validate_text(text: &str) -> Result<(), &'static str> {
    if text.len() > MAX_BYTES {
        return Err(CAPACITY);
    }
    if text.as_bytes().contains(&0) {
        return Err(NUL);
    }
    Ok(())
}
fn byte_len(lines: &[String]) -> Result<usize, &'static str> {
    lines
        .iter()
        .try_fold(lines.len().saturating_sub(1), |n, s| {
            n.checked_add(s.len()).ok_or(CAPACITY)
        })
}
pub(super) fn validate_lines(lines: &[String]) -> Result<usize, &'static str> {
    let bytes = byte_len(lines)?;
    if bytes > MAX_BYTES {
        return Err(CAPACITY);
    }
    if lines.iter().any(|s| s.as_bytes().contains(&0)) {
        return Err(NUL);
    }
    Ok(bytes)
}
/// Admission before an individual insertion. Existing text is already loaded
/// and validated; a rejected key never creates an undo snapshot or changes it.
pub(super) fn check_growth(lines: &[String], added: usize) -> Result<(), &'static str> {
    if byte_len(lines)?
        .checked_add(added)
        .is_none_or(|n| n > MAX_BYTES)
    {
        return Err(CAPACITY);
    }
    Ok(())
}
fn read_bounded(reader: impl Read) -> io::Result<String> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, CAPACITY));
    }
    let text = String::from_utf8(bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.utf8_error()))?;
    validate_text(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(text)
}
pub(super) fn read_local(path: &Path) -> io::Result<String> {
    read_bounded(File::open(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundary_counts_utf8_bytes_and_newline_separators() {
        let lines = vec!["é".repeat(32767), "x".into()];
        assert_eq!(validate_lines(&lines), Ok(MAX_BYTES));
        assert!(validate_text(&lines.join("\n")).is_ok());
        assert!(check_growth(&lines, 0).is_ok());
        assert!(check_growth(&lines, 1).is_err());
        assert!(validate_lines(&vec!["".into(); MAX_BYTES + 1]).is_ok());
        assert!(validate_lines(&vec!["".into(); MAX_BYTES + 2]).is_err());
    }
    #[test]
    fn nul_and_overflow_are_rejected_without_truncation_or_allocation_of_a_result() {
        assert!(validate_text("a\0b").is_err());
        assert!(validate_lines(&["a\0b".into()]).is_err());
        assert!(validate_text(&"é".repeat(MAX_BYTES / 2 + 1)).is_err());
        assert!(check_growth(&["x".into()], usize::MAX).is_err());
    }
    #[test]
    fn reader_stops_at_limit_plus_one_and_rejects_invalid_text() {
        let mut cursor = io::Cursor::new(vec![b'a'; 2 * MAX_BYTES]);
        assert_eq!(
            read_bounded(&mut cursor).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(cursor.position(), (MAX_BYTES + 1) as u64);
        assert_eq!(
            read_bounded(io::Cursor::new(vec![b'x'; MAX_BYTES]))
                .unwrap()
                .len(),
            MAX_BYTES
        );
        for bytes in [b"a\0b".to_vec(), vec![0xff]] {
            assert_eq!(
                read_bounded(io::Cursor::new(bytes)).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }
}
