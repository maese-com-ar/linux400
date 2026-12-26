//! Inspect current compiled definitions and authorized application commands.
use super::{Request, Response, ResultTable, Session};
use crate::cmd::{COMMAND_METADATA, COMMAND_METADATA_SCHEMA_VERSION, CommandMetadata};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use xattr::FileExt;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
pub(super) fn allowed(identity: &crate::auth::L400Identity, path: &Path) -> io::Result<()> {
    if !crate::auth::check_authority_for_identity(path, identity, crate::auth::L400Authority::Use)
        .map_err(io::Error::other)?
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Command catalog unavailable or unauthorized",
        ));
    }
    Ok(())
}
fn library(root: &Path, identity: &crate::auth::L400Identity) -> io::Result<File> {
    let path = root.join("QSYS");
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    allowed(identity, &path)?;
    if file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
        return Err(invalid("QSYS is not a catalog library"));
    }
    Ok(file)
}
fn definition(
    root: &Path,
    identity: &crate::auth::L400Identity,
    metadata: &CommandMetadata,
) -> io::Result<Vec<Option<String>>> {
    let _library = library(root, identity)?;
    let path = root.join("QSYS").join(metadata.name);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 {
        return Err(invalid("Unsafe command catalog entry"));
    }
    allowed(identity, &path)?;
    for (name, expected) in [
        ("user.l400.objtype", "*CMD".to_string()),
        (
            "user.l400.cmd.schema",
            COMMAND_METADATA_SCHEMA_VERSION.to_string(),
        ),
        ("user.l400.cmd.text", metadata.text.to_string()),
        ("user.l400.cmd.authority", metadata.authority.to_string()),
        ("user.l400.cmd.status", metadata.status().to_string()),
        (
            "user.l400.cmd.params",
            crate::cmd::format_command_params(metadata),
        ),
    ] {
        if file.get_xattr(name)?.as_deref() != Some(expected.as_bytes()) {
            return Err(invalid(
                "Command definition differs from current shared catalog; review/bootstrap required",
            ));
        }
    }
    let id = file
        .get_xattr(crate::object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Command identity missing"))?;
    if id.is_empty()
        || id.len() > 128
        || !id
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(b))
    {
        return Err(invalid("Command identity invalid"));
    }
    let current = fs::symlink_metadata(path)?;
    let after = file.metadata()?;
    let stable = |m: &fs::Metadata| {
        (
            m.dev(),
            m.ino(),
            m.mode(),
            m.uid(),
            m.gid(),
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
            m.nlink(),
        )
    };
    if stable(&before) != stable(&after) || stable(&after) != stable(&current) {
        return Err(invalid("Command catalog entry changed during read"));
    }
    let view =
        crate::cmd::runtime_command_metadata(metadata.name).expect("known shared definition");
    Ok([
        "QSYS".into(),
        view.name.into(),
        String::from_utf8(id).map_err(io::Error::other)?,
        COMMAND_METADATA_SCHEMA_VERSION.to_string(),
        view.linux400_level().into(),
        view.status().into(),
        view.authority.into(),
        view.text.into(),
    ]
    .into_iter()
    .map(Some)
    .collect())
}
fn selector(value: &str, listing: bool) -> io::Result<(String, bool)> {
    let value = value.to_ascii_uppercase();
    let name = if let Some((library, name)) = value.split_once('/') {
        if library != "QSYS" || name.contains('/') {
            return Err(invalid(
                "This readonly catalog supports QSYS definitions only",
            ));
        }
        name
    } else {
        &value
    };
    if listing && ["*ALL", "*"].contains(&name) {
        return Ok((String::new(), true));
    }
    let (name, prefix) = if listing {
        name.strip_suffix('*')
            .map_or((name, false), |name| (name, true))
    } else {
        (name, false)
    };
    crate::object::validate_object_name(name).map_err(io::Error::other)?;
    Ok((name.into(), prefix))
}
fn fresh_identity(session: &Session) -> io::Result<()> {
    let fresh = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if fresh.uid != session.context.identity.uid
        || fresh.profile != session.context.identity.profile
        || fresh.group_ids != session.context.identity.group_ids
        || fresh.groups != session.context.identity.groups
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Authenticated catalog identity changed; open a fresh session",
        ));
    }
    Ok(())
}
pub(super) fn authorize_compiled(session: &Session, name: &str) -> io::Result<()> {
    fresh_identity(session)?;
    authorize_compiled_identity(&session.context.root, &session.context.identity, name)
}
/// Caller must already hold a fresh authenticated identity (Session or Owner).
pub(super) fn authorize_compiled_identity(
    root: &Path,
    identity: &crate::auth::L400Identity,
    name: &str,
) -> io::Result<()> {
    let metadata =
        crate::cmd::command_metadata(name).ok_or_else(|| invalid("Unknown compiled command"))?;
    definition(root, identity, metadata).map(|_| ())
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    fresh_identity(session)?;
    crate::cl::validate_arguments(&request.arguments).map_err(io::Error::other)?;
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(io::Error::other)?;
    let listing = request.command.eq_ignore_ascii_case("WRKCMD");
    let keys: &[&str] = if listing {
        &["CMD", "AUTH", "STATUS"]
    } else {
        &["CMD"]
    };
    if fields.keys().any(|key| !keys.contains(&key.as_str())) {
        return Err(invalid("Unsupported command catalog parameter"));
    }
    let spec = fields
        .get("CMD")
        .map(String::as_str)
        .or(if listing { Some("*ALL") } else { None })
        .ok_or_else(|| invalid("CMD is required"))?;
    let authority = fields
        .get("AUTH")
        .map_or("*ALL", String::as_str)
        .to_ascii_uppercase();
    let status = fields
        .get("STATUS")
        .map_or("*ALL", String::as_str)
        .to_ascii_uppercase();
    if !["*ALL", "*USE", "*CHANGE"].contains(&authority.as_str())
        || ![
            "*ALL",
            "L0",
            "L1",
            "L2",
            "L3",
            "L4",
            "L5",
            "PLANNED",
            "STUB-VISIBLE",
            "PARTIAL",
            "OPERATIONAL",
            "IBMI-SHAPED",
            "RELEASE-GATED",
        ]
        .contains(&status.as_str())
    {
        return Err(invalid("Invalid command catalog AUTH or STATUS filter"));
    }
    if let Some((lib, pattern)) = spec.to_ascii_uppercase().split_once('/')
        && lib != "QSYS"
    {
        return crate::context::with_context(&session.context, || {
            super::user_command::describe(session, request, lib, pattern, &authority, &status)
        });
    }
    let (name, prefix) = selector(spec, listing)?;
    let _library = library(&session.context.root, &session.context.identity)?;
    let mut definitions = Vec::new();
    let mut rows = Vec::new();
    for metadata in COMMAND_METADATA {
        let view =
            crate::cmd::runtime_command_metadata(metadata.name).expect("known shared definition");
        if !(if prefix {
            metadata.name.starts_with(&name)
        } else {
            metadata.name == name
        }) || (authority != "*ALL" && !view.authority.eq_ignore_ascii_case(&authority))
            || (status != "*ALL"
                && !metadata.status().eq_ignore_ascii_case(&status)
                && !metadata.linux400_level().eq_ignore_ascii_case(&status))
        {
            continue;
        }
        match definition(&session.context.root, &session.context.identity, metadata) {
            Ok(row) => {
                definitions.push(view);
                rows.push(row);
            }
            Err(error)
                if listing
                    && [io::ErrorKind::PermissionDenied, io::ErrorKind::NotFound]
                        .contains(&error.kind()) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        }
    }
    if !listing && rows.is_empty() {
        return Err(invalid("Compiled command unavailable in QSYS catalog"));
    }
    output(request, rows, definitions.first().copied(), None)
}

