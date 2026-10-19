//! Private persistent message-queue creation via the recoverable catalog boundary.
use super::{Response, ResultTable, Session};
use crate::{
    auth::{self, L400Authority},
    object,
};
use std::{fs, io, os::unix::fs::MetadataExt};
fn invalid(value: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, value.to_string())
}
/// Caller holds exclusive catalog lock and has checked KernelGuard/recovery.
pub(super) fn create(session: &Session, raw: &str) -> io::Result<Response> {
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    if fields
        .keys()
        .any(|k| !["MSGQ", "TEXT"].contains(&k.as_str()))
    {
        return Err(invalid("Unsupported CRTMSGQ parameter"));
    }
    let spec = fields
        .get("MSGQ")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("MSGQ is required"))?;
    if spec
        .split_once('/')
        .is_some_and(|(lib, _)| lib.starts_with('*') && !lib.eq_ignore_ascii_case("*CURLIB"))
    {
        return Err(invalid(
            "Message queue creation requires a specific persistent library or *CURLIB",
        ));
    }
    let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
    if text.len() > 256 || text.contains('\0') {
        return Err(invalid("TEXT exceeds256 UTF-8 bytes or contains NUL"));
    }
    let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if identity.uid != session.context.identity.uid
        || identity.profile != session.context.identity.profile
    {
        return Err(invalid("Message queue peer identity changed"));
    }
    let mut context = session.context.clone();
    context.identity = identity;
    crate::context::with_context(&context, || {
        let resolved = spec
            .split_once('/')
            .filter(|(lib, _)| lib.eq_ignore_ascii_case("*CURLIB"))
            .map_or_else(
                || spec.clone(),
                |(_, name)| format!("{}/{name}", context.current_library),
            );
        let path = object::resolve_object_path(&context.root, &resolved, Some("*CURLIB"))
            .map_err(invalid)?;
        let library = path.parent().ok_or_else(|| invalid("Missing library"))?;
        let lib = library
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Invalid library"))?;
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| invalid("Invalid message queue name"))?;
        if lib == "QTEMP"
            || library.parent() != Some(context.root.as_path())
            || !fs::symlink_metadata(library)?.is_dir()
            || object::describe_object(library).map_err(invalid)?.objtype != "*LIB"
            || !auth::check_authority_for_identity(
                library,
                &context.identity,
                L400Authority::Change,
            )
            .map_err(invalid)?
        {
            return Err(invalid("Persistent library *CHANGE required for CRTMSGQ"));
        }
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(invalid(
                    "Message queue target already exists; no replacement",
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if let Some(job) = session.database.as_ref()
            && job.contains_file(lib, name).map_err(invalid)?
        {
            return Err(invalid("Message queue name occupied by database file"));
        }
        super::filesystem::create_catalog_payload(
            &context.root,
            &path,
            "*MSGQ",
            "MSGQ",
            text,
            b"",
            "CRTMSGQ",
        )?;
        let id = super::filesystem::object_id(&path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() || metadata.nlink() != 1 {
            return Err(invalid("Published message queue identity is unsafe"));
        }
        Ok(Response {
            tables: vec![ResultTable {
                columns: ["LIBRARY", "NAME", "TYPE", "ID"].map(String::from).into(),
                rows: vec![vec![
                    Some(lib.into()),
                    Some(name.into()),
                    Some("*MSGQ".into()),
                    Some(id),
                ]],
            }],
            ..Response::status("CPF0000", "Private persistent message queue created")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::PeerCredentials;
    use std::os::unix::fs::{MetadataExt, symlink};
    fn fixture() -> (tempfile::TempDir, Session) {
        let r = tempfile::tempdir().unwrap();
        fs::create_dir(r.path().join(".jobs")).unwrap();
        super::super::filesystem::recover(r.path()).unwrap();
        let s = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        crate::context::with_context(&s.context, || {
            for name in ["QGPL", "QSYS"] {
                fs::create_dir(r.path().join(name)).unwrap();
                object::catalog_object(&r.path().join(name), "*LIB", None, None).unwrap();
            }
        });
        (r, s)
    }
    #[test]
    fn private_creation_returns_identity_and_library_resolution_without_message_effects() {
        let (r, s) = fixture();
        for (spec, name) in [
            ("FIRST", "FIRST"),
            ("*CURLIB/SECOND", "SECOND"),
            ("QSYS/THIRD", "THIRD"),
        ] {
            let response =
                create(&s, &format!("MSGQ({spec}) TEXT('{}')", "é".repeat(128))).unwrap();
            let row = &response.tables[0].rows[0];
            let lib = if name == "THIRD" { "QSYS" } else { "QGPL" };
            let path = r.path().join(lib).join(name);
            let id = row[3].as_ref().unwrap();
            assert_eq!(id.len(), 32);
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            assert_eq!(
                row[..3],
                [Some(lib.into()), Some(name.into()), Some("*MSGQ".into())]
            );
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
            assert_eq!(
                xattr::get(&path, object::L400_ID_ATTR).unwrap().unwrap(),
                id.as_bytes()
            );
            assert_eq!(object::describe_object(&path).unwrap().objtype, "*MSGQ");
            assert_eq!(
                auth::get_object_authorities(&path).unwrap()["*PUBLIC"],
                L400Authority::Exclude
            );
            assert_eq!(
                xattr::get(&path, object::L400_OWNER_UID_ATTR)
                    .unwrap()
                    .unwrap(),
                s.peer.uid.to_string().as_bytes()
            );
            assert_eq!(
                xattr::get(&path, object::L400_OWNER_ATTR).unwrap().unwrap(),
                s.context.identity.profile.as_bytes()
            );
            assert!(!super::super::filesystem::pending(r.path()).unwrap());
        }
        assert!(!r.path().join(".messages").exists());
    }
    #[test]
    fn collisions_and_unsafe_targets_preserve_existing_bytes_ids_and_namespace() {
        let (r, s) = fixture();
        create(&s, "MSGQ(QGPL/ONE)").unwrap();
        let path = r.path().join("QGPL/ONE");
        let id = xattr::get(&path, object::L400_ID_ATTR).unwrap();
        assert!(create(&s, "MSGQ(QGPL/ONE) TEXT('overwrite')").is_err());
        assert_eq!(xattr::get(&path, object::L400_ID_ATTR).unwrap(), id);
        let file = r.path().join("QGPL/OTHER");
        fs::write(&file, b"unique fixture").unwrap();
        assert!(create(&s, "MSGQ(QGPL/OTHER)").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"unique fixture");
        symlink(&file, r.path().join("QGPL/ALIAS")).unwrap();
        assert!(create(&s, "MSGQ(QGPL/ALIAS)").is_err());
        symlink(r.path().join("QGPL"), r.path().join("LINKLIB")).unwrap();
        assert!(create(&s, "MSGQ(LINKLIB/ESCAPE)").is_err());
        assert!(!r.path().join("QGPL/ESCAPE").exists());
        for raw in [
            "MSGQ(QTEMP/TEMP)",
            "MSGQ(*LIBL/NEW)",
            "MSGQ(*ALL/NEW)",
            "MSGQ(QGPL/../NEW)",
            "MSGQ(QGPL/NEW) AUT(*ALL)",
            "MSGQ(QGPL/NEW) OWNER(ROOT)",
            "MSGQ(QGPL/NEW) FORCE(*YES)",
            "MSGQ(QGPL/NEW) EXTRA(x)",
            "TEXT('missing')",
        ] {
            assert!(create(&s, raw).is_err(), "{raw}");
        }
        assert!(create(&s, &format!("MSGQ(QGPL/NEW) TEXT('{}')", "é".repeat(129))).is_err());
        assert!(!r.path().join("QGPL/NEW").exists());
    }
    #[test]
    fn current_library_authority_and_peer_identity_are_rechecked_without_adopting_wire_identity() {
        let (r, mut s) = fixture();
        let lib = r.path().join("QGPL");
        xattr::set(
            &lib,
            object::L400_OWNER_UID_ATTR,
            s.peer.uid.wrapping_add(1).to_string().as_bytes(),
        )
        .unwrap();
        xattr::set(&lib, object::L400_OWNER_ATTR, b"OTHER").unwrap();
        let grant = |authority| {
            auth::set_object_authorities(
                &lib,
                &[
                    (s.context.identity.profile.clone(), authority),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        };
        grant(L400Authority::Change);
        create(&s, "MSGQ(ALLOWED)").unwrap();
        grant(L400Authority::Use);
        assert!(create(&s, "MSGQ(DENIED)").is_err());
        assert!(!lib.join("DENIED").exists());
        grant(L400Authority::Change);
        s.context.identity.profile = "FORGED".into();
        assert!(create(&s, "MSGQ(FORGED)").is_err());
        assert!(!lib.join("FORGED").exists());
    }
}
