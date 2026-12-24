//! Read canonical L400FMTFILE1 payloads from authorized catalog *FILE objects.
//! Normal create/read only; no replacement, namespace repair or history operations.
use super::*;
use crate::report_spool::CompiledFile;
use std::{fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt};
use xattr::FileExt;
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "DSPF/PRTF catalog unavailable or unauthorized",
    )
}
struct Definition {
    name: String,
    id: String,
    digest: String,
    manifest: String,
}
fn read(
    manager: &Manager,
    session: &Session,
    spec: &str,
    kind: l400_format_file::Kind,
) -> io::Result<Definition> {
    read_owned(&manager.root, &session.context, session.peer, spec, kind)
}
fn read_owned(
    root: &Path,
    caller: &crate::context::ExecutionContext,
    peer: super::super::PeerCredentials,
    spec: &str,
    kind: l400_format_file::Kind,
) -> io::Result<Definition> {
    if caller.root != root {
        return Err(denied());
    }
    let identity = crate::identity::account_identity(peer.uid, peer.gid)?;
    if identity.uid != caller.identity.uid || identity.profile != caller.identity.profile {
        return Err(denied());
    }
    let mut context = caller.clone();
    context.identity = identity;
    crate::context::with_context(&context, || {
        let path = object::resolve_typed_object_path(root, spec, None, "*FILE").map_err(invalid)?;
        let relative = path.strip_prefix(root).map_err(invalid)?;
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
        if model.kind() != kind
            || model.file().to_string() != name
            || file.get_xattr(object::L400_OBJATTR_ATTR)?.as_deref()
                != Some(model.attribute().as_bytes())
        {
            return Err(invalid("Catalog object is not this canonical DSPF/PRTF"));
        }
        Ok(Definition {
            name,
            id,
            digest: spool::digest(&bytes),
            manifest: String::from_utf8(bytes).map_err(invalid)?,
        })
    })
}
/// Read-only snapshot port derived only from an authenticated server Session.
/// No JobSession, command RPC, stream clone, native state or credential minting.
pub(in crate::service) struct DisplayCatalog {
    context: crate::context::ExecutionContext,
    peer: super::super::PeerCredentials,
    info: super::super::SessionInfo,
    namespace: (u64, u64),
    catalog: std::sync::Arc<RwLock<()>>,
    guard: Option<KernelGuard>,
}
impl DisplayCatalog {
    pub(in crate::service) fn for_session(
        session: &Session,
        catalog: std::sync::Arc<RwLock<()>>,
    ) -> io::Result<Self> {
        if session
            .writer_catalog
            .as_ref()
            .is_some_and(|c| !std::sync::Arc::ptr_eq(c, &catalog))
        {
            return Err(invalid("Display catalog lock mismatch"));
        }
        let m = std::fs::symlink_metadata(&session.context.root)?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(denied());
        }
        Ok(Self {
            context: session.context.clone(),
            peer: session.peer,
            info: session.info(),
            namespace: (m.dev(), m.ino()),
            catalog,
            guard: session.kernel_guard.clone(),
        })
    }
}
impl crate::display_exchange::CatalogSession for DisplayCatalog {
    fn display_snapshot(&mut self, reference: &str) -> io::Result<Response> {
        let _read = self
            .catalog
            .try_read()
            .map_err(|_| invalid("Display catalog busy"))?;
        let m = std::fs::symlink_metadata(&self.context.root)?;
        if !m.is_dir() || m.file_type().is_symlink() || (m.dev(), m.ino()) != self.namespace {
            return Err(denied());
        }
        if let Some(guard) = &self.guard {
            guard.check()?;
        }
        if crate::cancellation::requested()
            || super::super::filesystem::pending(&self.context.root)?
        {
            return Err(invalid("Display catalog unavailable; no recovery"));
        }
        let fresh = crate::identity::account_identity(self.peer.uid, self.peer.gid)?;
        if fresh.uid != self.context.identity.uid
            || fresh.profile != self.context.identity.profile
            || fresh.groups != self.context.identity.groups
            || fresh.group_ids != self.context.identity.group_ids
        {
            return Err(denied());
        }
        super::super::command_catalog::authorize_compiled_identity(
            &self.context.root,
            &self.context.identity,
            "L400DSPDSP",
        )?;
        let d = read_owned(
            &self.context.root,
            &self.context,
            self.peer,
            reference,
            l400_format_file::Kind::Display,
        )?;
        let mut r = snapshot_response(d, true);
        r.session = Some(self.info.clone());
        Ok(r)
    }
}
fn snapshot_response(definition: Definition, display: bool) -> Response {
    Response {
        tables: vec![ResultTable {
            columns: [
                if display { "DSPF" } else { "PRTF" },
                "OBJID",
                "SHA256",
                "MANIFEST",
            ]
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
            "Authorized canonical format snapshot; not a publication receipt",
        )
    }
}
pub(super) fn execute(
    manager: &Manager,
    session: &Session,
    command: &str,
    raw: &str,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    if matches!(command, "CRTPRTF" | "CRTDSPF") {
        return create(manager, session, command, raw, catalog, guard);
    }
    keyword_parameters(raw)?;
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = if command == "L400DSPPRT" {
        &["PRTF"]
    } else if command == "L400DSPDSP" {
        &["DSPF"]
    } else {
        &["PRTF", "OBJID", "DIGEST", "OUTQ", "KEY", "NAME", "TEXT"]
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported catalog DSPF/PRTF parameter"));
    }
    let required = |key: &str| {
        fields
            .get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let _read = catalog
        .try_read()
        .map_err(|_| invalid("Catalog busy; no format request"))?;
    super::super::command_catalog::authorize_compiled(session, command)?;
    if let Some(guard) = guard {
        guard.check()?;
    }
    if crate::cancellation::requested() || super::super::filesystem::pending(&manager.root)? {
        return Err(invalid(
            "Format request cancelled or catalog recovery required",
        ));
    }
    let display = command == "L400DSPDSP";
    let definition = read(
        manager,
        session,
        required(if display { "DSPF" } else { "PRTF" })?,
        if display {
            l400_format_file::Kind::Display
        } else {
            l400_format_file::Kind::Printer
        },
    )?;
    if matches!(command, "L400DSPPRT" | "L400DSPDSP") {
        return Ok(snapshot_response(definition, display));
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

fn keyword_parameters(raw: &str) -> io::Result<()> {
    if crate::cl::tokenize(raw)
        .map_err(invalid)?
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("DSPF/PRTF requires keyword parameters"));
    }
    Ok(())
}

/// Caller owns the catalog write lock through source validation and publication.
/// Existing normal namespace commit only; no recovery or interactive history.
fn create(
    manager: &Manager,
    session: &Session,
    command: &str,
    raw: &str,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    use l400_format_file::{FileName, Kind};
    keyword_parameters(raw)?;
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    if fields
        .keys()
        .any(|k| !["FILE", "SRCFILE", "SRCMBR", "TEXT"].contains(&k.as_str()))
    {
        return Err(invalid(
            "Unsupported DSPF/PRTF parameter; replacement and authority overrides unavailable",
        ));
    }
    let required = |key: &str| {
        fields
            .get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let qualified = |spec: &str| -> io::Result<FileName> {
        let (lib, name) = spec
            .split_once('/')
            .ok_or_else(|| invalid("Explicit LIB/FILE required"))?;
        FileName::new(lib, name).map_err(invalid)
    };
    let file = qualified(required("FILE")?)?;
    if file.library() == "QTEMP" {
        return Err(invalid(
            "Job-private QTEMP compiled formats are not supported",
        ));
    }
    qualified(required("SRCFILE")?)?;
    let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
    if text.len() > 256 || text.chars().any(char::is_control) {
        return Err(invalid("Invalid DSPF/PRTF text"));
    }
    let _write = catalog
        .try_write()
        .map_err(|_| invalid("Catalog busy; no format creation"))?;
    let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if session.context.root != manager.root
        || identity.uid != session.context.identity.uid
        || identity.profile != session.context.identity.profile
    {
        return Err(denied());
    }
    super::super::command_catalog::authorize_compiled(session, command)?;
    session.writer_live()?;
    if let Some(g) = guard {
        g.check()?;
    }
    if crate::cancellation::requested() || super::super::filesystem::pending(&manager.root)? {
        return Err(invalid(
            "Format creation cancelled or catalog recovery required",
        ));
    }
    let mut context = session.context.clone();
    context.identity = identity;
    crate::context::with_context(&context, || {
        let library = manager.root.join(file.library());
        let path = library.join(file.object());
        if !std::fs::symlink_metadata(&library)?.is_dir()
            || object::describe_object(&library).map_err(invalid)?.objtype != "*LIB"
            || !auth::check_authority_for_identity(
                &library,
                &context.identity,
                L400Authority::Change,
            )
            .map_err(invalid)?
            || !super::super::authority::permits(
                &library,
                &context.identity,
                crate::auth_granular::Operation::Add,
            )
            .map_err(invalid)?
        {
            return Err(denied());
        }
        if let Some(job) = session.database.as_ref()
            && job
                .contains_file(file.library(), file.object())
                .map_err(invalid)?
        {
            return Err(invalid("Name occupied by a database file"));
        }
        match std::fs::symlink_metadata(&path) {
            Ok(_) => return Err(invalid("Catalog object exists; no implicit replacement")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let source =
            super::super::source::read_for_compilation(required("SRCFILE")?, required("SRCMBR")?)
                .map_err(invalid)?;
        let kind = if command == "CRTPRTF" {
            Kind::Printer
        } else {
            Kind::Display
        };
        let model = CompiledFile::compile(file, kind, &source.content).map_err(invalid)?;
        let payload = model.manifest();
        session.writer_live()?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() {
            return Err(invalid("Format creation cancelled before publication"));
        }
        // All parser, authority, namespace and size checks precede staging.
        super::super::filesystem::create_catalog_payload(
            &manager.root,
            &path,
            "*FILE",
            model.attribute(),
            text,
            &payload,
            command,
        )?;
        Ok(Response {
            tables: vec![ResultTable {
                columns: [
                    "FILE",
                    "ATTRIBUTE",
                    "OBJID",
                    "SHA256",
                    "SRCFILE",
                    "SOURCE_SHA256",
                ]
                .map(String::from)
                .to_vec(),
                rows: vec![vec![
                    Some(model.file().to_string()),
                    Some(model.attribute().into()),
                    Some(super::super::filesystem::object_id(&path)?),
                    Some(spool::digest(&payload)),
                    Some(source.reference),
                    Some(spool::digest(source.content.as_bytes())),
                ]],
            }],
            ..Response::status(
                "CPF0000",
                "Canonical format created; private object, no implicit replacement",
            )
        })
    })
}
