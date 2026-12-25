//! PostgreSQL conversion and dialect; shared contracts never import the driver.
use super::{Error, FieldType, Job, Result};
use crate::data::{BackendFailure, CatalogLookup, ServerDiagnostic};

impl From<::postgres::Error> for Error {
    fn from(error: ::postgres::Error) -> Self {
        let diagnostic = error.as_db_error().map(|db| ServerDiagnostic {
            sqlstate: db.code().code().into(),
            message: db.message().into(),
        });
        Self::Database(BackendFailure::new("PostgreSQL", error, diagnostic))
    }
}
impl CatalogLookup for Job {
    fn contains_file(&self, library: &str, name: &str) -> Result<bool> {
        Job::contains_file(self, library, name)
    }
}
impl FieldType {
    pub(super) fn sql(&self) -> Result<String> {
        self.validate()?;
        Ok(match self {
            Self::Char(length) => format!("varchar({length})"),
            Self::Decimal { precision, scale } => format!("numeric({precision},{scale})"),
            Self::Int64 => "bigint".into(),
            Self::Date => "date".into(),
            Self::Time => "time(0) without time zone".into(),
            Self::Timestamp => "timestamp(6) without time zone".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;
    #[test]
    fn postgres_type_spellings_and_rejections_are_unchanged() {
        for (kind, sql) in [
            (FieldType::Char(1_048_576), "varchar(1048576)"),
            (
                FieldType::Decimal {
                    precision: 63,
                    scale: 20,
                },
                "numeric(63,20)",
            ),
            (FieldType::Int64, "bigint"),
            (FieldType::Date, "date"),
            (FieldType::Time, "time(0) without time zone"),
            (FieldType::Timestamp, "timestamp(6) without time zone"),
        ] {
            assert_eq!(kind.sql().unwrap(), sql);
        }
        assert!(
            FieldType::Decimal {
                precision: 64,
                scale: 0
            }
            .sql()
            .is_err()
        );
        assert!(FieldType::Char(0).sql().is_err());
    }
    #[test]
    fn actual_driver_configuration_error_retains_native_source_without_connection() {
        let native = "port=not-a-number"
            .parse::<::postgres::Config>()
            .unwrap_err();
        let before = native.to_string();
        assert!(native.as_db_error().is_none());
        let error = Error::from(native);
        assert_eq!(error.detail(), before);
        assert_eq!(
            error.to_string(),
            format!("Database operation failed: {before}")
        );
        let Error::Database(ref failure) = error else {
            unreachable!()
        };
        assert_eq!(failure.backend(), "PostgreSQL");
        assert!(failure.diagnostic().is_none());
        assert!(
            error
                .source()
                .unwrap()
                .source()
                .unwrap()
                .downcast_ref::<::postgres::Error>()
                .is_some()
        );
    }
}