pub(super) fn output(
    request: &Request,
    rows: Vec<Vec<Option<String>>>,
    metadata: Option<CommandMetadata>,
    example: Option<String>,
) -> io::Result<Response> {
    let mut tables = vec![ResultTable {
        columns: [
            "LIB",
            "CMD",
            "ID",
            "SCHEMA",
            "LEVEL",
            "STATUS",
            "AUTHORITY",
            "TEXT",
        ]
        .map(String::from)
        .into(),
        rows,
    }];
    if request.command.eq_ignore_ascii_case("DSPCMD") {
        let metadata = metadata.ok_or_else(|| invalid("Missing command metadata"))?;
        tables.push(ResultTable {
            columns: ["PARAMETER", "TYPE", "REQUIRED", "VALUES", "DEFAULT"]
                .map(String::from)
                .into(),
            rows: metadata
                .parameters
                .iter()
                .map(|p| {
                    [
                        p.name.into(),
                        p.type_.into(),
                        p.required.to_string(),
                        p.values.into(),
                        p.default.into(),
                    ]
                    .into_iter()
                    .map(Some)
                    .collect()
                })
                .collect(),
        });
        tables.push(ResultTable {
            columns: vec!["COMMAND".into()],
            rows: if let Some(command) = example {
                vec![vec![Some(command)]]
            } else {
                crate::cmd::runtime_command_examples(metadata.name)
                    .iter()
                    .map(|e| vec![Some((*e).into())])
                    .collect()
            },
        });
    }
    let message = tables
        .iter()
        .map(ResultTable::display)
        .collect::<Vec<_>>()
        .join("\n\n");
    if message.len() > super::MAX_FRAME / 2 {
        return Err(invalid("Command catalog result exceeds bounded response"));
    }
    Ok(Response {
        tables: if request.structured {
            tables
        } else {
            Vec::new()
        },
        ..Response::status("CPF0000", message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Session) {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        super::super::private_directory(&root.path().join(".jobs")).unwrap();
        let session = Session::create(
            root.path(),
            super::super::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        (root, session)
    }
    fn query(session: &Session, command_name: &str, args: &str) -> io::Result<Response> {
        command(
            session,
            &Request {
                version: super::super::PROTOCOL_VERSION,
                command: command_name.into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
        )
    }
    #[test]
    fn readonly_details_and_filtered_list_share_exact_current_definition() {
        let (_root, session) = fixture();
        let response = query(&session, "DSPCMD", "CMD(QSYS/WRKUSRJOB)").unwrap();
        assert_eq!(response.tables.len(), 3);
        assert_eq!(response.tables[0].rows[0][1].as_deref(), Some("WRKUSRJOB"));
        assert_eq!(response.tables[1].rows[0][0].as_deref(), Some("USER"));
        assert_eq!(response.tables[1].rows[0][4].as_deref(), Some("*CURRENT"));
        let filtered = query(&session, "WRKCMD", "CMD(WRKUSR*) STATUS(L2)").unwrap();
        let mut names: Vec<_> = filtered.tables[0]
            .rows
            .iter()
            .map(|row| row[1].as_deref().unwrap())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["WRKUSRJOB", "WRKUSRPRF"]);
        assert!(
            query(&session, "WRKCMD", "CMD(WRKUSRJOB) AUTH(*CHANGE)")
                .unwrap()
                .tables[0]
                .rows
                .is_empty()
        );
        // An explicit application library must never fall back to QSYS.
        let local = query(&session, "WRKCMD", "CMD(QGPL/WRKUSRJOB)").unwrap();
        assert!(local.tables[0].rows.is_empty());
        assert!(query(&session, "DSPCMD", "CMD(QGPL/WRKUSRJOB)").is_err());
        for args in [
            "CMD(../WRKUSRJOB)",
            "CMD(QGPL/../WRKUSRJOB)",
            "CMD(QTEMP/WRKUSRJOB)",
            "CMD(*WRK)",
            "CMD(WRK*) AUTH(ROOT)",
            "CMD(WRK*) STATUS(UNKNOWN)",
            "CMD(WRK*) CMD(CALL)",
            "CMD(WRK*) PID(1)",
        ] {
            assert!(query(&session, "WRKCMD", args).is_err(), "{args}");
        }
    }

    #[test]
    fn message_file_commands_require_current_definition_before_dispatch_without_repair() {
        let (root, mut session) = fixture();
        // The shared fixture previously served only read-only catalog queries.
        // A mutating session needs the same journal setup as runtime startup.
        super::super::filesystem::recover(root.path()).unwrap();
        let invoke = |session: &mut Session, name: &str, raw: &str| {
            session.execute(Request {
                version: super::super::PROTOCOL_VERSION,
                command: name.into(),
                arguments: crate::cl::tokenize(raw).unwrap(),
                structured: true,
            })
        };
        let created = invoke(&mut session, "CRTMSGF", "MSGF(QGPL/DEFINITIONS)");
        assert_eq!(created.code, "CPF0000", "{}", created.message);
        let object = root.path().join("QGPL/DEFINITIONS");
        for (name, raw) in [
            ("CRTMSGF", "MSGF(QGPL/CREATED)"),
            (
                "ADDMSGD",
                "MSGF(QGPL/DEFINITIONS) MSGID(APP0001) MSGTYPE(*INFO) MSG(retained)",
            ),
            ("DSPMSGD", "MSGF(QGPL/DEFINITIONS)"),
        ] {
            let command = root.path().join("QSYS").join(name);
            let before = xattr::get(&object, super::super::message_file::VALUE_ATTR).unwrap();
            xattr::set(&command, "user.l400.cmd.schema", b"81").unwrap();
            let denied = invoke(&mut session, name, raw);
            assert_eq!(denied.code, "CPF0001");
            assert!(denied.tables.is_empty());
            assert!(denied.message.contains("Command definition differs"));
            assert_eq!(
                xattr::get(&command, "user.l400.cmd.schema")
                    .unwrap()
                    .unwrap(),
                b"81"
            );
            assert_eq!(
                xattr::get(&object, super::super::message_file::VALUE_ATTR).unwrap(),
                before
            );
            if name == "CRTMSGF" {
                assert!(!root.path().join("QGPL/CREATED").exists());
            }
            xattr::set(
                &command,
                "user.l400.cmd.schema",
                COMMAND_METADATA_SCHEMA_VERSION.to_string().as_bytes(),
            )
            .unwrap();
            assert_eq!(invoke(&mut session, name, raw).code, "CPF0000");
        }
    }
    #[test]
    fn stale_metadata_unsafe_leaf_and_identity_changes_never_return_partial_definition() {
        let (root, mut session) = fixture();
        let path = root.path().join("QSYS/WRKUSRJOB");
        xattr::set(&path, "user.l400.cmd.schema", b"999").unwrap();
        assert!(query(&session, "DSPCMD", "CMD(WRKUSRJOB)").is_err());
        assert!(query(&session, "WRKCMD", "CMD(WRKUSR*)").is_err());
        xattr::set(
            &path,
            "user.l400.cmd.schema",
            COMMAND_METADATA_SCHEMA_VERSION.to_string().as_bytes(),
        )
        .unwrap();
        fs::hard_link(&path, root.path().join("alias")).unwrap();
        assert!(query(&session, "DSPCMD", "CMD(WRKUSRJOB)").is_err());
        fs::remove_file(root.path().join("alias")).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("CALL", &path).unwrap();
        assert!(query(&session, "DSPCMD", "CMD(WRKUSRJOB)").is_err());
        session.context.identity.profile = "FORGED".into();
        assert_eq!(
            query(&session, "WRKCMD", "CMD(*)").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    #[test]
    fn current_object_and_library_authority_are_required_for_each_query() {
        let (root, session) = fixture();
        let path = root.path().join("QSYS/WRKUSRJOB");
        xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        crate::auth::grant_object_authority(
            &path,
            &session.context.identity.profile,
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        crate::auth::grant_object_authority(&path, "*PUBLIC", crate::auth::L400Authority::Exclude)
            .unwrap();
        assert_eq!(
            query(&session, "DSPCMD", "CMD(WRKUSRJOB)")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(
            query(&session, "WRKCMD", "CMD(WRKUSRJOB)").unwrap().tables[0]
                .rows
                .is_empty()
        );
        let library = root.path().join("QSYS");
        xattr::set(&library, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
        crate::auth::grant_object_authority(
            &library,
            &session.context.identity.profile,
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        crate::auth::grant_object_authority(
            &library,
            "*PUBLIC",
            crate::auth::L400Authority::Exclude,
        )
        .unwrap();
        assert_eq!(
            query(&session, "WRKCMD", "CMD(*)").unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
