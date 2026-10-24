//! Read canonical L400FMTFILE1 payloads from authorized catalog *FILE objects.
//! No creator/publication, namespace repair, history or alternative storage.
use super::*;
use crate::report_spool::CompiledFile;
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt};
use xattr::FileExt;
struct Definition {
    name: String,
    id: String,
    digest: String,
    manifest: String,
}
fn read(manager: &Manager, session: &Session, spec: &str) -> io::Result<Definition> {
    if session.context.root != manager.root {
        return Err(denied());
    }
    let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if identity.uid != session.context.identity.uid
        || identity.profile != session.context.identity.profile
    {
        return Err(denied());
    }
    let mut context = session.context.clone();
    context.identity = identity;
    crate::context::with_context(&context, || {
        let path = object::resolve_object_path(&manager.root, spec, None).map_err(invalid)?;
        let relative = path.strip_prefix(&manager.root).map_err(invalid)?;
        let library = path.parent().ok_or_else(denied)?;
        if relative.components().count() != 2
            || !std::fs::symlink_metadata(library)?.is_dir()
            || object::describe_object(library).map_err(invalid)?.objtype != "*LIB"
            || !auth::check_authority_for_identity(library, &context.identity, L400Authority::Use)
                .map_err(invalid)?
            || !auth::check_authority_for_identity(&path, &context.identity, L400Authority::Use)
                .map_err(invalid)?
            || !super::super::authority::permits(
                &path,
                &context.identity,
                crate::auth_granular::Operation::Read,
            )
            .map_err(invalid)?
        {
            return Err(denied());
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)?;
        let before = file.metadata()?;
        if !before.is_file()
            || before.nlink() != 1
            || before.len() > l400_format_file::MAX_MANIFEST_BYTES as u64
            || file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*FILE")
        {
            return Err(denied());
        }
        let id = String::from_utf8(file.get_xattr(object::L400_ID_ATTR)?.ok_or_else(denied)?)
            .map_err(invalid)?;
        if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(denied());
        }
        let mut bytes = vec![];
        (&file)
            .take(l400_format_file::MAX_MANIFEST_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        let after = file.metadata()?;
        let current = std::fs::symlink_metadata(&path)?;
        if bytes.len() > l400_format_file::MAX_MANIFEST_BYTES
            || before.len() != after.len()
            || before.mtime() != after.mtime()
            || before.mtime_nsec() != after.mtime_nsec()
            || before.ctime() != after.ctime()
            || before.ctime_nsec() != after.ctime_nsec()
            || current.dev() != after.dev()
            || current.ino() != after.ino()
            || !current.is_file()
            || current.nlink() != 1
            || file.get_xattr(object::L400_ID_ATTR)?.as_deref() != Some(id.as_bytes())
            || file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*FILE")
        {
            return Err(invalid("PRTF catalog snapshot changed"));
        }
        let model = CompiledFile::from_manifest(&bytes).map_err(invalid)?;
        let name = relative.to_str().ok_or_else(denied)?.to_string();
        if model.printer().is_none() || model.file().to_string() != name {
            return Err(invalid("Catalog object is not this canonical PRTF"));
        }
        Ok(Definition {
            name,
            id,
            digest: spool::digest(&bytes),
            manifest: String::from_utf8(bytes).map_err(invalid)?,
        })
    })
}
pub(super) fn execute(
    manager: &Manager,
    session: &Session,
    command: &str,
    raw: &str,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = if command == "L400DSPPRT" {
        &["PRTF"]
    } else {
        &["PRTF", "OBJID", "DIGEST", "OUTQ", "KEY", "NAME", "TEXT"]
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported catalog PRTF parameter"));
    }
    let required = |key: &str| {
        fields
            .get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let _read = catalog
        .try_read()
        .map_err(|_| invalid("Catalog busy; no PRTF admission"))?;
    super::super::command_catalog::authorize_compiled(session, command)?;
    if let Some(guard) = guard {
        guard.check()?;
    }
    if crate::cancellation::requested() || super::super::filesystem::pending(&manager.root)? {
        return Err(invalid(
            "PRTF request cancelled or catalog recovery required",
        ));
    }
    let definition = read(manager, session, required("PRTF")?)?;
    if command == "L400DSPPRT" {
        return Ok(Response {
            tables: vec![ResultTable {
                columns: ["PRTF", "OBJID", "SHA256", "MANIFEST"]
                    .map(String::from)
                    .to_vec(),
                rows: vec![vec![
                    Some(definition.name),
                    Some(definition.id),
                    Some(definition.digest),
                    Some(definition.manifest),
                ]],
            }],
            ..Response::status(
                "CPF0000",
                "Authorized canonical PRTF snapshot; not a publication receipt",
            )
        });
    }
    if required("OBJID")? != &definition.id || required("DIGEST")? != &definition.digest {
        return Err(invalid(
            "Reviewed PRTF identity/content changed; no output admitted",
        ));
    }
    super::super::command_catalog::authorize_compiled(session, "L400SPOOL")?;
    let args = ["OUTQ", "KEY", "NAME", "TEXT"]
        .into_iter()
        .map(|key| required(key).map(|value| format!("{key}({})", crate::cl::quote_value(value))))
        .collect::<io::Result<Vec<_>>>()?;
    // Keep the source read guard through the existing OUTQ authority/admission.
    // Its nested try_read may refuse contention, never wait/retry or drop pins.
    manager.execute(session, "L400SPOOL", &args.join(" "), catalog, guard)
}
