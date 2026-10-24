//! Logical catalog metadata; not a native row handle or authority capability.
use super::{Error, Field, Result};
fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

pub const FIRST_MEMBER: &str = "PF_MEMBER";

#[derive(Clone, Debug)]
pub struct FileDefinition {
    pub(crate) id: i64,
    pub(crate) library: String,
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
    pub(crate) keys: Vec<String>,
    pub(crate) descending: Vec<String>,
    pub(crate) base_id: Option<i64>,
    pub(crate) owner_uid: i64,
    pub(crate) dds_source: Option<String>,
}

pub(crate) fn name(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty()
        || value.len() > 63
        || !value.as_bytes()[0].is_ascii_alphabetic()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(invalid(
            "Database names require 1–63 ASCII letters, digits or underscores, beginning with a letter",
        ));
    }
    Ok(value.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_names_preserve_trim_case_and_full_existing_limit() {
        assert_eq!(name(" qgpl_1 ").unwrap(), "QGPL_1");
        assert_eq!(name(&"a".repeat(63)).unwrap(), "A".repeat(63));
        assert_eq!(FIRST_MEMBER, crate::postgres::FIRST_MEMBER);
    }
    #[test]
    fn invalid_components_never_become_catalog_names() {
        for value in [
            "",
            " ",
            "1FILE",
            "A/B",
            "..",
            "F-1",
            "é",
            "A\0B",
            &"a".repeat(64),
        ] {
            assert_eq!(
                name(value).unwrap_err().to_string(),
                "Database names require 1–63 ASCII letters, digits or underscores, beginning with a letter"
            );
        }
    }
}
