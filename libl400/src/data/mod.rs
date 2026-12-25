//! Shared data contracts. No SQL dialect, connection, credentials or storage selection.
pub(crate) mod commands;
mod error;
mod fields;
mod model;
pub(crate) mod operations;
mod text;
pub(crate) mod transfer;
pub(crate) use model::name;
pub use model::{FIRST_MEMBER, FileDefinition};
mod session;
pub use error::{BackendFailure, Error, Result, ServerDiagnostic};
pub use fields::{Field, FieldType, Values};
pub(crate) use session::{
    CatalogRow, CopyTarget, Engine, JobSession, ResourceBinding, ResourceDialect, ResourceHealth,
    open_session, routes_command,
};

/// Namespace collision lookup on the caller's existing data session.
/// This does not grant read access, open a session, or reserve the name.
/// Implementations must retain their existing scope and authorization rules.
pub trait CatalogLookup {
    fn contains_file(&self, library: &str, name: &str) -> Result<bool>;
}

/// A configured provider error must propagate; it is never an empty catalog.
pub(crate) fn require_name_available(
    catalog: Option<&dyn CatalogLookup>,
    library: &str,
    name: &str,
) -> Result<()> {
    if let Some(catalog) = catalog
        && catalog.contains_file(library, name)?
    {
        return Err(Error::Invalid("Name occupied by database file".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Catalog {
        answer: RefCell<Option<Result<bool>>>,
        calls: RefCell<Vec<(String, String)>>,
    }
    impl CatalogLookup for Catalog {
        fn contains_file(&self, library: &str, name: &str) -> Result<bool> {
            self.calls.borrow_mut().push((library.into(), name.into()));
            self.answer.borrow_mut().take().expect("one lookup only")
        }
    }
    fn catalog(answer: Result<bool>) -> Catalog {
        Catalog {
            answer: RefCell::new(Some(answer)),
            calls: RefCell::new(vec![]),
        }
    }
    #[test]
    fn configured_catalog_is_queried_once_with_exact_caller_scope() {
        for occupied in [true, false] {
            let c = catalog(Ok(occupied));
            let result = require_name_available(Some(&c), "QTEMP", "APPFILE");
            assert_eq!(result.is_err(), occupied);
            if occupied {
                assert_eq!(
                    result.unwrap_err().to_string(),
                    "Name occupied by database file"
                );
            }
            assert_eq!(*c.calls.borrow(), [("QTEMP".into(), "APPFILE".into())]);
        }
    }
    #[test]
    fn lookup_error_is_retained_without_fallback_or_second_query() {
        let c = catalog(Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "lookup failed",
        )
        .into()));
        let err = require_name_available(Some(&c), "QGPL", "ITEMS").unwrap_err();
        assert!(matches!(&err, Error::Io(e) if e.kind()==std::io::ErrorKind::TimedOut));
        assert_eq!(c.calls.borrow().len(), 1);
    }
    #[test]
    fn unconfigured_catalog_remains_explicitly_absent() {
        require_name_available(None, "QGPL", "ITEMS").unwrap();
    }
}
