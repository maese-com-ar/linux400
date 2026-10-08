//! Stable native temporal text and shared database range constraints.
use super::*;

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
    pub(super) fn validate_text(&self, value: &Option<String>) -> Result<()> {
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
    pub(super) fn projection(&self, column: &str) -> String {
        match self {
            Self::Date => format!("to_char({column},'YYYY-MM-DD')"),
            Self::Time => format!("to_char(DATE '2000-01-01'+{column},'HH24:MI:SS')"),
            Self::Timestamp => format!("to_char({column},'YYYY-MM-DD HH24:MI:SS.US')"),
            _ => format!("{column}::text"),
        }
    }
    // Form matches PostgreSQL's canonical constraint display. The exact check
    // protects SQL writes too and is verified by CHKOBJINT and retained by copy.
    pub(super) fn temporal_constraint(&self, column: &str) -> Option<String> {
        let (kind, lower, upper) = match self {
            Self::Date => ("date", "0001-01-01", "9999-12-31"),
            Self::Time => ("time without time zone", "00:00:00", "23:59:59"),
            Self::Timestamp => (
                "timestamp without time zone",
                "0001-01-01 00:00:00",
                "9999-12-31 23:59:59.999999",
            ),
            _ => return None,
        };
        Some(format!(
            "CHECK ((({column} >= '{lower}'::{kind}) AND ({column} <= '{upper}'::{kind})))"
        ))
    }
}
