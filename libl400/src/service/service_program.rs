//! Service construction/image-binding catalog lifecycle. Data only: no loader.
use super::{KernelGuard, Response, ResultTable, Session};
use crate::{
    auth::{self, L400Authority},
    compiler::service::{ATTRIBUTE, Package, contract_digest, image::binding},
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
pub(super) enum Construction {
    Package(Box<Package>),
    Image(Box<binding::Binding>),
    Resource(Box<super::activation::binder::imports::resources::mixed::Manifest>),
}
impl Construction {
    pub(super) fn decode(attribute: &str, bytes: &[u8]) -> io::Result<Self> {
        match attribute {
            ATTRIBUTE => Package::decode(bytes).map(Box::new).map(Self::Package),
            binding::ATTRIBUTE => binding::Binding::decode(bytes)
                .map(Box::new)
                .map(Self::Image),
            super::own_services::SERVICE_ATTRIBUTE => {
                super::activation::binder::imports::resources::mixed::Manifest::decode(bytes)
                    .map(Box::new)
                    .map(Self::Resource)
                    .map_err(invalid)
            }
            _ => Err(invalid(
                "Explicit SRVPKG, SRVIMG or SRVRES3 attribute required",
            )),
        }
    }
    pub(super) fn package(&self) -> io::Result<&Package> {
        match self {
            Self::Package(p) => Ok(p),
            Self::Image(i) => Ok(i.package()),
            Self::Resource(_) => Err(invalid(
                "Resource3 construction is not ABI2; explicit resource context required",
            )),
        }
    }
    fn image_sha256(&self) -> Option<String> {
        match self {
            Self::Package(_) | Self::Resource(_) => None,
            Self::Image(i) => Some(i.receipt().image_sha256.clone()),
        }
    }
}
pub(super) fn capture_construction(
    session: &Session,
    path: &std::path::Path,
    kind: &str,
) -> io::Result<(String, Vec<u8>, Construction)> {
    reader(session).capture_construction(path, kind)
}
pub(super) fn handles(command: &str) -> bool {
    matches!(
        command,
        "CRTSRVPGM" | "DSPSRVPGM" | "L400BNDSRV" | "CRTBNDDIR" | "DSPBNDDIR"
    )
}
pub(super) fn path(session: &Session, name: &str) -> io::Result<PathBuf> {
    reader(session).path(name)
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
    reader(session).allowed(path, authority, op)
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
    reader(session).capture(path, kind, attribute)
}

/// Read-only view of an already authenticated host identity; never wire credentials.
pub(super) struct Reader<'a> {
    pub root: &'a std::path::Path,
    pub identity: &'a crate::auth::L400Identity,
}
fn reader(session: &Session) -> Reader<'_> {
    Reader {
        root: &session.context.root,
        identity: &session.context.identity,
    }
}
impl Reader<'_> {
    pub(super) fn capture_construction(
        &self,
        path: &std::path::Path,
        kind: &str,
    ) -> io::Result<(String, Vec<u8>, Construction)> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let attribute = match file.get_xattr(object::L400_OBJATTR_ATTR)?.as_deref() {
            Some(b"SRVPKG") => ATTRIBUTE,
            Some(b"SRVIMG") => binding::ATTRIBUTE,
            Some(b"SRVRES3") => super::own_services::SERVICE_ATTRIBUTE,
            _ => return Err(invalid("Explicit SRVPKG or SRVIMG catalog object required")),
        };
        // capture revalidates the selected attribute, file and namespace identity.
        let bytes = self.capture(path, kind, attribute)?;
        let construction = Construction::decode(attribute, &bytes)?;
        Ok((attribute.into(), bytes, construction))
    }
    pub(super) fn path(&self, name: &str) -> io::Result<PathBuf> {
        let upper = name.to_ascii_uppercase();
        let (lib, obj) = upper
            .split_once('/')
            .ok_or_else(|| invalid("Explicit LIB/NAME required"))?;
        let file = l400_format_file::FileName::new(lib, obj).map_err(invalid)?;
        if file.library() == "QTEMP" {
            return Err(invalid("Permanent library required"));
        }
        Ok(self.root.join(file.library()).join(file.object()))
    }
    pub(super) fn allowed(
        &self,
        path: &std::path::Path,
        authority: L400Authority,
        op: crate::auth_granular::Operation,
    ) -> io::Result<()> {
        if !auth::check_authority_for_identity(path, self.identity, authority).map_err(invalid)?
            || !super::authority::permits(path, self.identity, op).map_err(invalid)?
        {
            return Err(invalid("Service package authority denied"));
        }
        Ok(())
    }
    pub(super) fn capture(
        &self,
        path: &std::path::Path,
        kind: &str,
        attribute: &str,
    ) -> io::Result<Vec<u8>> {
        let root = directory(self.root)?;
        let parent = path.parent().ok_or_else(|| invalid("Library missing"))?;
        let lib = directory(parent)?;
        let lb = lib.metadata()?;
        let rb = root.metadata()?;
        if lib.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
            return Err(invalid("Catalog library required"));
        }
        self.allowed(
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
                "Canonical single-link catalog object with the selected attribute required",
            ));
        }
        let id = file
            .get_xattr(object::L400_ID_ATTR)?
            .ok_or_else(|| invalid("Catalog object ID required"))?;
        if id.is_empty() || id.len() > 128 || !id.iter().all(u8::is_ascii_graphic) {
            return Err(invalid("Invalid package catalog ID"));
        }
        self.allowed(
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
            || stamp(&rb) != stamp(&fs::symlink_metadata(self.root)?)
            || file.get_xattr(object::L400_ID_ATTR)?.as_deref() != Some(&id)
        {
            return Err(invalid("Package catalog identity changed"));
        }
        self.allowed(
            path,
            L400Authority::Use,
            crate::auth_granular::Operation::Read,
        )?;
        Ok(bytes)
    }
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
        _ => &["SRVPGM", "CONTRACT", "ACTION", "PGM", "EXPORT", "DISPLAY"],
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
    let publish_program = command == "L400BNDSRV"
        && fields
            .get("ACTION")
            .is_some_and(|s| s.eq_ignore_ascii_case("*PGM"));
    let _write = if command == "CRTSRVPGM" || publish_program {
        Some(catalog.try_write().map_err(|_| invalid("Catalog busy"))?)
    } else {
        None
    };
    let _read = if command != "CRTSRVPGM" && !publish_program {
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
    let (attribute, bytes, construction) = if command == "CRTSRVPGM" {
        let source = path(session, required("FROMFILE")?)?;
        capture_construction(session, &source, "*FILE")?
    } else {
        capture_construction(session, &destination, "*SRVPGM")?
    };
    if let Construction::Resource(manifest) = &construction {
        return super::own_services::command(
            session,
            command,
            &fields,
            &destination,
            &bytes,
            manifest,
        );
    }
    if fields
        .get("ACTION")
        .is_some_and(|s| !s.eq_ignore_ascii_case("*CHECK"))
        || fields.contains_key("PGM")
        || fields.contains_key("EXPORT")
        || fields.contains_key("DISPLAY")
    {
        return Err(invalid(
            "Resource admission/application parameters require explicit SRVRES3; ABI2 unchanged",
        ));
    }
    let package = construction.package()?;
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
            .unwrap_or("Local service construction or image binding");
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
                &attribute,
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
                Some(attribute.clone()),
                construction.image_sha256(),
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
                "CONSTRUCTION",
                "IMAGE_SHA256",
            ]
            .map(String::from)
            .to_vec(),
            rows,
        }],
        ..Response::status(
            "CPF0000",
            if command == "L400BNDSRV" {
                "Pinned service link plan validated; no native activation or runtime adoption"
            } else {
                "Local service package catalog operation completed"
            },
        )
    })
}
#[cfg(all(test, feature = "native-service-package-tests"))]
mod tests;
