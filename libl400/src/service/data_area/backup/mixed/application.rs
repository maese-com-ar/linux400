//! Bounded, data-only capture of application components. Decode into a
//! service-owned private directory, then re-read with the catalog validators.
//! No compiler, linker or program is run by capture, inspection or restore.
use super::*;
use crate::{object, service};

const HEADER_LIMIT: usize = 16 * 1024 * 1024;
pub(super) const LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    name: String,
    size: usize,
    sha256: String,
    attributes: BTreeMap<String, Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Application {
    version: u8,
    platform: String,
    pub(super) catalog: [CatalogEntry; 2],
    identity: Identity,
    profiles: ProfileBindings,
    members: Vec<Member>,
}

fn allowed(attributes: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    let mut total = 0;
    for (key, value) in attributes {
        total += key.len() + value.len();
        if !matches!(
            key.as_str(),
            crate::zfs::L400_OBJTYPE_ATTR
                | object::L400_OBJATTR_ATTR
                | object::L400_ID_ATTR
                | object::L400_TEXT_ATTR
                | object::L400_OWNER_ATTR
                | object::L400_OWNER_UID_ATTR
                | object::L400_CREATED_ATTR
                | object::L400_CHANGED_ATTR
                | object::L400_SIZE_ATTR
                | object::L400_LAST_INTEGRITY_CHECK_ATTR
                | crate::storage::L400_DATA_FORMAT_VERSION_ATTR
                | crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR
                | "user.l400.toolchain"
                | "user.l400.toolchain_version"
                | crate::auth::L400_AUTH_ATTR
                | crate::auth::L400_AUTH_VERSION_ATTR
                | crate::auth::L400_AUTH_MANIFEST_ATTR
                | crate::auth::L400_GROUP_AUTH_ATTR
        ) || key.contains('\0')
            || key.len() > 255
            || value.len() > 65536
            || total > 128 * 1024
            || attributes.len() > 128
        {
            return Err(bad("Unsupported application attributes"));
        }
    }
    Ok(())
}

fn attr<'a>(item: &'a CatalogEntry, key: &str) -> io::Result<&'a str> {
    std::str::from_utf8(
        item.attributes
            .get(key)
            .ok_or_else(|| bad("Missing application attribute"))?,
    )
    .map_err(bad)
}

fn private(item: &CatalogEntry, mode: u32) -> io::Result<()> {
    if item.uid != unsafe { libc::geteuid() }
        || item.gid != unsafe { libc::getegid() }
        || item.mode != mode
    {
        return Err(bad("Expected private service-owned application object"));
    }
    allowed(&item.attributes)?;
    id(item)?;
    Ok(())
}

fn shape(item: &CatalogEntry) -> io::Result<()> {
    let kind = attr(item, crate::zfs::L400_OBJTYPE_ATTR)?;
    let attribute = attr(item, object::L400_OBJATTR_ATTR)?;
    let mode = match (kind, attribute, item.directory) {
        ("*FILE", "SRC", true) => 0o700,
        ("*PGM", "CL" | "C" | "CBL" | "RPGLE" | "CLJOB1" | "CLJOB2", false) => 0o700,
        ("*MODULE", "C" | "CL" | "CBL", false)
        | ("*FILE", "DSPF" | "PRTF" | "BNDDIR", false)
        | ("*PGM", "RSPGM3", false)
        | ("*FILE" | "*SRVPGM", "SRVPKG" | "SRVIMG" | "SRVRES3", false)
        | ("*CMD", service::user_command::ATTRIBUTE, false)
        | ("*MENU", "MENU", false) => 0o600,
        _ => return Err(bad("Unsupported application member type or format")),
    };
    private(item, mode)
}

