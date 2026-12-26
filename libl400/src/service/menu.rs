//! Menu objects contain navigation data only. The terminal never executes a
//! command during sign-on. Every selection is checked in the caller's job.
use super::{
    Request, Response, ResultTable, Session, catalog, command_catalog, filesystem, invalid,
};
use crate::menu::{Definition, qualified};
use crate::{
    auth::{self, L400Authority},
    cl, object, persistence,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use xattr::FileExt;

const LIMIT: u64 = 16 * 1024;
const UNAVAILABLE: &str = "Menu unavailable or authority insufficient. Review the selected *MENU.";
type Fields = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preference {
    version: u8,
    profile: String,
    uid: u32,
    menu: String,
    object_id: String,
}

struct Menu {
    name: String,
    id: String,
    definition: Definition,
}

fn fields(request: &Request, allowed: &[&str]) -> io::Result<Fields> {
    let mut fields = Fields::new();
    for (index, arg) in request.arguments.iter().enumerate() {
        let (key, raw) = match cl::named_argument(arg).map_err(invalid)? {
            Some(pair) => pair,
            None if index == 0 && allowed.contains(&"MENU") => ("MENU".into(), arg.clone()),
            _ => return Err(invalid("Use named menu arguments")),
        };
        if !allowed.contains(&key.as_str()) || fields.insert(key, cl::decode_value(&raw)).is_some()
        {
            return Err(invalid("Unsupported or duplicate menu parameter"));
        }
    }
    Ok(fields)
}

fn required<'a>(fields: &'a Fields, key: &str) -> io::Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}

fn private_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o7777 != 0o600
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.len() > LIMIT
    {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(file)
}

fn decode(path: &Path) -> io::Result<Menu> {
    let file = private_file(path)?;
    if file.get_xattr(crate::zfs::L400_OBJTYPE_ATTR)?.as_deref() != Some(b"*MENU")
        || file.get_xattr(object::L400_OBJATTR_ATTR)?.as_deref() != Some(b"MENU")
    {
        return Err(invalid(UNAVAILABLE));
    }
    let id = file
        .get_xattr(object::L400_ID_ATTR)?
        .ok_or_else(|| invalid(UNAVAILABLE))?;
    if id.len() != 32 || !id.iter().all(u8::is_ascii_hexdigit) {
        return Err(invalid(UNAVAILABLE));
    }
    let before = file.metadata()?;
    let data = persistence::read_bounded(&file, LIMIT)?;
    let definition: Definition = serde_json::from_slice(&data).map_err(|_| invalid(UNAVAILABLE))?;
    definition.validate()?;
    let current = fs::symlink_metadata(path)?;
    let check = |m: &fs::Metadata| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec(), m.len());
    if check(&before) != check(&current) || serde_json::to_vec(&definition)? != data {
        return Err(invalid(UNAVAILABLE));
    }
    let library = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid(UNAVAILABLE))?;
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid(UNAVAILABLE))?;
    Ok(Menu {
        name: format!("{library}/{name}"),
        id: String::from_utf8(id).map_err(invalid)?,
        definition,
    })
}

pub(super) fn verify(path: &Path) -> io::Result<()> {
    decode(path).map(|_| ())
}

fn lookup(session: &Session, spec: &str) -> io::Result<Menu> {
    if crate::cmd::builtin_menu(spec) {
        return Ok(Menu {
            name: spec.into(),
            id: String::new(),
            definition: Definition {
                version: 1,
                title: String::new(),
                options: vec![],
            },
        });
    }
    if spec.contains('/') {
        qualified(spec)?;
    }
    let path = object::resolve_typed_object_path(&session.context.root, spec, None, "*MENU")
        .map_err(|_| invalid(UNAVAILABLE))?;
    let library = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|v| v.to_str())
        .ok_or_else(|| invalid(UNAVAILABLE))?;
    catalog::library_authority(library, L400Authority::Use).map_err(|_| invalid(UNAVAILABLE))?;
    if !auth::check_authority_for_identity(&path, &session.context.identity, L400Authority::Use)
        .map_err(invalid)?
    {
        return Err(invalid(UNAVAILABLE));
    }
    decode(&path)
}

fn preference_path(root: &Path, uid: u32) -> PathBuf {
    root.join(format!(".initial-menu-{uid}.json"))
}

