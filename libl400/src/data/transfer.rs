//! A bounded file set for administrative recovery. It carries no executable
//! statements, role names, paths or provider connection details.
use super::{Error, FIRST_MEMBER, Field, Result, name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Only the PostgreSQL transaction that staged this library may authorize its
/// publication after a restart. Never carry SQL or connection details in it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RestoreTransaction {
    pub cluster: i64,
    pub database: i64,
    pub xid: u64,
}

pub(crate) type PrepareRestore<'a> = dyn Fn(&RestoreTransaction) -> std::io::Result<()> + 'a;

pub(crate) const MAX_FILES: usize = 64;
pub(crate) const MAX_ROWS: usize = 16_384;
pub(crate) const MAX_DATA: usize = 16 * 1024 * 1024;
pub(crate) const MAX_MEMBERS: usize = 256;
pub(crate) const MAX_GRANTS: usize = 256;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileSet {
    pub library: String,
    // None selects every SQL file in a library. A single selection is a PF.
    pub selected: Option<String>,
    pub files: Vec<FileImage>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileImage {
    pub original: i64,
    pub name: String,
    pub owner: u32,
    pub text: String,
    pub fields: Vec<Field>,
    pub keys: Vec<String>,
    pub unique: bool,
    pub descending: Vec<String>,
    pub dds: Option<String>,
    pub base: Option<i64>,
    pub grants: Vec<Grant>,
    pub members: BTreeMap<String, i64>,
    // Canonical row text preserves exact decimal values, including values
    // wider than an IEEE double. The provider verifies each round trip.
    pub rows: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Grant {
    pub kind: String,
    pub subject: u32,
    pub label: String,
    pub level: i16,
}

fn require(ok: bool) -> Result<()> {
    ok.then_some(())
        .ok_or_else(|| Error::Invalid("Invalid or incomplete file save".into()))
}

fn canonical(id: &str) -> Result<()> {
    require(name(id)? == id)
}

impl FileSet {
    pub fn validate(&self) -> Result<()> {
        canonical(&self.library)?;
        require(
            !matches!(self.library.as_str(), "QTEMP" | "QSYS" | "QUSRSYS")
                && (1..=MAX_FILES).contains(&self.files.len()),
        )?;
        if let Some(selected) = &self.selected {
            require(self.files.len() == 1 && self.files[0].name == *selected)?;
        }
        let mut names = BTreeSet::new();
        let mut ids = BTreeSet::new();
        let mut bases = BTreeMap::new();
        let mut count = 0;
        let mut bytes = 0;
        let mut previous = None;
        for file in &self.files {
            canonical(&file.name)?;
            let order = (file.base.is_some(), file.original);
            require(previous.is_none_or(|before| before < order))?;
            previous = Some(order);
            require(
                file.original > 0
                    && ids.insert(file.original)
                    && names.insert(&file.name)
                    && (1..=256).contains(&file.fields.len())
                    && file.text.chars().count() <= 256
                    && !file.text.contains('\0')
                    && file.dds.as_ref().is_none_or(|s| s.len() <= 65536)
                    && file.members.len() <= MAX_MEMBERS
                    && file.grants.len() <= MAX_GRANTS,
            )?;
            let mut fields = BTreeSet::new();
            for field in &file.fields {
                canonical(&field.name)?;
                require(field.name != "RRN" && fields.insert(&field.name))?;
                field.kind.validate()?;
            }
            let mut keys = BTreeSet::new();
            require(
                file.keys
                    .iter()
                    .all(|k| fields.contains(k) && keys.insert(k))
                    && (!file.unique || !file.keys.is_empty()),
            )?;
            if let Some(source) = &file.dds {
                let dds = crate::dds::parse(source).map_err(|e| Error::Invalid(e.to_string()))?;
                require(
                    dds.keys == file.keys
                        && dds.descending == file.descending
                        && dds.base.is_some() == file.base.is_some()
                        && (file.base.is_some()
                            || (dds.fields == file.fields && dds.unique == file.unique)),
                )?;
            } else {
                require(file.descending.is_empty())?;
            }
            if let Some(id) = file.base {
                require(
                    !file.unique
                        && !keys.is_empty()
                        && file.members.is_empty()
                        && file.rows.is_empty()
                        && bases.get(&id) == Some(&&file.fields),
                )?;
            } else {
                require(file.members.contains_key(FIRST_MEMBER))?;
                for (member, next) in &file.members {
                    canonical(member)?;
                    require(*next > 0)?;
                }
                bases.insert(file.original, &file.fields);
            }
            let mut subjects = BTreeSet::new();
            for g in &file.grants {
                require(
                    (0..=3).contains(&g.level)
                        && subjects.insert((&g.kind, g.subject))
                        && !g.label.is_empty()
                        && g.label.len() <= 256
                        && match g.kind.as_str() {
                            "USER" => {
                                g.subject != file.owner
                                    && crate::identity::user_name(g.subject)?
                                        .is_some_and(|n| n.to_uppercase() == g.label)
                            }
                            "GROUP" => {
                                crate::identity::group_selector(&g.label, false)? == Some(g.subject)
                            }
                            "PUBLIC" => g.subject == 0 && g.label == "*PUBLIC",
                            _ => false,
                        },
                )?;
            }
            require(crate::identity::user_name(file.owner)?.is_some())?;
            count += file.rows.len();
            for row in &file.rows {
                bytes += row.len();
                require(
                    count <= MAX_ROWS
                        && bytes <= MAX_DATA
                        && row.starts_with('{')
                        && row.ends_with('}')
                        && !row.contains('\0'),
                )?;
            }
        }
        Ok(())
    }

    pub fn subjects(&self) -> (Vec<u32>, Vec<u32>) {
        let mut users = BTreeSet::new();
        let mut groups = BTreeSet::new();
        for file in &self.files {
            users.insert(file.owner);
            for g in &file.grants {
                match g.kind.as_str() {
                    "USER" => {
                        users.insert(g.subject);
                    }
                    "GROUP" => {
                        groups.insert(g.subject);
                    }
                    _ => {}
                }
            }
        }
        (users.into_iter().collect(), groups.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::FieldType;

    fn file(original: i64, name: &str, base: Option<i64>) -> FileImage {
        FileImage {
            name: name.into(),
            original,
            base,
            owner: unsafe { libc::geteuid() },
            text: String::new(),
            fields: vec![Field {
                name: "VALUE".into(),
                kind: FieldType::Decimal {
                    precision: 31,
                    scale: 2,
                },
                nullable: false,
            }],
            keys: vec!["VALUE".into()],
            unique: base.is_none(),
            descending: vec![],
            dds: None,
            grants: vec![Grant {
                kind: "PUBLIC".into(),
                subject: 0,
                label: "*PUBLIC".into(),
                level: 0,
            }],
            members: if base.is_some() {
                BTreeMap::new()
            } else {
                BTreeMap::from([(FIRST_MEMBER.into(), 2)])
            },
            rows: if base.is_some() {
                vec![]
            } else {
                vec![r#"{"_rrn": 1, "value": 99999999999999999999999999999.99, "_member": "PF_MEMBER"}"#.into()]
            },
        }
    }
    fn fixture() -> FileSet {
        FileSet {
            library: "APPLIB".into(),
            selected: None,
            files: vec![file(11, "ORDERS", None), file(12, "BYVALUE", Some(11))],
        }
    }
    #[test]
    fn complete_catalog_and_exact_record_representation_survive_roundtrip() {
        let expected = fixture();
        let actual: FileSet =
            serde_json::from_slice(&serde_json::to_vec(&expected).unwrap()).unwrap();
        actual.validate().unwrap();
        assert_eq!(expected, actual);
        assert_eq!(
            actual.subjects(),
            (vec![unsafe { libc::geteuid() }], vec![])
        );
        let mut single = fixture();
        single.files.pop();
        single.selected = Some("ORDERS".into());
        single.validate().unwrap();
        single.selected = Some("OTHER".into());
        assert!(single.validate().is_err());
    }
    #[test]
    fn interrupted_or_ambiguous_catalogs_are_never_accepted_for_recovery() {
        for alter in [
            (|s: &mut FileSet| s.library = "QTEMP".into()) as fn(&mut FileSet),
            |s| s.files[0].name = "../ESCAPE".into(),
            |s| s.files[0].members.clear(),
            |s| {
                s.files[0].members.insert(FIRST_MEMBER.into(), 0);
            },
            |s| s.files[0].grants[0].subject = 9,
            |s| s.files[0].grants[0].level = 4,
            |s| s.files[0].keys.push("UNKNOWN".into()),
            |s| s.files[0].descending.push("VALUE".into()),
            |s| s.files[0].rows = vec!["{}".into(); MAX_ROWS + 1],
            |s| s.files[1].original = 11,
            |s| s.files[1].base = Some(9),
            |s| s.files[1].name = "ORDERS".into(),
            |s| s.files[1].fields[0].nullable = true,
            |s| s.files[1].rows.push("{}".into()),
            |s| s.files.reverse(),
            |s| s.selected = Some("ORDERS".into()),
        ] {
            let mut set = fixture();
            alter(&mut set);
            assert!(set.validate().is_err());
        }
    }
}