fn validate_file(path: &Path, item: &CatalogEntry, input: &File, data: &[u8]) -> io::Result<()> {
    let object = object::describe_object(path).map_err(bad)?;
    service::integrity::check_filesystem(path, &object).map_err(bad)?;
    let attribute = attr(item, object::L400_OBJATTR_ATTR)?;
    match (object.objtype.as_str(), attribute) {
        ("*PGM", crate::compiler::cl_plan::ATTRIBUTE) => {
            crate::compiler::cl_plan::Plan::decode(data).map_err(bad)?;
        }
        ("*PGM", crate::compiler::cl_dynamic::artifact::ATTRIBUTE) => {
            crate::compiler::cl_dynamic::artifact::decode(data)
                .map_err(|_| bad("Invalid parameterized CL application"))?;
        }
        ("*PGM", "RSPGM3")
        | ("*FILE", "BNDDIR")
        | ("*FILE" | "*SRVPGM", "SRVPKG" | "SRVIMG" | "SRVRES3") => {}
        ("*PGM", _) => service::program_view::verify_broker_image(input, data)?,
        ("*MODULE", _) => service::compile::verify_saved_module(&item.path, data)?,
        ("*FILE", "PRTF" | "DSPF")
        | ("*MENU", "MENU")
        | ("*CMD", service::user_command::ATTRIBUTE) => {}
        _ => return Err(bad("Unexpected application object")),
    }
    Ok(())
}

pub(super) fn capture(root: &Path, library: &CatalogEntry, name: &str) -> io::Result<Vec<u8>> {
    let ctx = context(root, &library.path)?;
    crate::context::with_context(&ctx, || capture_inner(root, library, name))
}

fn capture_inner(root: &Path, library: &CatalogEntry, name: &str) -> io::Result<Vec<u8>> {
    check_name(name)?;
    private(library, 0o700)?;
    let reference = format!("{}/{name}", library.path);
    let path = root.join(&reference);
    let before = fs::symlink_metadata(&path)?;
    if !before.is_dir() && (!before.is_file() || before.nlink() != 1 || before.len() > LIMIT) {
        return Err(bad("Invalid application object carrier"));
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&path)?;
    if stamp(&file.metadata()?) != stamp(&before) {
        return Err(bad("Application member changed"));
    }
    let mut item = CatalogEntry {
        path: reference,
        directory: before.is_dir(),
        uid: before.uid(),
        gid: before.gid(),
        mode: before.mode() & 0o7777,
        attributes: attributes(&file)?,
        content: None,
    };
    shape(&item)?;
    let mut payload = Vec::new();
    let mut members = Vec::new();
    if item.directory {
        let project = service::source::catalog::snapshot(&path).map_err(bad)?;
        for m in &project.members {
            let meta = fs::symlink_metadata(path.join(&m.name))?;
            if meta.uid() != item.uid || meta.gid() != item.gid || meta.mode() & 0o7777 != 0o600 {
                return Err(bad("Expected a private source member"));
            }
            members.push(Member {
                name: m.name.clone(),
                size: m.content.len(),
                sha256: digest(m.content.as_bytes()),
                attributes: m.attributes.clone(),
            });
            payload.extend_from_slice(m.content.as_bytes());
        }
        project.revalidate().map_err(bad)?;
    } else {
        payload = crate::persistence::read_bounded(&file, LIMIT)?;
        if before.len() != payload.len() as u64 {
            return Err(bad("Incomplete application content"));
        }
        item.content = Some(digest(&payload));
        validate_file(&path, &item, &file, &payload)?;
    }
    if stamp(&before) != stamp(&file.metadata()?)
        || stamp(&before) != stamp(&fs::symlink_metadata(&path)?)
    {
        return Err(bad("Application generation changed during capture"));
    }
    let catalog = [library.clone(), item];
    let (identity, profiles) = observed_identity(&catalog, &[])?;
    let app = Application {
        version: 1,
        platform: platform(),
        catalog,
        identity,
        profiles,
        members,
    };
    let header = serde_json::to_vec(&app).map_err(bad)?;
    if header.len() > HEADER_LIMIT || 4 + header.len() + payload.len() > LIMIT as usize {
        return Err(bad("Application component exceeds capacity"));
    }
    let mut output = Vec::with_capacity(4 + header.len() + payload.len());
    output.extend_from_slice(&(header.len() as u32).to_be_bytes());
    output.extend_from_slice(&header);
    output.extend_from_slice(&payload);
    Ok(output)
}

