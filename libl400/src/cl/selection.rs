//! The console and the service must agree on every part of a selection.
//! An extra token must never widen a query or redirect a later row action.
use super::{SyntaxError, decode_value, encode_field, named_argument};
use crate::object::validate_object_name;
use std::collections::BTreeMap;

pub(crate) fn normalize_selection(
    command: &str,
    args: &mut Vec<String>,
) -> Result<(), SyntaxError> {
    *args = match command {
        "WRKLIB" => vec![encode_field("LIB", &library_selector(args)?)],
        "WRKMBRPDM" => MemberSelection::parse(args)?.arguments(),
        "DSPPFM" => DisplayMember::parse(args)?.arguments(),
        _ => return Ok(()),
    };
    Ok(())
}

fn fields(
    args: &[String],
    first: &str,
    optional: &[&str],
) -> Result<BTreeMap<String, String>, SyntaxError> {
    let mut values = BTreeMap::new();
    for (index, arg) in args.iter().enumerate() {
        let (key, value) = match named_argument(arg)? {
            Some((key, value)) if key == first || optional.contains(&key.as_str()) => (key, value),
            None if index == 0 => (first.to_owned(), arg.clone()),
            _ => return Err(SyntaxError::new(0, "Unexpected selection parameter")),
        };
        let value = decode_value(&value).to_ascii_uppercase();
        if value.is_empty() || values.insert(key.clone(), value).is_some() {
            return Err(SyntaxError::new(0, format!("Empty or repeated {key}")));
        }
    }
    Ok(values)
}

fn valid_library(name: &str) -> bool {
    matches!(name, "*CURLIB" | "*LIBL") || validate_object_name(name).is_ok()
}

pub(super) fn valid_file(spec: &str) -> bool {
    let (lib, name) = spec.split_once('/').unwrap_or(("*LIBL", spec));
    valid_library(lib) && validate_object_name(name).is_ok()
}

fn valid_pattern(value: &str) -> bool {
    value == "*ALL" || validate_object_name(value.strip_suffix('*').unwrap_or(value)).is_ok()
}

/// Match a validated exact name or trailing wildcard, never a substring.
pub fn selection_matches(value: &str, name: &str) -> bool {
    value == "*ALL"
        || value
            .strip_suffix('*')
            .map_or(value == name, |prefix| name.starts_with(prefix))
}

pub fn library_selector(args: &[String]) -> Result<String, SyntaxError> {
    let value = fields(args, "LIB", &[])?
        .remove("LIB")
        .unwrap_or_else(|| "*ALL".into());
    if !matches!(value.as_str(), "*ALLUSR" | "*CURLIB" | "*LIBL") && !valid_pattern(&value) {
        return Err(SyntaxError::new(0, "Invalid WRKLIB library selector"));
    }
    Ok(value)
}

#[derive(Debug, PartialEq, Eq)]
pub struct MemberSelection {
    pub file: String,
    pub pattern: String,
}

