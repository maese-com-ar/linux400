//! Compiler output mode. The authenticated daemon imports only ELF bytes and
//! assigns final catalog metadata itself; temporary compiler xattrs are untrusted.
use std::ffi::OsStr;

pub const ARTIFACT_ONLY_ENV: &str = "L400_TOOLCHAIN_ARTIFACT_ONLY";

fn requested(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("1"))
}

/// Explicit per-process output mode, not an authority or authentication token.
/// Standalone compilers retain strict cataloging unless the value is exactly 1.
pub fn artifact_only_requested() -> bool {
    requested(std::env::var_os(ARTIFACT_ONLY_ENV).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_mode_is_explicit_and_never_inferred_from_invalid_values() {
        assert!(requested(Some(OsStr::new("1"))));
        for value in [
            None,
            Some(""),
            Some("0"),
            Some("true"),
            Some(" 1"),
            Some("1 "),
        ] {
            assert!(!requested(value.map(OsStr::new)));
        }
    }
}
