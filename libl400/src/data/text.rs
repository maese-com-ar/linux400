//! Existing lexical text checks; calendar/numeric validity remains a backend obligation.
use super::{Error, FieldType, Result};
fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn date(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| matches!(i, 4 | 7) || c.is_ascii_digit())
        && &b[..4] != b"0000"
}
fn time(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 8
        && b[2] == b':'
        && b[5] == b':'
        && b.iter()
            .enumerate()
            .all(|(i, c)| matches!(i, 2 | 5) || c.is_ascii_digit())
        && &b[..2] < b"24".as_slice()
        && &b[3..5] < b"60".as_slice()
        && &b[6..] < b"60".as_slice()
}
impl FieldType {
    pub(crate) fn validate_text(&self, value: &Option<String>) -> Result<()> {
        let Some(value) = value else {
            return Ok(());
        };
        let valid = match self {
            Self::Char(length) => value.chars().count() <= *length as usize,
            Self::Date => date(value),
            Self::Time => time(value),
            Self::Timestamp => {
                value.is_ascii()
                    && value.len() >= 19
                    && date(&value[..10])
                    && &value[10..11] == " "
                    && time(&value[11..19])
                    && (value.len() == 19
                        || ((21..=26).contains(&value.len())
                            && value.as_bytes()[19] == b'.'
                            && value.as_bytes()[20..].iter().all(u8::is_ascii_digit)))
            }
            _ => true,
        };
        if !valid {
            return Err(invalid(
                "Value exceeds field length or requires canonical DATE, TIME or TIMESTAMP text",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_counts_unicode_characters_and_keeps_null_distinct_from_empty() {
        FieldType::Char(1).validate_text(&Some("é".into())).unwrap();
        FieldType::Char(1).validate_text(&None).unwrap();
        FieldType::Char(1)
            .validate_text(&Some(String::new()))
            .unwrap();
        assert!(
            FieldType::Char(1)
                .validate_text(&Some("éx".into()))
                .is_err()
        );
    }
    #[test]
    fn temporal_checks_remain_lexical_without_pretending_to_validate_calendar() {
        for (kind, good, bad) in [
            (FieldType::Date, "2026-10-24", "0000-10-24"),
            (FieldType::Time, "23:59:59", "24:00:00"),
            (
                FieldType::Timestamp,
                "2026-10-24 23:59:59.123456",
                "2026-10-24 23:59:59.1234567",
            ),
        ] {
            kind.validate_text(&Some(good.into())).unwrap();
            assert!(kind.validate_text(&Some(bad.into())).is_err());
        }
        // Existing lexical contract: a real backend must check calendar validity.
        FieldType::Date
            .validate_text(&Some("2026-02-31".into()))
            .unwrap();
    }
}
