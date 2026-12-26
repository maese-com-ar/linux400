//! An application command is a private, declarative binding. It cannot
//! supply a shell, grant authority or redirect CALL to another library.
use super::{Request, Response, Session, call, catalog, command_catalog, filesystem, invalid};
use crate::{auth::L400Authority, cl, cmd, object, persistence};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
use xattr::FileExt;

const UNAVAILABLE: &str =
    "Application command or program unavailable. Check identity and authority.";
pub(super) const ATTRIBUTE: &str = "CMDPGM";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    version: u8,
    program: String,
    object_id: String,
}

pub(super) struct Entry {
    pub(super) program: String,
    pub(super) program_id: String,
    pub(super) command_id: String,
    pub(super) text: String,
}

fn canonical_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn qualified(spec: &str) -> io::Result<(&str, &str)> {
    cmd::application_command(spec)
        .ok_or_else(|| invalid("Specify a persistent application library and name as LIB/NAME"))
}

fn decode(path: &Path) -> io::Result<Entry> {
    let input = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let before = input.metadata()?;
    let attribute = |key| -> io::Result<String> {
        String::from_utf8(input.get_xattr(key)?.ok_or_else(|| invalid(UNAVAILABLE))?)
            .map_err(invalid)
    };
    if !before.is_file()
        || before.nlink() != 1
        || before.uid() != unsafe { libc::geteuid() }
        || before.mode() & 0o7777 != 0o600
        || before.len() > 1024
        || attribute(crate::zfs::L400_OBJTYPE_ATTR)? != "*CMD"
        || attribute(object::L400_OBJATTR_ATTR)? != ATTRIBUTE
        || attribute(object::L400_SIZE_ATTR)? != before.len().to_string()
    {
        return Err(invalid(UNAVAILABLE));
    }
    let command_id = attribute(object::L400_ID_ATTR)?;
    let text = attribute(object::L400_TEXT_ATTR)?;
    let bytes = persistence::read_bounded(&input, 1024)?;
    let binding: Binding = serde_json::from_slice(&bytes).map_err(invalid)?;
    let (library, _) = qualified(&binding.program)?;
    let stamp = |m: &fs::Metadata| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec(), m.len());
    if binding.version != 1
        || !canonical_id(&binding.object_id)
        || !canonical_id(&command_id)
        || text.chars().count() > 256
        || text.chars().any(char::is_control)
        || path
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            != Some(library)
        || serde_json::to_vec(&binding)? != bytes
        || stamp(&before) != stamp(&fs::symlink_metadata(path)?)
    {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(Entry {
        program: binding.program,
        program_id: binding.object_id,
        command_id,
        text,
    })
}