fn write_file(
    path: &Path,
    mode: u32,
    attrs: &BTreeMap<String, Vec<u8>>,
    bytes: &[u8],
) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    file.write_all(bytes)?;
    for (key, value) in attrs {
        file.set_xattr(key, value)?;
    }
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.sync_all()
}

impl Application {
    pub(super) fn decode(input: &[u8], revalidate: bool) -> io::Result<(Self, &[u8])> {
        let (length, data) = input
            .split_first_chunk::<4>()
            .ok_or_else(|| bad("Missing application header"))?;
        let size = u32::from_be_bytes(*length) as usize;
        if size == 0 || size > HEADER_LIMIT || input.len() as u64 > LIMIT || size > data.len() {
            return Err(bad("Truncated or oversized application component"));
        }
        let (header, payload) = data.split_at(size);
        let mut app: Self = serde_json::from_slice(header).map_err(bad)?;
        if app.version != 1
            || app.platform != platform()
            || serde_json::to_vec(&app).map_err(bad)? != header
        {
            return Err(bad("Noncanonical or incompatible application header"));
        }
        let [lib, item] = &app.catalog;
        private(lib, 0o700)?;
        shape(item)?;
        let (library, name) = qualified(&item.path)?;
        check_name(library)?;
        check_name(name)?;
        if lib.path != library
            || !lib.directory
            || lib.content.is_some()
            || attr(lib, crate::zfs::L400_OBJTYPE_ATTR)? != "*LIB"
            || id(lib)? == id(item)?
        {
            return Err(bad("Invalid application library"));
        }
        let (identity, profiles) = observed_identity(&app.catalog, &[])?;
        if !app.identity.matches_for_save(&identity, revalidate) || profiles != app.profiles {
            return Err(bad("Different application account mappings"));
        }
        // Only the explicit revalidation path may rebind a boot identifier.
        app.identity = identity;
        if item.directory {
            if item.content.is_some()
                || app.members.len() > 1000
                || app
                    .members
                    .windows(2)
                    .any(|pair| pair[0].name >= pair[1].name)
            {
                return Err(bad("Invalid or duplicate source member"));
            }
            let mut remaining = payload;
            let mut total = payload.len();
            for member in &app.members {
                object::validate_object_name(&member.name).map_err(bad)?;
                if member.name != member.name.to_ascii_uppercase()
                    || member.size > 65536
                    || member.size > remaining.len()
                {
                    return Err(bad("Invalid source name or length"));
                }
                for (key, value) in &member.attributes {
                    if !matches!(
                        key.as_str(),
                        "user.l400.srctype"
                            | "user.l400.text"
                            | service::source::records::ATTRIBUTE
                    ) || value.len() > 65536
                    {
                        return Err(bad("Unsupported source member metadata"));
                    }
                    total += key.len() + value.len();
                }
                let (part, rest) = remaining.split_at(member.size);
                if total > 16 * 1024 * 1024
                    || digest(part) != member.sha256
                    || std::str::from_utf8(part).is_err()
                    || part.contains(&0)
                {
                    return Err(bad("Invalid source member content"));
                }
                remaining = rest;
            }
            if !remaining.is_empty() {
                return Err(bad("Trailing application bytes"));
            }
        } else if !app.members.is_empty()
            || item.content.as_deref() != Some(digest(payload).as_str())
        {
            return Err(bad("Application payload mismatch"));
        }
        Ok((app, payload))
    }

