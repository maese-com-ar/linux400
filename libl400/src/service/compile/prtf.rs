//! Authorized source-member configuration snapshot; no worker execution in tests.
use super::{invalid, io};
use crate::service::source::{self, CompilationMember};
use std::collections::BTreeMap;
pub(super) struct Snapshot {
    pub source: CompilationMember,
    pub bytes: Vec<u8>,
}
fn selection<'a>(
    fields: &'a BTreeMap<String, String>,
    command: &str,
) -> io::Result<Option<(&'a str, &'a str)>> {
    match (fields.get("RPTSRCFILE"), fields.get("RPTSRCMBR")) {
        (None, None) => Ok(None),
        (Some(file), Some(member)) => {
            if !matches!(command, "CRTPGM" | "CRTCBLPGM" | "CRTRPGPGM")
                || ["INCSRCFILE", "INCSRCMBR", "MODULE"]
                    .iter()
                    .any(|k| fields.contains_key(*k))
                || fields
                    .get("SQLPREFIX")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*NONE"))
                || fields
                    .get("SRCFMT")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*FREE"))
            {
                return Err(invalid(
                    "Report profile requires C/free COBOL/free RPG programs; no includes/modules/SQL profile",
                ));
            }
            let parts: Vec<_> = file.split('/').collect();
            if parts.len() != 2
                || parts
                    .iter()
                    .any(|p| crate::object::validate_object_name(p).is_err())
                || crate::object::validate_object_name(member).is_err()
            {
                return Err(invalid(
                    "Explicit RPTSRCFILE(LIB/SRC) and one RPTSRCMBR required",
                ));
            }
            Ok(Some((file, member)))
        }
        _ => Err(invalid("RPTSRCFILE and RPTSRCMBR required together")),
    }
}
pub(super) fn read(
    fields: &BTreeMap<String, String>,
    command: &str,
) -> io::Result<Option<Snapshot>> {
    let Some((file, member)) = selection(fields, command)? else {
        return Ok(None);
    };
    let source = source::read_for_compilation(file, member).map_err(invalid)?;
    let config = crate::report_spool::program::Config::decode(source.content.as_bytes())?;
    validate_profile(fields, command, &config)?;
    Ok(Some(Snapshot {
        bytes: config.encode()?,
        source,
    }))
}
fn validate_profile(
    fields: &BTreeMap<String, String>,
    command: &str,
    config: &crate::report_spool::program::Config,
) -> io::Result<()> {
    if command == "CRTRPGPGM" {
        let rpg = config
            .rpg
            .as_ref()
            .ok_or_else(|| invalid("CRTRPGPGM requires PRTFPGM2"))?;
        let d = crate::compiler::rpg::descriptor(fields, &"0".repeat(64)).map_err(invalid)?;
        if d.profile != "free"
            || d.prefix != rpg.prefix
            || d.parameters != rpg.parameters
            || !d.results.is_empty()
        {
            return Err(invalid(
                "Report prefix/PARMVAR must match config; free only, no RESULTVAR",
            ));
        }
    } else if config.rpg.is_some() {
        return Err(invalid("C/COBOL require PRTFPGM1"));
    }
    Ok(())
}
pub(super) fn revalidate(
    fields: &BTreeMap<String, String>,
    command: &str,
    previous: Option<&Snapshot>,
) -> io::Result<()> {
    let current = read(fields, command)?;
    match (previous, current.as_ref()) {
        (None, None) => Ok(()),
        (Some(a), Some(b))
            if a.source.reference == b.source.reference
                && a.source.file_id == b.source.file_id
                && a.source.content == b.source.content
                && a.bytes == b.bytes =>
        {
            Ok(())
        }
        _ => Err(invalid(
            "Report configuration identity/content or authority changed before publication",
        )),
    }
}
pub(super) fn manifest(
    snapshot: Option<&Snapshot>,
    manifest: &mut Option<String>,
) -> io::Result<()> {
    if let Some(s) = snapshot {
        let text = manifest
            .as_mut()
            .ok_or_else(|| invalid("Missing source provenance"))?;
        let schema = crate::report_spool::program::Config::decode(&s.bytes)?.version;
        text.push_str(&format!("program_prtf_schema=PRTFPGM{schema}\nprogram_prtf_source={}\nprogram_prtf_file_id={}\nprogram_prtf_source_sha256={}\nprogram_prtf_config_sha256={}\n",s.source.reference,s.source.file_id,crate::spool::digest(s.source.content.as_bytes()),crate::spool::digest(&s.bytes)));
        if text.len() > 2048 {
            return Err(invalid("Program input manifest exceeds2048 bytes"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_source_profile_rejects_partial_unsupported_or_ambiguous_options() {
        let mut f = BTreeMap::new();
        assert!(selection(&f, "CRTPGM").unwrap().is_none());
        f.insert("RPTSRCFILE".into(), "ORDAPP/QDDSSRC".into());
        assert!(selection(&f, "CRTPGM").is_err());
        f.insert("RPTSRCMBR".into(), "SETUP".into());
        assert!(selection(&f, "CRTPGM").unwrap().is_some());
        assert!(selection(&f, "CRTCBLPGM").unwrap().is_some());
        let mut defaults = f.clone();
        defaults.insert("SQLPREFIX".into(), "*NONE".into());
        defaults.insert("SRCFMT".into(), "*free".into());
        assert!(selection(&defaults, "CRTCBLPGM").unwrap().is_some());
        assert!(selection(&f, "CRTRPGPGM").unwrap().is_some());
        for c in ["CRTCLPGM", "CRTCMOD", "CRTCBLMOD"] {
            assert!(selection(&f, c).is_err());
        }
        for (k, v) in [
            ("SQLPREFIX", "X"),
            ("MODULE", "ORDAPP/M"),
            ("INCSRCFILE", "ORDAPP/S"),
            ("SRCFMT", "*FIXED"),
        ] {
            let mut bad = f.clone();
            bad.insert(k.into(), v.into());
            assert!(selection(&bad, "CRTCBLPGM").is_err());
        }
        f.insert("RPTSRCMBR".into(), "../X".into());
        assert!(selection(&f, "CRTPGM").is_err());
    }
    #[test]
    fn source_fingerprint_records_both_original_and_canonical_inputs() {
        let snapshot = Snapshot {
            source: CompilationMember {
                name: "SETUP".into(),
                reference: "ORDAPP/S(SETUP)".into(),
                file_id: "source-id".into(),
                content: "original".into(),
            },
            bytes: {
                let f = crate::report_spool::tests::fixture();
                crate::report_spool::program::Config::new(
                    &f.file,
                    &f.plan,
                    "producer",
                    "QGPL/REPORTQ",
                    "ORDERPRT",
                )
                .unwrap()
                .encode()
                .unwrap()
            },
        };
        let mut m = Some("inputs_version=1\n".into());
        manifest(Some(&snapshot), &mut m).unwrap();
        let m = m.unwrap();
        assert!(m.contains("program_prtf_schema=PRTFPGM1"));
        assert!(m.contains(&crate::spool::digest(b"original")));
        assert!(m.contains(&crate::spool::digest(&snapshot.bytes)));
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;
    #[test]
    fn authorized_config_member_is_pinned_and_revalidated_without_executing_a_worker() {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        crate::service::private_directory(&root.path().join(".jobs")).unwrap();
        let session = crate::service::Session::create(
            root.path(),
            crate::service::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        crate::context::with_context(&session.context, || {
            let lib = root.path().join("ORDAPP");
            std::fs::create_dir(&lib).unwrap();
            crate::catalog_object(&lib, "*LIB", Some("LIB"), None).unwrap();
            let file = lib.join("CONFIGSRC");
            std::fs::create_dir(&file).unwrap();
            crate::catalog_object(&file, "*FILE", Some("SRC"), None).unwrap();
            let input = crate::report_spool::tests::fixture();
            let mut config = crate::report_spool::program::Config::new(
                &input.file,
                &input.plan,
                "producer",
                "QGPL/REPORTQ",
                "ORDERPRT",
            )
            .unwrap();
            let member = file.join("SETUP");
            std::fs::write(&member, config.encode().unwrap()).unwrap();
            let fields = BTreeMap::from([
                ("RPTSRCFILE".into(), "ORDAPP/CONFIGSRC".into()),
                ("RPTSRCMBR".into(), "SETUP".into()),
            ]);
            let snapshot = read(&fields, "CRTPGM").unwrap().unwrap();
            revalidate(&fields, "CRTPGM", Some(&snapshot)).unwrap();
            config.name = "CHANGED".into();
            std::fs::write(&member, config.encode().unwrap()).unwrap();
            assert!(revalidate(&fields, "CRTPGM", Some(&snapshot)).is_err());
            let rpg = crate::report_spool::program::Config::new_rpg(
                &input.file,
                &input.plan,
                crate::report_spool::program::Rpg {
                    prefix: "rpgentry".into(),
                    header: Some("HEADER".into()),
                    details: vec!["ROW".into()],
                    parameters: vec!["AMOUNT".into()],
                },
                "QGPL/REPORTQ",
                "REPORT",
            )
            .unwrap();
            std::fs::write(&member, rpg.encode().unwrap()).unwrap();
            let mut rpg_fields = fields.clone();
            rpg_fields.insert("PARMVAR".into(), "AMOUNT".into());
            let snapshot = read(&rpg_fields, "CRTRPGPGM").unwrap().unwrap();
            revalidate(&rpg_fields, "CRTRPGPGM", Some(&snapshot)).unwrap();
            let mut provenance = Some("inputs_version=1\n".into());
            manifest(Some(&snapshot), &mut provenance).unwrap();
            assert!(provenance.unwrap().contains("program_prtf_schema=PRTFPGM2"));
            assert!(read(&rpg_fields, "CRTCBLPGM").is_err());
            std::fs::write(&member, config.encode().unwrap()).unwrap();
            xattr::set(&file, crate::object::L400_OWNER_ATTR, b"SYNTHETIC").unwrap();
            xattr::set(&file, crate::object::L400_OWNER_UID_ATTR, b"4294967294").unwrap();
            crate::auth::set_object_authorities(
                &file,
                &[
                    (
                        session.context.identity.profile.clone(),
                        crate::auth::L400Authority::Exclude,
                    ),
                    ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
            assert!(read(&fields, "CRTPGM").is_err());
        });
    }
}
#[cfg(test)]
mod rpg_profile_tests {
    use super::*;
    use crate::report_spool::program::{Config, Rpg};
    #[test]
    fn rpg_report_configuration_and_command_bindings_must_agree() {
        let f = crate::report_spool::tests::fixture();
        let c = Config::new_rpg(
            &f.file,
            &f.plan,
            Rpg {
                prefix: "rpgentry".into(),
                header: Some("HEADER".into()),
                details: vec!["ROW".into()],
                parameters: vec!["AMOUNT".into()],
            },
            "QGPL/REPORTQ",
            "REPORT",
        )
        .unwrap();
        let fields = BTreeMap::from([("PARMVAR".into(), "AMOUNT".into())]);
        validate_profile(&fields, "CRTRPGPGM", &c).unwrap();
        assert!(validate_profile(&fields, "CRTPGM", &c).is_err());
        for (key, value) in [
            ("PARMVAR", "OTHER"),
            ("RESULTVAR", "AMOUNT"),
            ("SRCFMT", "*COLUMN"),
        ] {
            let mut bad = fields.clone();
            bad.insert(key.into(), value.into());
            assert!(validate_profile(&bad, "CRTRPGPGM", &c).is_err());
        }
        let v1 = Config::new(&f.file, &f.plan, "producer", "QGPL/REPORTQ", "REPORT").unwrap();
        assert!(validate_profile(&fields, "CRTRPGPGM", &v1).is_err());
        validate_profile(&BTreeMap::new(), "CRTCBLPGM", &v1).unwrap();
    }
}
