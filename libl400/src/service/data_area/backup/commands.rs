//! Online typed save files. The service owns the root lease for its entire
//! lifetime. An exclusive catalog guard fences changes from other jobs while
//! a save is captured or a missing area is restored. No caller paths or SQL
//! connection strings enter this interface.
use super::{
    Summary, absent, bad, capture_locked, private_dir, qualified, restore_locked, same_dir, verify,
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

const USAGE: &str = "Use F4. Supply a local save name, a permanent LIB/AREA and OBJTYPE(*DTAARA).";
const DENIED: &str =
    "Use the interactive service owner with *ALL on QSYS, the command and the selected objects.";
const CHECK: &str = "Check the save name, SHA256, library identity, authorities and target absence. Review effects before retrying.";

pub(in crate::service) fn handles(command: &str) -> bool {
    matches!(command, "SAVOBJ" | "DSPSAVF" | "RSTOBJ")
}

#[derive(Debug, PartialEq)]
struct Selection {
    save: String,
    area: Option<String>,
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
    let area = if command == "DSPSAVF" {
        None
    } else {
        let area = fields.remove("OBJ").ok_or_else(|| bad(USAGE))?;
        let (lib, name) = qualified(&area).map_err(|_| bad(USAGE))?;
        if matches!(lib, "QSYS" | "QUSRSYS")
            || lib.len() > 10
            || name.len() > 10
            || fields.remove("OBJTYPE").as_deref() != Some("*DTAARA")
        {
            return Err(bad(USAGE));
        }
        Some(area)
    };
    let sha256 = if command == "SAVOBJ" {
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
    if command == "RSTOBJ" && fields.remove("CONFIRM").as_deref() != Some("*YES") {
        return Err(bad(
            "Check DSPSAVF before using CONFIRM(*YES) for a missing object.",
        ));
    }
    if !handles(command) || !fields.is_empty() {
        return Err(bad(USAGE));
    }
    Ok(Selection { save, area, sha256 })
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

fn process(
    session: &Session,
    command: &str,
    selected: &Selection,
    _exclusive: &RwLockWriteGuard<'_, ()>,
) -> io::Result<Summary> {
    let root = &session.context.root;
    let rootfd = private_dir(root)?;
    crate::service::require_component_catalog_ready(root)?;
    if let Some(area) = &selected.area {
        let (lib, name) = qualified(area)?;
        let library = root.join(lib);
        private_dir(&library)?;
        require_all(session, &library)?;
        if let Some(db) = session.database.as_ref()
            && db.contains_file(lib, name).map_err(bad)?
        {
            return Err(bad(CHECK));
        }
        if command == "SAVOBJ" {
            require_all(session, &root.join(area))?;
        } else {
            absent(&root.join(area))?;
        }
    }
    let (dir, pinned) = repository(root, command == "SAVOBJ")?;
    let path = dir.join(format!("{}.savf", selected.save));
    let recheck = || {
        same_dir(&rootfd, root)?;
        same_dir(&pinned, &dir)?;
        authorize(session, command)?;
        if crate::cancellation::requested() {
            return Err(bad("Service is stopping."));
        }
        Ok(())
    };
    recheck()?;
    match (&selected.area, &selected.sha256) {
        (Some(area), None) => capture_locked(root, area, &path),
        (None, Some(pin)) => verify(&path, pin),
        (Some(area), Some(pin)) => {
            let (package, hash) = super::load(&path, pin)?;
            if package.area != *area {
                return Err(bad(CHECK));
            }
            restore_locked(root, package, hash, false, |_| recheck())
        }
        _ => Err(bad(USAGE)),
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
        "SAVOBJ" => "Saved",
        "RSTOBJ" => "Restored",
        _ => "Verified",
    };
    let message = format!(
        "{operation} {} *DTAARA ({})  SAVF({})\nSHA256 {}",
        info.area, info.data_type, selected.save, info.sha256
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
                    info.area,
                    "*DTAARA".into(),
                    info.data_type,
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
            parse("SAVOBJ", &fields(good)).unwrap().area.as_deref(),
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
            ("*DTAARA", "*FILE"),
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
