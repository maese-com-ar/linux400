//! Online typed save files. The service owns the root lease for its entire
//! lifetime. An exclusive catalog guard fences changes from other jobs while
//! a save is captured or a missing area is restored. No caller paths or SQL
//! connection strings enter this interface.
use super::{
    Summary, absent, bad, capture_locked, files, private_dir, qualified, restore_locked, same_dir,
};
use crate::{
    auth::{L400Authority, check_authority_for_identity},
    service::{Request, Response, ResultTable, Session, command_catalog},
};
use std::{
    fs::{self, File},
    io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::RwLockWriteGuard,
};

const USAGE: &str =
    "Use F4. Supply a save name and select a permanent object or a PostgreSQL data library.";
const DENIED: &str =
    "Use the interactive service owner with *ALL on QSYS, the command and the selected objects.";
const CHECK: &str = "Check the save name, SHA256, library identity, authorities and target absence. Review effects before retrying.";

pub(in crate::service) fn handles(command: &str) -> bool {
    matches!(
        command,
        "SAVOBJ" | "DSPSAVF" | "RSTOBJ" | "SAVLIB" | "RSTLIB"
    )
}

#[derive(Debug, PartialEq)]
struct Selection {
    save: String,
    target: Option<String>,
    kind: &'static str,
    revalidate: bool,
    sha256: Option<String>,
}

fn parse(command: &str, args: &[String]) -> io::Result<Selection> {
    let mut fields = std::collections::BTreeMap::new();
    for arg in args {
        let (key, raw) = crate::cl::named_argument(arg)
            .ok()
            .flatten()
            .ok_or_else(|| bad(USAGE))?;
        let value = crate::cl::decode_value(&raw).to_ascii_uppercase();
        if value.is_empty() || fields.insert(key, value).is_some() {
            return Err(bad(USAGE));
        }
    }
    let save = fields.remove("SAVF").ok_or_else(|| bad(USAGE))?;
    if save.len() > 10
        || !save.as_bytes()[0].is_ascii_uppercase()
        || !save
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(bad(
            "SAVF requires one local name, 1 to 10 letters or digits starting with a letter.",
        ));
    }
    let (target, kind) = match command {
        "DSPSAVF" => (None, ""),
        "SAVLIB" | "RSTLIB" => {
            let lib = fields.remove("LIB").ok_or_else(|| bad(USAGE))?;
            crate::object::validate_object_name(&lib).map_err(|_| bad(USAGE))?;
            if lib.len() > 10 || matches!(lib.as_str(), "QSYS" | "QUSRSYS" | "QTEMP") {
                return Err(bad(USAGE));
            }
            (Some(lib), "*LIB")
        }
        "SAVOBJ" | "RSTOBJ" => {
            let object = fields.remove("OBJ").ok_or_else(|| bad(USAGE))?;
            let (lib, name) = qualified(&object).map_err(|_| bad(USAGE))?;
            if matches!(lib, "QSYS" | "QUSRSYS") || lib.len() > 10 || name.len() > 10 {
                return Err(bad(USAGE));
            }
            let kind = match fields.remove("OBJTYPE").as_deref() {
                Some("*DTAARA") => "*DTAARA",
                Some("*FILE") => "*FILE",
                _ => return Err(bad(USAGE)),
            };
            (Some(object), kind)
        }
        _ => return Err(bad(USAGE)),
    };
    let saving = matches!(command, "SAVOBJ" | "SAVLIB");
    let revalidate = match fields.remove("IDENTITY").as_deref() {
        None => false,
        Some("*SAMEBOOT") if !saving => false,
        Some("*REVALIDATE") if !saving => true,
        _ => return Err(bad(USAGE)),
    };
    let sha256 = if saving {
        None
    } else {
        let hash = fields
            .remove("SHA256")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad(
                "Supply the saved 64-digit SHA256 from a trusted record.",
            ));
        }
        Some(hash)
    };
    if matches!(command, "RSTOBJ" | "RSTLIB") && fields.remove("CONFIRM").as_deref() != Some("*YES")
    {
        return Err(bad(
            "Check DSPSAVF before using CONFIRM(*YES) for a missing object.",
        ));
    }
    if !handles(command) || !fields.is_empty() {
        return Err(bad(USAGE));
    }
    Ok(Selection {
        save,
        target,
        kind,
        revalidate,
        sha256,
    })
}

fn require_all(session: &Session, path: &Path) -> io::Result<()> {
    if check_authority_for_identity(path, &session.context.identity, L400Authority::All)
        .map_err(|_| bad(DENIED))?
    {
        Ok(())
    } else {
        Err(bad(DENIED))
    }
}

