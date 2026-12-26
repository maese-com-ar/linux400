//! Keep the selected catalog row stable when changing screens.
use crate::cl_parser::{checked_command, extract_command_arg};
use crate::session::SessionContext;
use l400::cl::{decode_value, quote_value};
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(super) struct Selection {
    pub spec: String,
    pub kind: Option<String>,
    pub identity: Option<String>,
}

impl Selection {
    pub fn from_command(command: &str) -> Option<Self> {
        let tokens = checked_command(command).ok()?;
        let args = tokens.get(1..)?;
        let field = |key| extract_command_arg(args, key).map(|raw| decode_value(&raw));
        for (index, token) in args.iter().enumerate() {
            match l400::cl::named_argument(token).ok()? {
                Some((key, _)) if matches!(key.as_str(), "OBJ" | "LIB" | "OBJTYPE" | "OBJID") => {}
                None if index == 0 && field("OBJ").is_none() => {}
                _ => return None,
            }
        }
        let mut spec = field("OBJ")
            .or_else(|| {
                args.first()
                    .filter(|value| !value.contains('('))
                    .map(|raw| decode_value(raw))
            })?
            .to_ascii_uppercase();
        if let Some(lib) = field("LIB") {
            if spec.contains('/') {
                return None;
            }
            spec = format!("{}/{spec}", lib.to_ascii_uppercase());
        }
        Some(Self {
            spec,
            kind: field("OBJTYPE").map(|kind| kind.to_ascii_uppercase()),
            identity: field("OBJID"),
        })
    }

    pub fn arguments(&self, with_id: bool) -> Vec<String> {
        let mut arguments = vec![format!("OBJ({})", quote_value(&self.spec))];
        if let Some(kind) = &self.kind {
            arguments.push(format!("OBJTYPE({})", quote_value(kind)));
        }
        if with_id && let Some(id) = &self.identity {
            arguments.push(format!("OBJID({})", quote_value(id)));
        }
        arguments
    }

    pub fn describe(
        &mut self,
        session: &SessionContext,
    ) -> Result<BTreeMap<String, String>, String> {
        let mut rows = session.catalog_objects("DSPOBJD", &self.arguments(false))?;
        if rows.len() != 1 {
            return Err("Select one object. Specify OBJTYPE when names coincide.".into());
        }
        let row = rows.remove(0);
        self.pin(&row)?;
        Ok(row)
    }

    fn pin(&mut self, row: &BTreeMap<String, String>) -> Result<(), String> {
        let field = |key: &str| {
            row.get(key)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("Catalog omitted {key}"))
        };
        let id = field("ID")?;
        let kind = field("TYPE")?;
        if self
            .identity
            .as_ref()
            .is_some_and(|expected| expected != id)
            || self
                .kind
                .as_ref()
                .is_some_and(|expected| expected != "*ALL" && expected != kind)
        {
            return Err("Object changed. Return to the catalog and refresh.".into());
        }
        self.spec = format!("{}/{}", field("LIBRARY")?, field("NAME")?);
        self.kind = Some(kind.clone());
        self.identity = Some(id.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_catalog_navigation_binds_name_kind_and_identity() {
        for invalid in [
            "DSPOBJD OLD OBJ(NEW)",
            "DSPOBJD OBJ(A/ONE) LIB(B)",
            "DSPOBJD OBJ(A/ONE) BAD(x)",
        ] {
            assert!(Selection::from_command(invalid).is_none());
        }
        let mut target =
            Selection::from_command("DSPOBJD OBJ('both') LIB(app) OBJTYPE(*pgm) OBJID(ab01)")
                .unwrap();
        let mut row = BTreeMap::from([
            ("NAME".into(), "BOTH".into()),
            ("LIBRARY".into(), "APP".into()),
            ("ID".into(), "41".into()),
            ("TYPE".into(), "*FILE".into()),
        ]);
        assert!(target.pin(&row).is_err());
        row.insert("TYPE".into(), "*PGM".into());
        assert!(target.pin(&row).is_err());
        row.insert("ID".into(), "ab01".into());
        target.pin(&row).unwrap();
        let command = format!("DSPOBJAUT {}", target.arguments(true).join(" "));
        let next = Selection::from_command(&command).unwrap();
        assert_eq!(next.spec, "APP/BOTH");
        assert_eq!(next.kind.as_deref(), Some("*PGM"));
        assert_eq!(next.identity.as_deref(), Some("ab01"));
        assert_eq!(next.arguments(false).len(), 2);
    }
}