fn initial(session: &Session) -> io::Result<Option<Menu>> {
    let identity = &session.context.identity;
    let path = preference_path(&session.context.root, identity.uid);
    let file = match private_file(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let bytes = persistence::read_bounded(file, LIMIT)?;
    let data: Preference = serde_json::from_slice(&bytes).map_err(|_| invalid(UNAVAILABLE))?;
    if data.version != 1
        || data.profile != identity.profile
        || data.uid != identity.uid
        || serde_json::to_vec(&data)? != bytes
    {
        return Err(invalid(UNAVAILABLE));
    }
    if data.menu == "MAIN" && data.object_id.is_empty() {
        return Ok(None);
    }
    let menu = lookup(session, &data.menu)?;
    if menu.id != data.object_id || menu.name != data.menu {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(Some(menu))
}

pub(super) fn session_table(session: &Session) -> Option<ResultTable> {
    let value = match initial(session) {
        Ok(None) => return None,
        Ok(Some(_)) => "*INL",
        Err(_) => "*UNAVAILABLE",
    };
    Some(ResultTable {
        columns: vec!["INITIAL_MENU".into()],
        rows: vec![vec![Some(value.into())]],
    })
}

fn change_initial(session: &Session, request: &Request) -> io::Result<Response> {
    let args = fields(request, &["USRPRF", "UID", "INLMNU", "CONFIRM"])?;
    if session.call_depth != 0
        || session.control.is_some()
        || session.interactive_log.is_none()
        || !required(&args, "CONFIRM")?.eq_ignore_ascii_case("*YES")
    {
        return Err(invalid("Use an interactive profile and CONFIRM(*YES)"));
    }
    let user = required(&args, "USRPRF")?.to_ascii_uppercase();
    let own = &session.context.identity;
    let (uid, profile) = if user == "*CURRENT" || user == own.profile {
        (own.uid, own.profile.clone())
    } else {
        if !super::operations::admin(session)
            || !auth::check_authority_for_identity(
                &session.context.root.join("QSYS/CHGUSRPRF"),
                own,
                L400Authority::All,
            )
            .map_err(invalid)?
        {
            return Err(invalid(
                "Changing another initial menu requires profile administration",
            ));
        }
        let (uid, gid) =
            crate::identity::named_account(&user)?.ok_or_else(|| invalid("Unknown operator"))?;
        let identity = crate::identity::account_identity(uid, gid)?;
        if identity.profile != user || !(1000..=59999).contains(&uid) {
            return Err(invalid("Select an enrolled operator"));
        }
        super::operations::profiles::admit(&session.context.root, uid)?;
        (uid, identity.profile)
    };
    if required(&args, "UID")? != uid.to_string() {
        return Err(invalid("Verify the selected profile UID"));
    }
    let menu = lookup(session, &required(&args, "INLMNU")?.to_ascii_uppercase())?;
    let path = preference_path(&session.context.root, uid);
    if let Err(error) = private_file(&path)
        && error.kind() != io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let preference = Preference {
        version: 1,
        profile,
        uid,
        menu: menu.name,
        object_id: menu.id,
    };
    persistence::atomic_write(&path, &serde_json::to_vec(&preference)?, 0o600)?;
    Ok(Response::status(
        "CPF0000",
        format!(
            "Initial menu {} for {} saved",
            preference.menu, preference.profile
        ),
    ))
}

fn create(session: &Session, request: &Request) -> io::Result<Response> {
    let args = fields(request, &["MENU", "TEXT", "OPTIONS"])?;
    let spec = required(&args, "MENU")?.to_ascii_uppercase();
    let (library, name) = qualified(&spec)?;
    catalog::library_authority(library, L400Authority::Change).map_err(|_| invalid(UNAVAILABLE))?;
    if let Some(job) = &session.database
        && job.contains_file(library, name).map_err(io::Error::other)?
    {
        return Err(invalid("Menu name occupied by a database file"));
    }
    let path = object::resolve_library_path(&session.context.root, library)
        .map_err(invalid)?
        .join(name);
    if object::existing_type(&path).map_err(invalid)?.is_some() {
        return Err(invalid("Menu name occupied"));
    }
    let options = serde_json::from_str(required(&args, "OPTIONS")?).map_err(|_| {
        invalid("OPTIONS requires a JSON array of number, label and command entries")
    })?;
    let definition = Definition {
        version: 1,
        title: required(&args, "TEXT")?.into(),
        options,
    };
    definition.validate()?;
    let bytes = serde_json::to_vec(&definition)?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid("Menu definition too large"));
    }
    filesystem::create_catalog_payload(
        &session.context.root,
        &path,
        "*MENU",
        "MENU",
        &definition.title,
        &bytes,
        "CRTMNU",
    )?;
    Ok(Response::status("CPF0000", format!("Menu {spec} created")))
}

pub(super) fn command(session: &Session, command: &str, request: &Request) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, command)?;
    match command {
        "CRTMNU" => return create(session, request),
        "CHGUSRPRF" => return change_initial(session, request),
        "DSPMNU" | "GO" => {}
        _ => return Err(invalid("Unsupported menu operation")),
    }
    let args = fields(request, &["MENU", "OBJID"])?;
    let spec = required(&args, "MENU")?.to_ascii_uppercase();
    let menu = if spec == "*INL" {
        match initial(session)? {
            Some(menu) => menu,
            None => lookup(session, "MAIN")?,
        }
    } else {
        lookup(session, &spec)?
    };
    if args
        .get("OBJID")
        .is_some_and(|expected| expected != &menu.id)
    {
        return Err(invalid("Menu identity changed. Open the menu again."));
    }
    let mut table = ResultTable {
        columns: ["MENU", "OBJID", "TITLE", "OPTION", "LABEL", "COMMAND"]
            .map(str::to_string)
            .to_vec(),
        rows: vec![],
    };
    let base = [Some(menu.name), Some(menu.id), Some(menu.definition.title)];
    if menu.definition.options.is_empty() {
        table.rows.push([base.clone(), [None, None, None]].concat());
    }
    for item in menu.definition.options {
        table.rows.push(
            [
                base.clone(),
                [
                    Some(item.number.to_string()),
                    Some(item.label),
                    Some(item.command),
                ],
            ]
            .concat(),
        );
    }
    Ok(Response {
        tables: if request.structured {
            vec![table.clone()]
        } else {
            vec![]
        },
        ..Response::status("CPF0000", table.display())
    })
}