impl MemberSelection {
    pub fn parse(args: &[String]) -> Result<Self, SyntaxError> {
        let mut values = fields(args, "FILE", &["MBR"])?;
        let file = values.remove("FILE").unwrap_or_default();
        let pattern = values.remove("MBR").unwrap_or_else(|| "*ALL".into());
        if !valid_file(&file) || !valid_pattern(&pattern) {
            return Err(SyntaxError::new(
                0,
                "Use WRKMBRPDM FILE(library/file) and optional MBR(name or prefix*)",
            ));
        }
        Ok(Self { file, pattern })
    }
    pub fn arguments(&self) -> Vec<String> {
        let mut args = vec![encode_field("FILE", &self.file)];
        if self.pattern != "*ALL" {
            args.push(encode_field("MBR", &self.pattern));
        }
        args
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct DisplayMember {
    pub file: String,
    pub member: String,
    pub update: bool,
    pub edit_detail: bool,
}

impl DisplayMember {
    pub fn parse(args: &[String]) -> Result<Self, SyntaxError> {
        let mut values = fields(args, "FILE", &["LIB", "MBR", "LOCK", "DETAIL"])?;
        let mut file = values.remove("FILE").unwrap_or_default();
        if let Some(lib) = values.remove("LIB") {
            if file.contains('/') {
                return Err(SyntaxError::new(0, "LIB requires an unqualified FILE"));
            }
            file = format!("{lib}/{file}");
        }
        let member = values.remove("MBR").unwrap_or_else(|| "*FIRST".into());
        if !valid_file(&file) || member != "*FIRST" && validate_object_name(&member).is_err() {
            return Err(SyntaxError::new(
                0,
                "Use DSPPFM FILE(library/file) and optional MBR(name)",
            ));
        }
        let update = match values.get("LOCK").map(String::as_str) {
            None | Some("*NONE") => false,
            Some("*UPDATE") => true,
            _ => return Err(SyntaxError::new(0, "LOCK requires *NONE or *UPDATE")),
        };
        let edit_detail = match values.get("DETAIL").map(String::as_str) {
            None | Some("*DATA") => false,
            Some("*EDIT") => true,
            _ => return Err(SyntaxError::new(0, "DETAIL requires *DATA or *EDIT")),
        };
        Ok(Self {
            file,
            member,
            update,
            edit_detail,
        })
    }

    pub fn target(&self) -> Vec<String> {
        vec![
            encode_field("FILE", &self.file),
            encode_field("MBR", &self.member),
        ]
    }

    pub fn arguments(&self) -> Vec<String> {
        let mut args = self.target();
        if self.update {
            args.push("LOCK(*UPDATE)".into());
        }
        if self.edit_detail {
            args.push("DETAIL(*EDIT)".into());
        }
        args
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cl::tokenize;

    #[test]
    fn library_patterns_are_exact_or_start_at_the_first_character() {
        assert_eq!(library_selector(&[]).unwrap(), "*ALL");
        for name in ["*CURLIB", "*LIBL", "*ALLUSR", "*ALL", "DEMO*", "DEMO"] {
            assert_eq!(
                library_selector(&[format!("LIB('{}')", name.to_ascii_lowercase())]).unwrap(),
                name
            );
            assert_eq!(library_selector(&[name.into()]).unwrap(), name);
        }
        for value in [
            "LIB()",
            "LIB(*)",
            "L*(X)",
            "A*B",
            "A**",
            "Q LIB(TEST)",
            "TEXT(TEST)",
            "Q Q",
            "LIB(*BAD)",
        ] {
            assert!(
                library_selector(&tokenize(value).unwrap()).is_err(),
                "{value}"
            );
        }
        assert!(selection_matches("DEMO*", "DEMO1"));
        assert!(!selection_matches("DEMO*", "MYDEMO"));
        assert!(!selection_matches("DEMO", "DEMO1"));
    }

    #[test]
    fn source_filter_preserves_extensions_and_only_accepts_one_file() {
        let select = MemberSelection::parse(&tokenize("app/src MBR('ord*')").unwrap()).unwrap();
        assert!(selection_matches(&select.pattern, "ORDER.CL"));
        assert_eq!(select, MemberSelection::parse(&select.arguments()).unwrap());
        for query in [
            "MBR(A)",
            "FILE(A/B) C",
            "A FILE(B)",
            "X/A/B",
            "FILE(X) EXTRA(A)",
            "FILE(X) MBR(A*B)",
            "FILE(../F)",
        ] {
            assert!(
                MemberSelection::parse(&tokenize(query).unwrap()).is_err(),
                "{query}"
            );
        }
    }

    #[test]
    fn display_read_and_write_share_the_selected_file_and_member() {
        let query = DisplayMember::parse(
            &tokenize("LIB('app') file(orders) MBR('paid') lock(*update) DETAIL(*EDIT)").unwrap(),
        )
        .unwrap();
        assert_eq!(query.file, "APP/ORDERS");
        assert_eq!(query.member, "PAID");
        assert!(query.update);
        assert!(query.edit_detail);
        assert_eq!(query, DisplayMember::parse(&query.arguments()).unwrap());
        assert_eq!(query.target(), ["FILE='APP/ORDERS'", "MBR='PAID'"]);
        assert_eq!(
            DisplayMember::parse(&["orders".into()]).unwrap().member,
            "*FIRST"
        );
        for value in [
            "",
            "LIB(QGPL)",
            "FILE(APP/F) LIB(APP)",
            "FILE(F) LOCK(*BAD)",
            "FILE(F) LOCK()",
            "F MBR(../A)",
            "F LOCK(*UPDATE) LOCK(*NONE)",
            "F DETAIL(*UNKNOWN)",
            "F DETAIL(*EDIT) DETAIL(*DATA)",
            "F FILE(B)",
            "A B",
            "F LIB(*ALL)",
        ] {
            assert!(
                DisplayMember::parse(&tokenize(value).unwrap()).is_err(),
                "{value}"
            );
        }
    }
}