fn native_id(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || xattr::get(path, crate::zfs::L400_OBJTYPE_ATTR)?.as_deref() != Some(b"*PGM")
        || !matches!(
            xattr::get(path, object::L400_OBJATTR_ATTR)?.as_deref(),
            Some(b"CL" | b"C" | b"CBL" | b"RPGLE")
        )
    {
        return Err(invalid(UNAVAILABLE));
    }
    let id = filesystem::object_id(path)?;
    if !canonical_id(&id) {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(id)
}

pub(super) fn verify(path: &Path) -> io::Result<()> {
    decode(path).map(|_| ())
}

/// On restore, compare only siblings from the staged library. No invocation
/// or lookup through the operator's library list is allowed during inspection.
pub(super) fn verify_binding(path: &Path) -> io::Result<()> {
    let entry = decode(path)?;
    let (_, name) = qualified(&entry.program)?;
    if native_id(&path.with_file_name(name))? != entry.program_id {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(())
}

pub(super) fn lookup(session: &Session, spec: &str) -> io::Result<Entry> {
    let (library, name) = qualified(spec)?;
    let root = &session.context.root;
    let identity = &session.context.identity;
    let lookup = || -> io::Result<Entry> {
        catalog::library_authority(library, L400Authority::Use).map_err(invalid)?;
        let dir = root.join(library);
        if !dir.symlink_metadata()?.is_dir() {
            return Err(invalid(UNAVAILABLE));
        }
        let path = dir.join(name);
        if !path.symlink_metadata()?.is_file() {
            return Err(invalid(UNAVAILABLE));
        }
        command_catalog::allowed(identity, &path)?;
        let entry = decode(&path)?;
        let target = root.join(&entry.program);
        if native_id(&target)? != entry.program_id {
            return Err(invalid(UNAVAILABLE));
        }
        command_catalog::allowed(identity, &target)?;
        Ok(entry)
    };
    lookup().map_err(|_| invalid(UNAVAILABLE))
}

pub(super) fn describe(
    session: &Session,
    request: &Request,
    library: &str,
    pattern: &str,
    authority: &str,
    status: &str,
) -> io::Result<Response> {
    qualified(&format!("{library}/NAME"))?;
    let listing = request.command.eq_ignore_ascii_case("WRKCMD");
    let selector = if listing && pattern == "*ALL" {
        "*"
    } else {
        pattern
    };
    let prefix = listing && selector.ends_with('*');
    let key = if prefix {
        &selector[..selector.len() - 1]
    } else {
        selector
    };
    if !(prefix && key.is_empty()) {
        qualified(&format!("{library}/{key}"))?;
    }
    catalog::library_authority(library, L400Authority::Use).map_err(|_| invalid(UNAVAILABLE))?;
    let dir = session.context.root.join(library);
    if !dir.symlink_metadata()?.is_dir() {
        return Err(invalid(UNAVAILABLE));
    }
    let mut names = Vec::new();
    if !prefix {
        names.push(key.to_owned());
    } else {
        for (i, child) in fs::read_dir(&dir)?.enumerate() {
            if i >= 4096 {
                return Err(invalid(
                    "Select an exact application command in this library",
                ));
            }
            let child = child?;
            if child.file_type()?.is_file()
                && let Some(name) = child.file_name().to_str()
                && name.starts_with(key)
                && name.len() <= 10
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
    }
    let mut rows = Vec::new();
    if matches!(authority, "*ALL" | "*USE") && matches!(status, "*ALL" | "L2" | "PARTIAL") {
        for name in names {
            let spec = format!("{library}/{name}");
            let entry = match lookup(session, &spec) {
                Ok(entry) => entry,
                Err(_) if listing => continue,
                Err(error) => return Err(error),
            };
            if rows.len() == 256 {
                return Err(invalid("Narrow the application command prefix"));
            }
            rows.push(
                [
                    library.into(),
                    name,
                    entry.command_id,
                    "1".into(),
                    "L2".into(),
                    "partial".into(),
                    "*USE".into(),
                    format!("{}  PGM({})", entry.text, entry.program),
                ]
                .into_iter()
                .map(Some)
                .collect(),
            );
        }
    }
    command_catalog::output(
        request,
        rows,
        Some(cmd::APPLICATION_COMMAND),
        Some(format!("{library}/{key}")),
    )
}

pub(super) fn create(session: &Session, request: &Request) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, "CRTCMD")?;
    command_catalog::authorize_compiled(session, "CALL")?;
    cl::validate_arguments(&request.arguments).map_err(invalid)?;
    for arg in &request.arguments {
        if cl::named_argument(arg).map_err(invalid)?.is_none() {
            return Err(invalid("Use CMD, PGM and optional TEXT"));
        }
    }
    let fields = cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    if fields
        .keys()
        .any(|k| !matches!(k.as_str(), "CMD" | "PGM" | "TEXT"))
    {
        return Err(invalid("Unsupported CRTCMD keyword"));
    }
    let spec = fields
        .get("CMD")
        .ok_or_else(|| invalid("CMD is required"))?
        .to_ascii_uppercase();
    let program = fields
        .get("PGM")
        .ok_or_else(|| invalid("PGM is required"))?
        .to_ascii_uppercase();
    let (library, name) = qualified(&spec)?;
    let text = fields
        .get("TEXT")
        .map_or("Application command", String::as_str);
    if qualified(&program)?.0 != library || spec == program {
        return Err(invalid("Use a distinct native program in the same library"));
    }
    if text.trim().is_empty() || text.chars().count() > 256 || text.chars().any(char::is_control) {
        return Err(invalid("Supply 1 to 256 printable characters in TEXT"));
    }
    let root = &session.context.root;
    let path = root.join(&spec);
    if !root.join(library).symlink_metadata()?.is_dir() {
        return Err(invalid(UNAVAILABLE));
    }
    catalog::library_authority(library, L400Authority::Change).map_err(|_| invalid(UNAVAILABLE))?;
    if let Some(job) = &session.database
        && job.contains_file(library, name).map_err(io::Error::other)?
    {
        return Err(invalid("Command name occupied"));
    }
    let object_id = native_id(&root.join(&program)).map_err(|_| invalid(UNAVAILABLE))?;
    call::admit_application(root, &program, &object_id).map_err(|_| invalid(UNAVAILABLE))?;
    let payload = serde_json::to_vec(&Binding {
        version: 1,
        program,
        object_id,
    })?;
    filesystem::create_catalog_payload(root, &path, "*CMD", ATTRIBUTE, text, &payload, "CRTCMD")?;
    Ok(Response::status(
        "CPF0000",
        format!("Command {spec} created"),
    ))
}

/// Accept only the CALL character parameter list. Parse the joined form as
/// well so an argument cannot smuggle a second keyword over a framed client.
pub(super) fn invocation(
    session: &Session,
    name: &str,
    args: &[String],
) -> io::Result<(Vec<String>, String)> {
    let mut arguments = Vec::new();
    let entry = lookup(session, name)?;
    arguments.push(cl::encode_field("PGM", &entry.program));
    if !args.is_empty() {
        let tokens = cl::tokenize(&args.join(" ")).map_err(invalid)?;
        if tokens.len() != 1
            || !cl::named_argument(&tokens[0])
                .map_err(invalid)?
                .is_some_and(|(key, _)| key == "PARM")
        {
            return Err(invalid("Application commands accept only PARM(value ...)"));
        }
        arguments.extend(tokens);
    }
    Ok((arguments, entry.program_id))
}
