//! Authenticated fixed-length character data areas, persisted by catalog journal.
use super::{CommandOutput, ResultTable};
use crate::{
    auth::{L400Authority, L400Identity},
    object,
    postgres::{Error, Job, Result},
};
use std::{collections::BTreeMap, fs, path::Path};
pub(super) const VALUE_ATTR: &str = "user.l400.data_area";
const LIMIT: usize = 2000;
fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(message.to_string())
}

#[derive(Debug, PartialEq, Eq)]
struct Area(Vec<u8>);
impl Area {
    fn new(length: usize, value: &str) -> Result<Self> {
        if !(1..=LIMIT).contains(&length) {
            return Err(invalid("LEN must be 1..2000"));
        }
        let mut area = Self(vec![b' '; length]);
        area.change(0, length, value)?;
        Ok(area)
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        if !bytes.starts_with(b"L4A1") || bytes.len() < 6 {
            return Err(invalid("Invalid data area format"));
        }
        let length = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        if !(1..=LIMIT).contains(&length)
            || bytes.len() != length + 6
            || !bytes[6..].iter().all(|b| (32..=126).contains(b))
        {
            return Err(invalid("Corrupt data area value"));
        }
        Ok(Self(bytes[6..].to_vec()))
    }
    fn encode(&self) -> Vec<u8> {
        let mut bytes = b"L4A1".to_vec();
        bytes.extend_from_slice(&(self.0.len() as u16).to_be_bytes());
        bytes.extend_from_slice(&self.0);
        bytes
    }
    fn range(&self, fields: &BTreeMap<String, String>) -> Result<(usize, usize)> {
        let position = fields
            .get("POS")
            .map(|v| v.parse::<usize>())
            .transpose()
            .map_err(invalid)?
            .unwrap_or(1);
        let start = position
            .checked_sub(1)
            .ok_or_else(|| invalid("POS is one-based"))?;
        let remaining = self
            .0
            .len()
            .checked_sub(start)
            .ok_or_else(|| invalid("POS out of range"))?;
        let length = fields
            .get("LEN")
            .map(|v| v.parse::<usize>())
            .transpose()
            .map_err(invalid)?
            .unwrap_or(remaining);
        if length == 0 || length > remaining {
            return Err(invalid("Data area range out of bounds"));
        }
        Ok((start, length))
    }
    fn change(&mut self, start: usize, length: usize, value: &str) -> Result<()> {
        if value.len() > length || !value.bytes().all(|b| (32..=126).contains(&b)) {
            return Err(invalid(
                "VALUE requires printable ASCII and must fit the selected range",
            ));
        }
        let end = start
            .checked_add(length)
            .filter(|end| *end <= self.0.len())
            .ok_or_else(|| invalid("Data area range out of bounds"))?;
        self.0[start..end].fill(b' ');
        self.0[start..start + value.len()].copy_from_slice(value.as_bytes());
        Ok(())
    }
}
pub(super) fn handles(command: &str) -> bool {
    matches!(
        command,
        "CRTDTAARA" | "CHGDTAARA" | "DSPDTAARA" | "RTVDTAARA"
    )
}
fn library(path: &Path, authority: L400Authority) -> Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("Missing library"))?;
    if fs::symlink_metadata(parent)?.file_type().is_symlink() {
        return Err(invalid("Symbolic library is not allowed"));
    }
    super::catalog::library_authority(
        parent
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Missing library name"))?,
        authority,
    )
}
pub(super) fn execute(job: Option<&mut Job>, command: &str, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTDTAARA" => &["DTAARA", "TYPE", "LEN", "VALUE", "TEXT"],
        "CHGDTAARA" => &["DTAARA", "POS", "LEN", "VALUE"],
        "DSPDTAARA" | "RTVDTAARA" => &["DTAARA", "POS", "LEN"],
        _ => return Err(invalid("Unsupported data area command")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported data area parameter"));
    }
    let spec = fields
        .get("DTAARA")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("DTAARA is required"))?;
    let creating = command == "CRTDTAARA";
    let root = object::resolve_l400_root();
    let path =
        object::resolve_object_path(&root, spec, creating.then_some("*CURLIB")).map_err(invalid)?;
    if creating {
        library(&path, L400Authority::Change)?;
        if fields.get("TYPE").map(String::as_str) != Some("*CHAR") {
            return Err(invalid("Only TYPE(*CHAR) is implemented"));
        }
        let length = fields
            .get("LEN")
            .ok_or_else(|| invalid("LEN is required"))?
            .parse::<usize>()
            .map_err(invalid)?;
        let area = Area::new(
            length,
            fields.get("VALUE").map(String::as_str).unwrap_or(""),
        )?;
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        if text.len() > 256 || text.contains('\0') {
            return Err(invalid("Invalid data area text"));
        }
        if let Some(job) = job {
            let lib = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing library"))?;
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Missing name"))?;
            if job.contains_file(lib, name)? {
                return Err(invalid("Name occupied by database file"));
            }
        }
        super::filesystem::create_data_area(&root, &path, text, &area.encode())?;
        return Ok("Data area created".to_string().into());
    }
    library(&path, L400Authority::Use)?;
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || object::describe_object(&path).map_err(invalid)?.objtype != "*DTAARA"
    {
        return Err(invalid("A data area is required"));
    }
    let authority = if command == "CHGDTAARA" {
        L400Authority::Change
    } else {
        L400Authority::Use
    };
    if !crate::auth::check_authority_for_identity(&path, &L400Identity::from_env(), authority)
        .map_err(invalid)?
    {
        return Err(invalid("Data area authority insufficient"));
    }
    let mut area = Area::decode(
        &xattr::get(&path, VALUE_ATTR)?.ok_or_else(|| invalid("Missing data area value"))?,
    )?;
    let (start, length) = area.range(&fields)?;
    if command == "CHGDTAARA" {
        let value = fields
            .get("VALUE")
            .ok_or_else(|| invalid("VALUE is required"))?;
        area.change(start, length, value)?;
        super::filesystem::attributes(
            &root,
            &path,
            command,
            [(VALUE_ATTR.into(), Some(area.encode()))].into(),
        )?;
        return Ok("Data area changed".to_string().into());
    }
    let value = String::from_utf8(area.0[start..start + length].to_vec()).map_err(invalid)?;
    Ok(CommandOutput {
        message: value.clone(),
        tables: vec![ResultTable {
            columns: ["TYPE", "LENGTH", "POS", "LEN", "VALUE"]
                .into_iter()
                .map(String::from)
                .collect(),
            rows: vec![vec![
                Some("*CHAR".into()),
                Some(area.0.len().to_string()),
                Some((start + 1).to_string()),
                Some(length.to_string()),
                Some(value),
            ]],
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_length_roundtrip_and_range_padding() {
        let mut area = Area::new(8, "ABC").unwrap();
        area.change(3, 3, "X").unwrap();
        assert_eq!(area.0, b"ABCX    ");
        assert_eq!(Area::decode(&area.encode()).unwrap(), area);
    }
    #[test]
    fn corruption_and_unsupported_values_fail_closed() {
        for length in [0, 2001, usize::MAX] {
            assert!(Area::new(length, "").is_err());
        }
        for value in ["long", "á", "a\nb", "\0"] {
            assert!(Area::new(3, value).is_err());
        }
        let bytes = Area::new(3, "ABC").unwrap().encode();
        for end in 0..bytes.len() {
            assert!(Area::decode(&bytes[..end]).is_err());
        }
        let mut malformed = bytes.clone();
        malformed.push(b' ');
        assert!(Area::decode(&malformed).is_err());
        let mut malformed = bytes;
        malformed[6] = 0;
        assert!(Area::decode(&malformed).is_err());
    }
    #[test]
    fn bounds_reject_zero_overflow_and_preserve_value() {
        let mut area = Area::new(8, "original").unwrap();
        for fields in [
            [("POS".into(), "0".into())].into(),
            [("POS".into(), "9".into())].into(),
            [("LEN".into(), "9".into())].into(),
            [("LEN".into(), "0".into())].into(),
            [("POS".into(), usize::MAX.to_string())].into(),
        ] {
            assert!(area.range(&fields).is_err());
        }
        assert!(area.change(usize::MAX, 2, "x").is_err());
        assert!(area.change(1, 1, "xx").is_err());
        assert_eq!(area.0, b"original");
        assert_eq!(
            area.range(&[("POS".into(), "8".into())].into()).unwrap(),
            (7, 1)
        );
    }
    fn fixture() -> (tempfile::TempDir, crate::context::ExecutionContext) {
        let root = tempfile::tempdir().unwrap();
        let context = crate::context::ExecutionContext {
            identity: L400Identity {
                profile: "OWNER".into(),
                uid: 1001,
                owner: "1001".into(),
                groups: vec![],
                group_ids: vec![],
            },
            root: root.path().into(),
            qtemp: root.path().join(".jobs/test/QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into()],
        };
        crate::context::with_context(&context, || {
            super::super::filesystem::recover(root.path()).unwrap();
            fs::create_dir(root.path().join("QGPL")).unwrap();
            object::catalog_object(&root.path().join("QGPL"), "*LIB", None, None).unwrap();
        });
        (root, context)
    }
    #[test]
    fn authenticated_persistence_ranges_and_private_creation() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/AREA) TYPE(*CHAR) LEN(8) VALUE(ABC)",
            )
            .unwrap();
            execute(
                None,
                "CHGDTAARA",
                "DTAARA(QGPL/AREA) POS(4) LEN(3) VALUE(X)",
            )
            .unwrap();
            super::super::filesystem::recover(root.path()).unwrap();
            let output = execute(None, "RTVDTAARA", "DTAARA(QGPL/AREA) POS(3) LEN(4)").unwrap();
            assert_eq!(output.message, "CX  ");
            assert_eq!(output.tables[0].rows[0][1].as_deref(), Some("8"));
            assert_eq!(
                object::describe_object(&root.path().join("QGPL/AREA"))
                    .unwrap()
                    .objtype,
                "*DTAARA"
            );
        });
        let mut outsider = context.clone();
        outsider.identity.uid = 2002;
        outsider.identity.owner = "2002".into();
        outsider.identity.profile = "READER".into();
        crate::context::with_context(&outsider, || {
            assert!(execute(None, "DSPDTAARA", "DTAARA(QGPL/AREA)").is_err())
        });
    }
    #[test]
    fn use_does_not_grant_change_and_revocation_blocks_reads() {
        let (root, context) = fixture();
        let path = root.path().join("QGPL/AREA");
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/AREA) TYPE(*CHAR) LEN(4) VALUE(TEST)",
            )
            .unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[
                    ("READER".into(), L400Authority::Use),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        });
        let mut reader = context.clone();
        reader.identity.uid = 2002;
        reader.identity.owner = "2002".into();
        reader.identity.profile = "READER".into();
        crate::context::with_context(&reader, || {
            assert_eq!(
                execute(None, "DSPDTAARA", "DTAARA(QGPL/AREA)")
                    .unwrap()
                    .message,
                "TEST"
            );
            assert!(execute(None, "CHGDTAARA", "DTAARA(QGPL/AREA) VALUE(BAD)").is_err());
        });
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        crate::context::with_context(&reader, || {
            assert!(execute(None, "RTVDTAARA", "DTAARA(QGPL/AREA)").is_err())
        });
    }
    #[test]
    fn catalog_rename_and_confirmed_delete_preserve_lifecycle() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/AREA) TYPE(*CHAR) LEN(4) VALUE(TEST)",
            )
            .unwrap();
            super::super::catalog::execute(None, "RNMOBJ", "OBJ(QGPL/AREA) NEWNAME(RENAMED)")
                .unwrap();
            super::super::filesystem::recover(root.path()).unwrap();
            assert!(execute(None, "DSPDTAARA", "DTAARA(QGPL/AREA)").is_err());
            assert_eq!(
                execute(None, "DSPDTAARA", "DTAARA(QGPL/RENAMED)")
                    .unwrap()
                    .message,
                "TEST"
            );
            assert!(super::super::catalog::execute(None, "DLTOBJ", "OBJ(QGPL/RENAMED)").is_err());
            assert!(root.path().join("QGPL/RENAMED").exists());
            super::super::catalog::execute(None, "DLTOBJ", "OBJ(QGPL/RENAMED) CONFIRM(*YES)")
                .unwrap();
            super::super::filesystem::recover(root.path()).unwrap();
            assert!(!root.path().join("QGPL/RENAMED").exists());
        });
    }
    #[test]
    fn invalid_commands_collisions_and_corruption_never_change_values() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            for raw in [
                "DTAARA(QGPL/A) TYPE(*DEC) LEN(4)",
                "DTAARA(QGPL/A) TYPE(*CHAR) LEN(4) USER(ROOT)",
                "DTAARA(QGPL/../A) TYPE(*CHAR) LEN(4)",
            ] {
                assert!(execute(None, "CRTDTAARA", raw).is_err());
            }
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/AREA) TYPE(*CHAR) LEN(4) VALUE(TEST)",
            )
            .unwrap();
            assert!(execute(None, "CRTDTAARA", "DTAARA(QGPL/AREA) TYPE(*CHAR) LEN(8)").is_err());
            assert!(
                execute(
                    None,
                    "CHGDTAARA",
                    "DTAARA(QGPL/AREA) POS(4) LEN(2) VALUE(X)"
                )
                .is_err()
            );
            assert_eq!(
                execute(None, "DSPDTAARA", "DTAARA(QGPL/AREA)")
                    .unwrap()
                    .message,
                "TEST"
            );
            xattr::set(root.path().join("QGPL/AREA"), VALUE_ATTR, b"corrupt").unwrap();
            assert!(execute(None, "DSPDTAARA", "DTAARA(QGPL/AREA)").is_err());
            assert!(execute(None, "CHGDTAARA", "DTAARA(QGPL/AREA) VALUE(X)").is_err());
        });
    }
}
