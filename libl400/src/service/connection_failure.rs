//! Typed local error composition. Formatting deliberately does not echo either
//! cause; explicit inspectors may still access/format the preserved native data.
use std::{error::Error, fmt, io};

/// Both local failures, neither a transaction outcome nor a caller receipt.
/// `Display`/`Debug` omit cause messages. These borrowed accessors and `source()`
/// intentionally preserve native diagnostics; callers control their disclosure.
pub struct RequestCloseFailure {
    request: io::Error,
    close: io::Error,
}
impl RequestCloseFailure {
    pub fn request_error(&self) -> &io::Error {
        &self.request
    }
    pub fn close_error(&self) -> &io::Error {
        &self.close
    }
}
impl fmt::Display for RequestCloseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Request failed; SQL close failed without replay; both native causes retained")
    }
}
impl fmt::Debug for RequestCloseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RequestCloseFailure")
            .field("request_kind", &self.request.kind())
            .field("close_kind", &self.close.kind())
            .finish_non_exhaustive()
    }
}
impl Error for RequestCloseFailure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.close)
    }
}
pub(super) fn merge(request: io::Result<()>, close: io::Result<()>) -> io::Result<()> {
    match (request, close) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(request), Ok(())) => Err(request),
        (Ok(()), Err(close)) => Err(close),
        (Err(request), Err(close)) => Err(io::Error::other(RequestCloseFailure { request, close })),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn request_error() -> serde_json::Error {
        serde_json::from_slice::<crate::service::Request>(b"{").unwrap_err()
    }
    fn driver_error() -> ::postgres::Error {
        "port=not-an-integer"
            .parse::<::postgres::Config>()
            .unwrap_err()
    }
    #[test]
    fn combined_local_error_retains_both_actual_native_error_types() {
        let result = merge(
            Err(io::Error::other(request_error())),
            Err(io::Error::other(driver_error())),
        )
        .unwrap_err();
        let both = result
            .get_ref()
            .unwrap()
            .downcast_ref::<RequestCloseFailure>()
            .unwrap();
        assert!(
            both.request_error()
                .get_ref()
                .unwrap()
                .downcast_ref::<serde_json::Error>()
                .is_some()
        );
        assert!(
            both.close_error()
                .get_ref()
                .unwrap()
                .downcast_ref::<::postgres::Error>()
                .is_some()
        );
        let primary = Error::source(both)
            .unwrap()
            .downcast_ref::<io::Error>()
            .unwrap();
        assert!(std::ptr::eq(primary, both.close_error()));
        assert!(
            primary
                .get_ref()
                .unwrap()
                .downcast_ref::<::postgres::Error>()
                .is_some()
        );
    }
    #[test]
    fn single_failure_and_success_preserve_the_existing_outcomes() {
        assert!(merge(Ok(()), Ok(())).is_ok());
        let request = merge(
            Err(io::Error::new(io::ErrorKind::InvalidData, request_error())),
            Ok(()),
        )
        .unwrap_err();
        assert_eq!(request.kind(), io::ErrorKind::InvalidData);
        assert!(
            request
                .get_ref()
                .unwrap()
                .downcast_ref::<serde_json::Error>()
                .is_some()
        );
        let close = merge(
            Ok(()),
            Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                driver_error(),
            )),
        )
        .unwrap_err();
        assert_eq!(close.kind(), io::ErrorKind::ConnectionAborted);
        assert!(
            close
                .get_ref()
                .unwrap()
                .downcast_ref::<::postgres::Error>()
                .is_some()
        );
    }
    #[test]
    fn wrapper_formatting_omits_sensitive_cause_text_without_discarding_it() {
        // A test sentinel, not a fixture password or any real credential.
        const MARKER: &str = "DO_NOT_PRINT_TEST_CAUSE_DATA";
        let error =
            merge(Err(io::Error::other(MARKER)), Err(io::Error::other(MARKER))).unwrap_err();
        assert!(!format!("{error}").contains(MARKER));
        assert!(!format!("{error:?}").contains(MARKER));
        let both = error
            .get_ref()
            .unwrap()
            .downcast_ref::<RequestCloseFailure>()
            .unwrap();
        assert!(format!("{both}").contains("Request failed; SQL close failed"));
        assert!(!format!("{both:?}").contains(MARKER));
        assert_eq!(both.request_error().to_string(), MARKER);
        assert_eq!(both.close_error().to_string(), MARKER);
    }
}
