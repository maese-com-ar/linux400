//! PostgreSQL temporal projections and SQL constraints.
use super::*;

impl FieldType {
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
