//! Finite preliminary metadata plan/readonly preflight, never authorization,
//! native review, admission, migration, installation or runtime activation.
use crate::{COMMAND_METADATA, COMMAND_METADATA_SCHEMA_VERSION, format_command_params};
use serde::Serialize;
use std::{
    fs::{File, OpenOptions},
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::OpenOptionsExt,
    },
    path::Path,
};
use xattr::FileExt;
const COMMANDS: &[&str] = &[
    "CALL",
    "CRTSRVPGM",
    "DSPSRVPGM",
    "L400BNDSRV",
    "DSPPGM",
    "CRTDSPF",
    "CRTPRTF",
    "L400DSPDSP",
    "WRKSPLF",
    "STRSQL",
];
#[derive(Serialize)]
pub struct CommandPlan {
    pub name: &'static str,
    pub objtype: &'static str,
    pub schema: u32,
    pub authority: &'static str,
    pub status: &'static str,
    pub parameters: String,
}
#[derive(Serialize)]
pub struct Plan {
    pub plan_version: u32,
    pub commands: Vec<CommandPlan>,
    pub libraries: &'static [&'static str],
    pub inspection_only: bool,
    pub authorizes_execution: bool,
    pub runtime_activated: bool,
}
pub fn plan() -> io::Result<Plan> {
    let commands = COMMANDS
        .iter()
        .map(|name| {
            let mut found = COMMAND_METADATA.iter().filter(|m| m.name == *name);
            let m = found
                .next()
                .ok_or_else(|| io::Error::other("Missing preliminary command definition"))?;
            if found.next().is_some() {
                return Err(io::Error::other("Duplicate preliminary command definition"));
            }
            Ok(CommandPlan {
                name: m.name,
                objtype: "*CMD",
                schema: COMMAND_METADATA_SCHEMA_VERSION,
                authority: m.authority,
                status: m.status(),
                parameters: format_command_params(m),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Plan {
        plan_version: 1,
        commands,
        libraries: &["QSYS", "QGPL", "QUSRSYS", "QTEMP"],
        inspection_only: true,
        authorizes_execution: false,
        runtime_activated: false,
    })
}
#[derive(Serialize)]
pub struct Inspection {
    pub plan: Plan,
    pub metadata_matches: bool,
    pub issues: Vec<String>,
    /// Content inspection is neither build review nor administrative admission.
    pub ready_to_activate: bool,
}
fn child(parent: &File, name: &str, directory: bool) -> io::Result<File> {
    let name = std::ffi::CString::new(name).map_err(io::Error::other)?;
    let flags = libc::O_RDONLY
        | libc::O_CLOEXEC
        | libc::O_NOFOLLOW
        | if directory {
            libc::O_DIRECTORY
        } else {
            libc::O_NONBLOCK
        };
    // SAFETY: pinned parent fd, fixed single-component names, no creation/write;
    // successful open returns one new owned fd. Never follows a leaf symlink.
    let fd = unsafe { libc::openat(parent.as_raw_fd(), name.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: this successful openat fd is owned exactly once.
    let file = unsafe { File::from_raw_fd(fd) };
    if !directory && !file.metadata()?.is_file() {
        return Err(io::Error::other("Command must be a regular file"));
    }
    Ok(file)
}
fn attribute(file: &File, key: &str, expected: &str) -> bool {
    file.get_xattr(key).ok().flatten().as_deref() == Some(expected.as_bytes())
}
/// Explicit path supplied by the operator; readonly descriptors and xattrs only.
/// A matching report cannot be used as Approval or bypass runtime authorities.
pub fn inspect(root: &Path) -> io::Result<Inspection> {
    if !root.is_absolute() || root.canonicalize()? != root {
        return Err(io::Error::other(
            "Exact absolute root without symlink/relative aliases required",
        ));
    }
    let directory = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY | libc::O_CLOEXEC)
        .open(root)?;
    let plan = plan()?;
    let mut issues = vec![];
    for library in plan.libraries {
        match child(&directory, library, true) {
            Ok(f) if attribute(&f, "user.l400.objtype", "*LIB") => (),
            _ => issues.push(format!(
                "{library}: missing or incompatible library metadata"
            )),
        }
    }
    match child(&directory, "QSYS", true) {
        Err(_) => issues.push("QSYS: command inspection unavailable".into()),
        Ok(qsys) => {
            for cmd in &plan.commands {
                match child(&qsys, cmd.name, false) {
                    Err(_) => {
                        issues.push(format!("QSYS/{}: unavailable regular command", cmd.name))
                    }
                    Ok(file) => {
                        for (key, expected) in [
                            ("user.l400.objtype", cmd.objtype.to_string()),
                            ("user.l400.cmd.schema", cmd.schema.to_string()),
                            ("user.l400.cmd.authority", cmd.authority.into()),
                            ("user.l400.cmd.status", cmd.status.into()),
                            ("user.l400.cmd.params", cmd.parameters.clone()),
                        ] {
                            if !attribute(&file, key, &expected) {
                                issues.push(format!(
                                    "QSYS/{}: {key} missing or incompatible",
                                    cmd.name
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(Inspection {
        metadata_matches: issues.is_empty(),
        plan,
        issues,
        ready_to_activate: false,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let p = plan().unwrap();
        for library in p.libraries {
            let path = root.path().join(library);
            fs::create_dir(&path).unwrap();
            xattr::set(path, "user.l400.objtype", b"*LIB").unwrap();
        }
        for c in &p.commands {
            let path = root.path().join("QSYS").join(c.name);
            fs::write(&path, b"synthetic command, never executed").unwrap();
            for (key, value) in [
                ("user.l400.objtype", c.objtype.to_string()),
                ("user.l400.cmd.schema", c.schema.to_string()),
                ("user.l400.cmd.authority", c.authority.into()),
                ("user.l400.cmd.status", c.status.into()),
                ("user.l400.cmd.params", c.parameters.clone()),
            ] {
                xattr::set(&path, key, value.as_bytes()).unwrap();
            }
        }
        root
    }
    #[test]
    fn finite_plan_uses_actual_definitions_and_never_claims_review_or_admission() {
        let p = plan().unwrap();
        assert_eq!(p.commands.len(), COMMANDS.len());
        assert!(p.inspection_only && !p.authorizes_execution && !p.runtime_activated);
        assert!(
            p.commands
                .iter()
                .find(|c| c.name == "CALL")
                .unwrap()
                .parameters
                .contains("DSPMODE")
        );
        assert!(
            p.commands
                .iter()
                .find(|c| c.name == "L400BNDSRV")
                .unwrap()
                .parameters
                .contains("*ADMIT")
        );
    }
    #[test]
    fn exact_fixture_metadata_matches_but_does_not_authorize_activation() {
        let root = fixture();
        let before = fs::read(root.path().join("QSYS/CALL")).unwrap();
        let r = inspect(root.path()).unwrap();
        assert!(r.metadata_matches && r.issues.is_empty() && !r.ready_to_activate);
        assert_eq!(fs::read(root.path().join("QSYS/CALL")).unwrap(), before);
    }
    #[test]
    fn missing_stale_or_different_command_metadata_fails_without_fixing_it() {
        for (attr, value) in [
            ("user.l400.objtype", "*PGM"),
            ("user.l400.cmd.schema", "0"),
            ("user.l400.cmd.authority", "*PUBLIC"),
            ("user.l400.cmd.params", "wrong"),
            ("user.l400.cmd.status", "wrong"),
        ] {
            let root = fixture();
            let path = root.path().join("QSYS/CALL");
            xattr::set(&path, attr, value.as_bytes()).unwrap();
            let r = inspect(root.path()).unwrap();
            assert!(!r.metadata_matches && !r.ready_to_activate);
            assert!(r.issues.iter().any(|i| i.contains(attr)));
            assert_eq!(xattr::get(&path, attr).unwrap().unwrap(), value.as_bytes());
        }
        let root = fixture();
        fs::remove_file(root.path().join("QSYS/CALL")).unwrap();
        assert!(!inspect(root.path()).unwrap().metadata_matches);
    }
    #[test]
    fn symlinked_command_or_library_and_aliased_root_are_rejected() {
        let root = fixture();
        let target = root.path().join("target");
        fs::write(&target, b"untouched").unwrap();
        let call = root.path().join("QSYS/CALL");
        fs::remove_file(&call).unwrap();
        symlink(&target, call).unwrap();
        assert!(!inspect(root.path()).unwrap().metadata_matches);
        assert_eq!(fs::read(target).unwrap(), b"untouched");
        let alias = root.path().join("alias");
        symlink(root.path(), &alias).unwrap();
        assert!(inspect(&alias).is_err());
        fs::remove_dir(root.path().join("QTEMP")).unwrap();
        symlink(root.path().join("QGPL"), root.path().join("QTEMP")).unwrap();
        assert!(!inspect(root.path()).unwrap().metadata_matches);
    }
}
