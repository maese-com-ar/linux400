//! Normal service package catalog lifecycle only. No loader or job execution.
use super::{KernelGuard, Response, ResultTable, Session};
use crate::{
    auth::{self, L400Authority},
    compiler::service::{ATTRIBUTE, Package, contract_digest},
    object,
};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::PathBuf,
    sync::RwLock,
};
use xattr::FileExt;
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
pub(super) fn handles(command: &str) -> bool {
    matches!(
        command,
        "CRTSRVPGM" | "DSPSRVPGM" | "L400BNDSRV" | "CRTBNDDIR" | "DSPBNDDIR"
    )
}
pub(super) fn path(session: &Session, name: &str) -> io::Result<PathBuf> {
    let upper = name.to_ascii_uppercase();
    let (lib, obj) = upper
        .split_once('/')
        .ok_or_else(|| invalid("Explicit LIB/NAME required"))?;
    let file = l400_format_file::FileName::new(lib, obj).map_err(invalid)?;
    if file.library() == "QTEMP" {
        return Err(invalid("Permanent library required"));
    }
    Ok(session
        .context
        .root
        .join(file.library())
        .join(file.object()))
}
pub(super) fn directory(path: &std::path::Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
}
pub(super) fn allowed(
    session: &Session,
    path: &std::path::Path,
    authority: L400Authority,
    op: crate::auth_granular::Operation,
) -> io::Result<()> {
    if !auth::check_authority_for_identity(path, &session.context.identity, authority)
        .map_err(invalid)?
        || !super::authority::permits(path, &session.context.identity, op).map_err(invalid)?
    {
        return Err(invalid("Service package authority denied"));
    }
    Ok(())
}
pub(super) fn stamp(m: &fs::Metadata) -> (u64, u64, u64, u32, u64, i64, i64, i64, i64) {
    (
        m.dev(),
        m.ino(),
        m.len(),
        m.mode(),
        m.nlink(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    )
}
pub(super) fn capture(
    session: &Session,
    path: &std::path::Path,
    kind: &str,
    attribute: &str,
) -> io::Result<Vec<u8>> {
    let root = directory(&session.context.root)?;
    let parent = path.parent().ok_or_else(|| invalid("Library missing"))?;
    let lib = directory(parent)?;
    let lb = lib.metadata()?;
    let rb = root.metadata()?;
    if lib.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
        return Err(invalid("Catalog library required"));
    }
    allowed(
        session,
        parent,
        L400Authority::Use,
        crate::auth_granular::Operation::Read,
    )?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let before = file.metadata()?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || before.len() > crate::compiler::MAX_NATIVE_MODULE as u64
        || file.get_xattr("user.l400.objtype")?.as_deref() != Some(kind.as_bytes())
        || file.get_xattr(object::L400_OBJATTR_ATTR)?.as_deref() != Some(attribute.as_bytes())
    {
        return Err(invalid(
            "Canonical single-link SRVPKG catalog object required",
        ));
    }
    let id = file
        .get_xattr(object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Catalog object ID required"))?;
    if id.is_empty() || id.len() > 128 || !id.iter().all(u8::is_ascii_graphic) {
        return Err(invalid("Invalid package catalog ID"));
    }
    allowed(
        session,
        path,
        L400Authority::Use,
        crate::auth_granular::Operation::Read,
    )?;
    let mut bytes = Vec::new();
    (&file)
        .take(crate::compiler::MAX_NATIVE_MODULE as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() != before.len() as usize
        || stamp(&before) != stamp(&file.metadata()?)
        || stamp(&before) != stamp(&fs::symlink_metadata(path)?)
        || stamp(&lb) != stamp(&lib.metadata()?)
        || stamp(&lb) != stamp(&fs::symlink_metadata(parent)?)
        || stamp(&rb) != stamp(&root.metadata()?)
        || stamp(&rb) != stamp(&fs::symlink_metadata(&session.context.root)?)
        || file.get_xattr(object::L400_ID_ATTR)?.as_deref() != Some(&id)
    {
        return Err(invalid("Package catalog identity changed"));
    }
    allowed(
        session,
        path,
        L400Authority::Use,
        crate::auth_granular::Operation::Read,
    )?;
    Ok(bytes)
}
pub(super) fn execute(
    session: &Session,
    command: &str,
    raw: &str,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    if super::binding_directory::handles(command, raw) {
        return super::binding_directory::execute(session, command, raw, catalog, guard);
    }
    if !handles(command) {
        return Err(invalid("Unknown local service command"));
    }
    if crate::cl::tokenize(raw)
        .map_err(invalid)?
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Local service commands require keyword parameters"));
    }
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let keys: &[&str] = match command {
        "CRTSRVPGM" => &["SRVPGM", "FROMFILE", "TEXT"],
        "DSPSRVPGM" => &["SRVPGM"],
        _ => &["SRVPGM", "CONTRACT"],
    };
    if fields.keys().any(|k| !keys.contains(&k.as_str())) {
        return Err(invalid("Unsupported local service parameter"));
    }
    let required = |key: &str| {
        fields
            .get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let destination = path(session, required("SRVPGM")?)?;
    let _write = if command == "CRTSRVPGM" {
        Some(catalog.try_write().map_err(|_| invalid("Catalog busy"))?)
    } else {
        None
    };
    let _read = if command != "CRTSRVPGM" {
        Some(catalog.try_read().map_err(|_| invalid("Catalog busy"))?)
    } else {
        None
    };
    super::command_catalog::authorize_compiled(session, command)?;
    if let Some(g) = guard {
        g.check()?;
    }
    if crate::cancellation::requested() || super::filesystem::pending(&session.context.root)? {
        return Err(invalid("Catalog unavailable; no service package operation"));
    }
    let bytes = if command == "CRTSRVPGM" {
        let source = path(session, required("FROMFILE")?)?;
        capture(session, &source, "*FILE", ATTRIBUTE)?
    } else {
        capture(session, &destination, "*SRVPGM", ATTRIBUTE)?
    };
    let package = Package::decode(&bytes)?;
    let digest = contract_digest(package.descriptor())?;
    if command == "L400BNDSRV" {
        if *required("CONTRACT")? != digest {
            return Err(invalid("Full local service contract/version mismatch"));
        }
        allowed(
            session,
            &destination,
            L400Authority::Use,
            crate::auth_granular::Operation::Execute,
        )?;
    }
    if command == "CRTSRVPGM" {
        session.writer_live()?;
        let library = destination.parent().unwrap();
        let lib = directory(library)?;
        if lib.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
            return Err(invalid("Catalog library required"));
        }
        allowed(
            session,
            library,
            L400Authority::Change,
            crate::auth_granular::Operation::Add,
        )?;
        let text = fields
            .get("TEXT")
            .map(String::as_str)
            .unwrap_or("Local static service package");
        if text.len() > 256 || text.chars().any(char::is_control) {
            return Err(invalid("Invalid service text"));
        }
        if let Some(db) = session.database.as_ref() {
            let lib = library.file_name().unwrap().to_str().unwrap();
            let name = destination.file_name().unwrap().to_str().unwrap();
            if db.contains_file(lib, name).map_err(invalid)? {
                return Err(invalid("Name occupied by database file"));
            }
        }
        super::command_catalog::authorize_compiled(session, command)?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() {
            return Err(invalid("Service creation cancelled"));
        }
        crate::context::with_context(&session.context, || {
            super::filesystem::create_catalog_payload(
                &session.context.root,
                &destination,
                "*SRVPGM",
                ATTRIBUTE,
                text,
                &bytes,
                command,
            )
        })?;
    }
    let id = super::filesystem::object_id(&destination)?;
    let rows = package
        .descriptor()
        .exports
        .iter()
        .map(|e| {
            vec![
                Some(required("SRVPGM").unwrap().to_ascii_uppercase()),
                Some(id.clone()),
                Some(digest.clone()),
                Some(e.name.clone()),
                Some(e.native_symbol.clone()),
                Some(e.semantic_version.to_string()),
                Some(e.signature().unwrap()),
                Some(crate::spool::digest(&bytes)),
                Some(package.recipe().producer.clone()),
                Some(package.recipe().source_sha256.clone()),
                Some(package.recipe().module_sha256.clone()),
                Some(package.module().len().to_string()),
                Some(package.language().into()),
            ]
        })
        .collect();
    Ok(Response {
        tables: vec![ResultTable {
            columns: [
                "SRVPGM",
                "OBJID",
                "CONTRACT_SHA256",
                "EXPORT",
                "SYMBOL",
                "VERSION",
                "SIGNATURE",
                "ARTIFACT_SHA256",
                "PRODUCER",
                "SOURCE_SHA256",
                "MODULE_SHA256",
                "MODULE_SIZE",
                "LANGUAGE",
            ]
            .map(String::from)
            .to_vec(),
            rows,
        }],
        ..Response::status(
            "CPF0000",
            if command == "L400BNDSRV" {
                "Static service link plan validated; no native activation"
            } else {
                "Local service package catalog operation completed"
            },
        )
    })
}
#[cfg(all(test, feature = "native-service-package-tests"))]
mod tests;
