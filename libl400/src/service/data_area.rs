//! Authenticated character/logical data areas, persisted by catalog journal.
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
enum Kind {
    Character,
    Logical,
}
#[derive(Debug, PartialEq, Eq)]
struct Area(Vec<u8>, Kind);
impl Area {
    fn new(length: usize, value: &str) -> Result<Self> {
        if !(1..=LIMIT).contains(&length) {
            return Err(invalid("LEN must be 1..2000"));
        }
        let mut area = Self(vec![b' '; length], Kind::Character);
        area.change(0, length, value)?;
        Ok(area)
    }
    fn logical(length: usize, value: &str) -> Result<Self> {
        if length != 1 {
            return Err(invalid("TYPE(*LGL) requires LEN(1)"));
        }
        let mut area = Self(vec![b'0'], Kind::Logical);
        area.change(0, 1, value)?;
        Ok(area)
    }
    fn type_name(&self) -> &'static str {
        match self.1 {
            Kind::Character => "*CHAR",
            Kind::Logical => "*LGL",
        }
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"L4A2") {
            if bytes.len() != 8
                || bytes[4] != b'L'
                || bytes[5..7] != [0, 1]
                || !matches!(bytes[7], b'0' | b'1')
            {
                return Err(invalid("Corrupt or unsupported typed data area"));
            }
            return Ok(Self(vec![bytes[7]], Kind::Logical));
        }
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
        Ok(Self(bytes[6..].to_vec(), Kind::Character))
    }
    fn encode(&self) -> Vec<u8> {
        let mut bytes = match self.1 {
            Kind::Character => b"L4A1".to_vec(),
            Kind::Logical => b"L4A2L".to_vec(),
        };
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
        if self.1 == Kind::Logical {
            if start != 0 || length != 1 {
                return Err(invalid(
                    "Logical data areas require the complete POS(1) LEN(1) range",
                ));
            }
            if !matches!(value, "0" | "1") {
                return Err(invalid("Logical VALUE must be exactly 0 or 1"));
            }
            self.0[0] = value.as_bytes()[0];
            return Ok(());
        }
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
        let length = fields
            .get("LEN")
            .ok_or_else(|| invalid("LEN is required"))?
            .parse::<usize>()
            .map_err(invalid)?;
        let area = match fields.get("TYPE").map(String::as_str) {
            Some("*CHAR") => Area::new(
                length,
                fields.get("VALUE").map(String::as_str).unwrap_or(""),
            )?,
            Some("*LGL") => Area::logical(
                length,
                fields.get("VALUE").map(String::as_str).unwrap_or("0"),
            )?,
            _ => return Err(invalid("TYPE requires *CHAR or *LGL")),
        };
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
                Some(area.type_name().into()),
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
    fn logical_format_is_distinct_and_legacy_bytes_stay_character() {
        for value in ["0", "1"] {
            let area = Area::logical(1, value).unwrap();
            assert_eq!(
                area.encode(),
                [b"L4A2L\0\x01".as_slice(), value.as_bytes()].concat()
            );
            assert_eq!(Area::decode(&area.encode()).unwrap(), area);
            assert_eq!(area.type_name(), "*LGL");
            let character = Area::new(1, value).unwrap();
            assert_eq!(
                character.encode(),
                [b"L4A1\0\x01".as_slice(), value.as_bytes()].concat()
            );
            assert_eq!(
                Area::decode(&character.encode()).unwrap().type_name(),
                "*CHAR"
            );
        }
        let original = Area::logical(1, "0").unwrap().encode();
        for end in 0..original.len() {
            assert!(Area::decode(&original[..end]).is_err());
        }
        for index in [4, 5, 6, 7] {
            let mut bad = original.clone();
            bad[index] = b'X';
            assert!(Area::decode(&bad).is_err());
        }
        let mut bad = original;
        bad.push(b'0');
        assert!(Area::decode(&bad).is_err());
    }
    #[test]
    fn logical_change_is_exact_whole_value_and_invalid_input_never_mutates() {
        for length in [0, 2, 2000, usize::MAX] {
            assert!(Area::logical(length, "0").is_err());
        }
        let mut area = Area::logical(1, "0").unwrap();
        area.change(0, 1, "1").unwrap();
        let expected = area.encode();
        for value in [
            "", "01", "TRUE", "FALSE", "*ON", "*OFF", " 1", "1 ", "2", "-1", "á", "\0",
        ] {
            assert!(area.change(0, 1, value).is_err(), "{value:?}");
            assert_eq!(area.encode(), expected);
        }
        for (start, length) in [(0, 0), (0, 2), (1, 1), (usize::MAX, 1)] {
            assert!(area.change(start, length, "0").is_err());
        }
        assert_eq!(area.encode(), expected);
        assert_eq!(area.range(&BTreeMap::new()).unwrap(), (0, 1));
        assert!(area.range(&[("POS".into(), "2".into())].into()).is_err());
    }
    #[test]
    fn logical_persistence_and_catalog_lifecycle_preserve_type_and_false_default() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(None, "CRTDTAARA", "DTAARA(QGPL/FLAG) TYPE(*LGL) LEN(1)").unwrap();
            let data = execute(None, "DSPDTAARA", "DTAARA(QGPL/FLAG)").unwrap();
            assert_eq!(
                data.tables[0].rows[0],
                vec![
                    Some("*LGL".into()),
                    Some("1".into()),
                    Some("1".into()),
                    Some("1".into()),
                    Some("0".into())
                ]
            );
            execute(None, "CHGDTAARA", "DTAARA(QGPL/FLAG) VALUE(1)").unwrap();
            super::super::filesystem::recover(root.path()).unwrap();
            super::super::catalog::execute(None, "RNMOBJ", "OBJ(QGPL/FLAG) NEWNAME(FLAG2)")
                .unwrap();
            assert_eq!(
                execute(None, "RTVDTAARA", "DTAARA(QGPL/FLAG2)")
                    .unwrap()
                    .message,
                "1"
            );
            let path = root.path().join("QGPL/FLAG2");
            let original = xattr::get(&path, VALUE_ATTR).unwrap().unwrap();
            for request in [
                "DTAARA(QGPL/FLAG2) VALUE(01)",
                "DTAARA(QGPL/FLAG2) POS(2) VALUE(0)",
                "DTAARA(QGPL/FLAG2) LEN(2) VALUE(0)",
            ] {
                assert!(execute(None, "CHGDTAARA", request).is_err());
                assert_eq!(xattr::get(&path, VALUE_ATTR).unwrap().unwrap(), original);
            }
            super::super::catalog::execute(None, "DLTOBJ", "OBJ(QGPL/FLAG2) CONFIRM(*YES)")
                .unwrap();
            assert!(!path.exists());
        });
    }
    #[test]
    fn malformed_logical_payload_cannot_be_repaired_by_a_change_command() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute(
                None,
                "CRTDTAARA",
                "DTAARA(QGPL/FLAG) TYPE(*LGL) LEN(1) VALUE(1)",
            )
            .unwrap();
            let path = root.path().join("QGPL/FLAG");
            let bad = b"L4A2L\0\x01X";
            xattr::set(&path, VALUE_ATTR, bad).unwrap();
            assert!(execute(None, "DSPDTAARA", "DTAARA(QGPL/FLAG)").is_err());
            assert!(execute(None, "CHGDTAARA", "DTAARA(QGPL/FLAG) VALUE(0)").is_err());
            assert_eq!(xattr::get(&path, VALUE_ATTR).unwrap().unwrap(), bad);
        });
    }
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
