use std::{error::Error as StdError, fmt};

/// Diagnostics supplied by a provider, never inferred from text or an I/O error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerDiagnostic {
    pub sqlstate: String,
    pub message: String,
}

/// Retains the native cause without exposing the provider's Rust type in the contract.
#[derive(Debug)]
pub struct BackendFailure {
    backend: &'static str,
    diagnostic: Option<ServerDiagnostic>,
    cause: Box<dyn StdError + Send + Sync>,
}
impl BackendFailure {
    pub fn new(
        backend: &'static str,
        cause: impl StdError + Send + Sync + 'static,
        diagnostic: Option<ServerDiagnostic>,
    ) -> Self {
        Self {
            backend,
            diagnostic,
            cause: Box::new(cause),
        }
    }
    pub fn backend(&self) -> &'static str {
        self.backend
    }
    pub fn diagnostic(&self) -> Option<&ServerDiagnostic> {
        self.diagnostic.as_ref()
    }
}
impl fmt::Display for BackendFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.cause, f)
    }
}
impl StdError for BackendFailure {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(self.cause.as_ref())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Native SQL request failed: {0:?}")]
    EmbeddedSql(crate::embedded_sql::wire::Fault),
    #[error("{0}")]
    Invalid(String),
    #[error("Database operation failed: {0}")]
    Database(#[source] BackendFailure),
    #[error("I/O operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Catalog format error: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    /// Use only at a known input check, before sending the requested operation.
    /// A provider error after dispatch can have effects even if it is Invalid.
    pub(crate) fn parameter(message: impl Into<String>) -> Self {
        Self::EmbeddedSql(crate::embedded_sql::wire::Fault::local("22023", message))
    }
    pub(crate) fn before_command(self) -> Self {
        match self {
            Self::Invalid(message) => Self::parameter(message),
            other => other,
        }
    }
    pub fn detail(&self) -> String {
        match self {
            Self::EmbeddedSql(fault) => fault.message.clone(),
            Self::Database(error) => error
                .diagnostic()
                .map(|db| format!("SQLSTATE({}) {}", db.sqlstate, db.message))
                .unwrap_or_else(|| error.to_string()),
            other => other.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_cause_and_server_diagnostic_remain_distinct() {
        let error = Error::Database(BackendFailure::new(
            "synthetic-contract-only",
            std::io::Error::other("native display"),
            Some(ServerDiagnostic {
                sqlstate: "23505".into(),
                message: "server diagnostic".into(),
            }),
        ));
        assert_eq!(
            error.to_string(),
            "Database operation failed: native display"
        );
        assert_eq!(error.detail(), "SQLSTATE(23505) server diagnostic");
        let Error::Database(ref backend) = error else {
            unreachable!()
        };
        assert_eq!(backend.backend(), "synthetic-contract-only");
        assert!(
            error
                .source()
                .unwrap()
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .is_some()
        );
    }
    #[test]
    fn transport_failure_never_acquires_invented_sqlstate() {
        let failure = BackendFailure::new(
            "synthetic-contract-only",
            std::io::Error::other("disconnected"),
            None,
        );
        assert!(failure.diagnostic().is_none());
        let error = Error::Database(failure);
        assert_eq!(error.detail(), "disconnected");
    }
    #[test]
    fn local_error_display_detail_and_conversion_are_preserved() {
        let error = Error::Invalid("bad field".into());
        assert_eq!(error.detail(), "bad field");
        let io: Error = std::io::Error::other("disk").into();
        assert_eq!(io.detail(), "I/O operation failed: disk");
        let json: Error = serde_json::from_str::<u8>("invalid").unwrap_err().into();
        assert!(json.detail().starts_with("Catalog format error: "));
    }
}