    pub(super) fn stage(&self, root: &Path, mut payload: &[u8]) -> io::Result<()> {
        let [lib, item] = &self.catalog;
        let path = root.join(&item.path);
        let original = payload;
        if item.directory {
            fs::DirBuilder::new().mode(0o700).create(&path)?;
            let directory = private_dir(&path)?;
            set_attrs(&directory, item)?;
            for member in &self.members {
                let (part, rest) = payload.split_at(member.size);
                write_file(&path.join(&member.name), 0o600, &member.attributes, part)?;
                payload = rest;
            }
            directory.sync_all()?;
        } else {
            write_file(&path, item.mode, &item.attributes, payload)?;
        }
        // Cross-check every file, member, authority and constructor in the new
        // namespace. Never consult a source library to fill in omitted data.
        let (_, name) = qualified(&item.path)?;
        let readback = capture(root, lib, name)?;
        let header = serde_json::to_vec(self).map_err(bad)?;
        if readback.get(4..4 + header.len()) != Some(header.as_slice())
            || readback.get(4 + header.len()..) != Some(original)
        {
            return Err(bad("Staged application differs from the save"));
        }
        Ok(())
    }
}

/// Runtime service pins must resolve entirely within the saved library.
/// Inspection works on the staged catalog without borrowing an existing
/// provider, granting admission or following external service references.
pub(super) fn verify_bindings(root: &Path, entries: &[CatalogEntry]) -> io::Result<()> {
    use service::{activation::binder::imports::Import, service_program::Construction};
    let mut services = BTreeMap::new();
    let mut directories = Vec::new();
    let mut imports: Vec<Import> = Vec::new();
    for item in entries.iter().skip(1) {
        let kind = attr(item, crate::zfs::L400_OBJTYPE_ATTR)?;
        let attribute = attr(item, object::L400_OBJATTR_ATTR)?;
        if (kind, attribute) == ("*CMD", service::user_command::ATTRIBUTE) {
            service::user_command::verify_binding(&root.join(&item.path))?;
            continue;
        }
        if !matches!(
            (kind, attribute),
            ("*SRVPGM", _) | ("*FILE", "BNDDIR") | ("*PGM", "RSPGM3")
        ) {
            continue;
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(&item.path))?;
        let data =
            crate::persistence::read_bounded(file, crate::compiler::MAX_NATIVE_MODULE as u64)?;
        let hash = digest(&data);
        if item.content.as_ref() != Some(&hash) {
            return Err(bad("Service changed during inspection"));
        }
        match kind {
            "*FILE" => directories.push(service::binding_directory::Manifest::decode(&data)?),
            "*PGM" => imports.push(
                service::own_services::Program::decode(&data)
                    .map_err(bad)?
                    .root,
            ),
            _ => {
                let construction = Construction::decode(attribute, &data)?;
                let (resource, descriptor) = match construction {
                    Construction::Resource(entry) => {
                        imports.extend(entry.profile.imports);
                        (true, entry.descriptor)
                    }
                    other => (false, other.package()?.descriptor().clone()),
                };
                let identity = attr(item, object::L400_ID_ATTR)?;
                let contract = crate::compiler::service::contract_digest(&descriptor)?;
                services.insert(
                    item.path.as_str(),
                    (identity, hash, resource, descriptor, contract),
                );
            }
        }
    }
    for directory in directories {
        for e in directory.entries {
            let Some((id, hash, false, _, contract)) = services.get(e.reference.as_str()) else {
                return Err(bad("Missing pinned binding directory service"));
            };
            if e.object_id != *id || e.artifact_sha256 != *hash || e.contract_sha256 != *contract {
                return Err(bad("Changed binding directory service"));
            }
        }
    }
    for import in imports {
        let Some((id, hash, true, descriptor, _)) = services.get(import.service.as_str()) else {
            return Err(bad("Missing resource service"));
        };
        if import.object_id != *id
            || import.artifact_sha256 != *hash
            || !descriptor.exports.contains(&import.export)
        {
            return Err(bad("Resource import identity, bytes or signature differ"));
        }
    }
    Ok(())
}
