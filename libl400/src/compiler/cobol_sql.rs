//! COBSQL2 compile transport; no SQL execution, object authority or new ABI.
use std::{collections::BTreeMap, ffi::OsString};
/// Same prefix subset as COBSQL2. Generated host suffixes must fit C's 40 byte bound.
pub fn validate_prefix(p: &str) -> Result<(), String> {
    if p.is_empty()
        || p.len() > 14
        || !p.as_bytes()[0].is_ascii_uppercase()
        || !p
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        || p.ends_with('-')
        || p.contains("--")
        || p == "L400"
        || p.starts_with("L400-")
    {
        return Err("SQLPREFIX requires1..14 uppercase ASCII letters/digits/hyphens,initial letter,no trailing/double hyphen or reserved L400 namespace".into());
    }
    Ok(())
}
/// SQL-prefix presence is explicit; member type never grants context or authority.
pub fn options(command: &str, fields: &BTreeMap<String, String>) -> Result<Option<String>, String> {
    let Some(p) = fields.get("SQLPREFIX") else {
        return Ok(None);
    };
    if !matches!(command, "CRTCBLMOD" | "CRTCBLPGM") {
        return Err("SQLPREFIX applies only to CRTCBLMOD/CRTCBLPGM".into());
    }
    if p == "*NONE" {
        return Ok(None);
    }
    validate_prefix(p)?;
    if fields
        .get("SRCFMT")
        .is_some_and(|f| !f.eq_ignore_ascii_case("*FREE"))
        || (command == "CRTCBLPGM" && fields.contains_key("MODULE"))
        || ["INCSRCFILE", "INCSRCMBR", "ENTRY"]
            .iter()
            .any(|k| fields.contains_key(*k))
    {
        return Err("COBSQL2 requires free source, no includes/entry/static module binding".into());
    }
    Ok(Some(p.clone()))
}
pub fn arguments(prefix: Option<&str>) -> Result<Vec<OsString>, String> {
    match prefix {
        None => Ok(vec![]),
        Some(p) => {
            validate_prefix(p)?;
            Ok(vec!["--sql-prefix".into(), p.into()])
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cobsql2_transport_is_explicit_for_programs_and_modules() {
        let mut f = BTreeMap::from([("SQLPREFIX".into(), "CSQL".into())]);
        assert_eq!(options("CRTCBLMOD", &f).unwrap(), Some("CSQL".into()));
        assert_eq!(
            arguments(Some("C-SQL")).unwrap(),
            vec![OsString::from("--sql-prefix"), "C-SQL".into()]
        );
        for c in ["CRTPGM", "CRTRPGPGM"] {
            assert!(options(c, &f).is_err());
        }
        for (k, v) in [
            ("SRCFMT", "*FIXED"),
            ("INCSRCFILE", "L/S"),
            ("INCSRCMBR", "M"),
            ("ENTRY", "X"),
        ] {
            f.insert(k.into(), v.into());
            assert!(options("CRTCBLMOD", &f).is_err());
            f.remove(k);
        }
        assert!(options("CRTCBLPGM", &f).unwrap().is_some());
        f.insert("MODULE".into(), "L/M".into());
        assert!(options("CRTCBLPGM", &f).is_err());
        f.remove("MODULE");
        f.insert("SQLPREFIX".into(), "*NONE".into());
        assert_eq!(options("CRTCBLMOD", &f).unwrap(), None);
        assert!(options("CRTCBLPGM", &BTreeMap::new()).unwrap().is_none());
    }
    #[test]
    fn prefix_rejects_ambiguous_and_reserved_names() {
        for p in ["A", "C-SQL", "X1234567890123"] {
            validate_prefix(p).unwrap();
        }
        for p in [
            "",
            "a",
            "A_B",
            "A--B",
            "A-",
            "L400",
            "L400-X",
            "X12345678901234",
            "A B",
        ] {
            assert!(validate_prefix(p).is_err(), "{p}");
        }
    }
}