fn authorize(session: &Session, command: &str) -> io::Result<()> {
    session.writer_live()?;
    command_catalog::authorize_compiled(session, command)?;
    if session.control.is_some()
        || session.call_depth != 0
        || session.peer.uid != unsafe { libc::geteuid() }
    {
        return Err(bad(DENIED));
    }
    let system = session.context.root.join("QSYS");
    require_all(session, &system)?;
    require_all(session, &system.join(command))
}

fn repository(root: &Path, create: bool) -> io::Result<(PathBuf, File)> {
    let path = root.join(".save-files");
    if create {
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => private_dir(root)?.sync_all()?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let handle = private_dir(&path)?;
    Ok((path, handle))
}

pub(super) struct Receipt {
    pub object: String,
    pub kind: &'static str,
    pub description: String,
    pub sha256: String,
}

impl From<Summary> for Receipt {
    fn from(info: Summary) -> Self {
        Self {
            object: info.area,
            kind: "*DTAARA",
            description: info.data_type,
            sha256: info.sha256,
        }
    }
}

fn process(
    session: &Session,
    command: &str,
    selected: &Selection,
    _exclusive: &RwLockWriteGuard<'_, ()>,
) -> io::Result<Receipt> {
    let root = &session.context.root;
    let rootfd = private_dir(root)?;
    crate::service::require_component_catalog_ready(root)?;
    let saving = selected.sha256.is_none();
    if let Some(target) = &selected.target {
        let (lib, name) = target.split_once('/').unwrap_or((target, ""));
        let library = root.join(lib);
        private_dir(&library)?;
        require_all(session, &library)?;
        if selected.kind == "*DTAARA" {
            if let Some(db) = session.database.as_ref()
                && db.contains_file(lib, name).map_err(bad)?
            {
                return Err(bad(CHECK));
            }
            if saving {
                require_all(session, &root.join(target))?;
            } else {
                absent(&root.join(target))?;
            }
        }
    }
    let (dir, pinned) = repository(root, saving)?;
    let path = dir.join(format!("{}.savf", selected.save));
    let recheck = || {
        same_dir(&rootfd, root)?;
        same_dir(&pinned, &dir)?;
        authorize(session, command)?;
        crate::service::require_component_catalog_ready(root)?;
        if crate::cancellation::requested() {
            return Err(bad("Service is stopping."));
        }
        Ok(())
    };
    recheck()?;
    let Some(pin) = &selected.sha256 else {
        absent(&path)?;
        let target = selected.target.as_ref().ok_or_else(|| bad(USAGE))?;
        return match selected.kind {
            "*DTAARA" => capture_locked(root, target, &path).map(Receipt::from),
            "*FILE" => {
                let (lib, name) = qualified(target)?;
                files::capture(session, lib, Some(name), &path, recheck)
            }
            "*LIB" => files::capture(session, target, None, &path, recheck),
            _ => Err(bad(USAGE)),
        };
    };
    let bytes = super::read_verified(&path, pin, files::MAX_SIZE)?;
    if bytes.starts_with(files::MAGIC) {
        let package = files::Save::decode(&bytes, selected.revalidate)?;
        let receipt = package.receipt(pin.clone());
        if let Some(target) = &selected.target {
            if *target != receipt.object || selected.kind != receipt.kind {
                return Err(bad(CHECK));
            }
            package.restore(session, selected.revalidate, recheck)?;
        }
        Ok(receipt)
    } else {
        let package = super::decode(&bytes, selected.revalidate)?;
        if let Some(target) = &selected.target {
            if *target != package.area || selected.kind != "*DTAARA" {
                return Err(bad(CHECK));
            }
            restore_locked(root, package, pin.clone(), false, |_| recheck()).map(Receipt::from)
        } else {
            super::summary(&package, pin.clone()).map(Receipt::from)
        }
    }
}

pub(in crate::service) fn execute(
    session: &Session,
    command: &str,
    request: &Request,
    exclusive: &RwLockWriteGuard<'_, ()>,
) -> io::Result<Response> {
    authorize(session, command)?;
    let selected = parse(command, &request.arguments)?;
    let info = process(session, command, &selected, exclusive).map_err(|_| bad(CHECK))?;
    let operation = match command {
        "SAVOBJ" | "SAVLIB" => "Saved",
        "RSTOBJ" | "RSTLIB" => "Restored",
        _ => "Verified",
    };
    let message = format!(
        "{operation} {} {} ({})  SAVF({})\nSHA256 {}",
        info.object, info.kind, info.description, selected.save, info.sha256
    );
    let mut response = Response::status("CPF0000", message);
    if request.structured {
        response.tables.push(ResultTable {
            columns: ["SAVF", "OBJECT", "TYPE", "DATA_TYPE", "SHA256"]
                .map(String::from)
                .into(),
            rows: vec![
                [
                    selected.save,
                    info.object,
                    info.kind.into(),
                    info.description,
                    info.sha256,
                ]
                .map(Some)
                .into(),
            ],
        });
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fields(input: &str) -> Vec<String> {
        input.split_whitespace().map(str::to_string).collect()
    }
    #[test]
    fn exact_local_selection_never_accepts_paths_or_other_targets() {
        let good = "SAVF(MON1) OBJ(A/B) OBJTYPE(*DTAARA)";
        assert_eq!(
            parse("SAVOBJ", &fields(good)).unwrap().target.as_deref(),
            Some("A/B")
        );
        for (field, bad_value) in [
            ("MON1", "../x"),
            ("MON1", "A/B"),
            ("MON1", "*ALL"),
            ("MON1", "ABCDEFGHIJK"),
            ("A/B", "QTEMP/X"),
            ("A/B", "QSYS/X"),
            ("A/B", "A/../B"),
            ("*DTAARA", "*PGM"),
        ] {
            assert!(parse("SAVOBJ", &fields(&good.replace(field, bad_value))).is_err());
        }
        for extra in ["CONFIRM(*YES)", "SAVF(MON1)", "TOFILE(A)", "SHA256(1)"] {
            assert!(parse("SAVOBJ", &fields(&format!("{good} {extra}"))).is_err());
        }
        let pin = "B".repeat(64);
        assert!(parse("RSTOBJ", &fields(&format!("{good} SHA256({pin})"))).is_err());
        assert!(parse("RSTOBJ", &fields(&format!("{good} CONFIRM(*YES)"))).is_err());
        assert_eq!(
            parse(
                "RSTOBJ",
                &fields(&format!("{good} SHA256({pin}) CONFIRM(*YES)"))
            )
            .unwrap()
            .sha256,
            Some(pin.to_ascii_lowercase())
        );
        assert!(parse("DSPSAVF", &fields(&format!("SAVF(MON1) SHA256({pin})"))).is_ok());
        assert!(parse("DSPSAVF", &fields(&format!("{good} SHA256({pin})"))).is_err());
    }

    #[test]
    fn require_explicit_library_scope_and_identity_policy() {
        let good = "SAVF(WEEK1) LIB(SQLOBJ)";
        let selection = parse("SAVLIB", &fields(good)).unwrap();
        assert_eq!(selection.kind, "*LIB");
        assert_eq!(selection.target.as_deref(), Some("SQLOBJ"));
        assert!(parse("SAVLIB", &fields("LIB(QTEMP) SAVF(WEEK1)")).is_err());
        assert!(parse("SAVLIB", &fields("LIB(A/B) SAVF(WEEK1)")).is_err());
        assert!(parse("SAVLIB", &fields(&format!("{good} IDENTITY(*REVALIDATE)"))).is_err());
        assert!(parse("SAVOBJ", &fields(good)).is_err());
        assert!(parse("SAVOBJ", &fields("OBJ(A/F) OBJTYPE(*FILE) SAVF(WEEK1)")).is_ok());
        let hash = "a".repeat(64);
        let restore = format!("{good} SHA256({hash}) CONFIRM(*YES)");
        assert!(!parse("RSTLIB", &fields(&restore)).unwrap().revalidate);
        assert!(
            parse(
                "RSTLIB",
                &fields(&format!("{restore} IDENTITY(*REVALIDATE)"))
            )
            .unwrap()
            .revalidate
        );
        assert!(parse("RSTLIB", &fields(&format!("{restore} IDENTITY(*ANY)"))).is_err());
        assert!(parse("RSTLIB", &fields(&restore.replace("CONFIRM(*YES)", ""))).is_err());
    }

    #[test]
    fn refuse_existing_insecure_or_aliased_save_directory() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join(".save-files")).unwrap();
        assert!(repository(root.path(), true).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        fs::remove_file(root.path().join(".save-files")).unwrap();
        assert!(repository(root.path(), false).is_err());
        fs::create_dir(root.path().join(".save-files")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            root.path().join(".save-files"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        assert!(repository(root.path(), true).is_err());
    }
}
