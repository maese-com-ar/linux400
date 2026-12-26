//! Installed, explicitly assigned operator privileges. An assignment never
//! substitutes for command access, a live account or a resource ACL.
//! Writers hold the exclusive catalog lock. Users re-read decisions under
//! the catalog lock on each operation, including established sessions.
use super::{ResultTable, Session, invalid};
use crate::{identity, persistence};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::OpenOptions,
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const NAME: &str = ".operator-authorities.json";
const MAX: u64 = 1024 * 1024;
const CORRUPT: &str = "Operator authority history unavailable. Review the installed catalog.";
const REFRESH: &str = "Verify UID, status and authority revision in DSPUSRPRF before retrying.";
const USAGE: &str = "Use SPCAUT(*NONE) or a list of *AUDIT *JOBCTL *SPLCTL *SECADM *SERVICE *IOSYSCFG *SAVSYS, with REVISION and CONFIRM(*YES).";

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub(in crate::service) enum Role {
    Audit,
    JobCtl,
    SplCtl,
    SecAdm,
    Service,
    IoSysCfg,
    SavSys,
}

const ROLES: [(Role, &str); 7] = [
    (Role::Audit, "*AUDIT"),
    (Role::JobCtl, "*JOBCTL"),
    (Role::SplCtl, "*SPLCTL"),
    (Role::SecAdm, "*SECADM"),
    (Role::Service, "*SERVICE"),
    (Role::IoSysCfg, "*IOSYSCFG"),
    (Role::SavSys, "*SAVSYS"),
];

type Roles = BTreeSet<Role>;

fn labels(roles: &Roles) -> String {
    if roles.is_empty() {
        return "*NONE".into();
    }
    ROLES
        .iter()
        .filter_map(|(role, label)| roles.contains(role).then_some(*label))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) struct Change {
    roles: Roles,
    revision: u64,
}

impl Change {
    pub(super) fn parse(raw: &str, revision: &str) -> io::Result<Self> {
        let n = revision.parse::<u64>().map_err(|_| invalid(USAGE))?;
        if n.to_string() != revision {
            return Err(invalid(USAGE));
        }
        let mut roles = Roles::new();
        if raw != "*NONE" {
            for token in raw.split_ascii_whitespace() {
                let role = ROLES
                    .iter()
                    .find(|(_, name)| *name == token)
                    .ok_or_else(|| invalid(USAGE))?
                    .0;
                if !roles.insert(role) {
                    return Err(invalid(USAGE));
                }
            }
            if roles.is_empty() {
                return Err(invalid(USAGE));
            }
        }
        Ok(Self { roles, revision: n })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    revision: u64,
    profile: String,
    uid: u32,
    gid: u32,
    before: Roles,
    after: Roles,
    actor: String,
    job: String,
    time: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Register {
    format: u8,
    revision: u64,
    profiles: BTreeMap<String, Decision>,
}

fn private(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(invalid(CORRUPT)),
        Ok(f) => f,
    };
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o7777 != 0o600
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.len() > MAX
    {
        return Err(invalid(CORRUPT));
    }
    Ok(Some(persistence::read_bounded(file, MAX)?))
}

impl Register {
    fn load(root: &Path) -> io::Result<Self> {
        let Some(bytes) = private(&root.join(NAME))? else {
            return Ok(Self {
                format: 1,
                revision: 0,
                profiles: BTreeMap::new(),
            });
        };
        let data: Self = serde_json::from_slice(&bytes).map_err(|_| invalid(CORRUPT))?;
        data.validate()?;
        if serde_json::to_vec(&data)? != bytes {
            return Err(invalid(CORRUPT));
        }
        Ok(data)
    }

    fn validate(&self) -> io::Result<()> {
        let mut revisions = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for (name, d) in &self.profiles {
            if !super::profiles::name(name)
                || name == "QSECOFR"
                || d.profile != *name
                || !(1000..=59999).contains(&d.uid)
                || d.gid == 0
                || !ids.insert(d.uid)
                || d.actor != "QSECOFR"
                || d.job.len() != 32
                || !d.job.bytes().all(|b| b.is_ascii_hexdigit())
                || d.before == d.after
                || d.revision == 0
                || !revisions.insert(d.revision)
                || d.time == 0
            {
                return Err(invalid(CORRUPT));
            }
        }
        if self.format != 1 || revisions.last() != Some(&self.revision) {
            return Err(invalid(CORRUPT));
        }
        Ok(())
    }

    fn replace(&mut self, root: &Path, change: Change, mut decision: Decision) -> io::Result<()> {
        let profile = &decision.profile;
        let current = self.profiles.get(profile);
        if self.revision != change.revision
            || current.is_some_and(|d| (d.uid, d.gid) != (decision.uid, decision.gid))
        {
            return Err(invalid(REFRESH));
        }
        decision.before = current.map(|d| d.after.clone()).unwrap_or_default();
        if change.roles == decision.before {
            return Err(invalid(
                "No change to operator authorities. Refresh DSPUSRPRF.",
            ));
        }
        decision.after = change.roles;
        decision.revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid(CORRUPT))?;
        // Archive a superseded receipt first. A crash before the register
        // rename can only leave a second copy of the last committed event.
        if let Some(prior) = current {
            let path = root.join(format!(".operator-authority-{}.json", prior.revision));
            let bytes = serde_json::to_vec(prior)?;
            match private(&path)? {
                None => persistence::atomic_write(&path, &bytes, 0o600)?,
                Some(existing) if existing == bytes => {}
                _ => return Err(invalid(CORRUPT)),
            }
        }
        self.revision = decision.revision;
        self.profiles.insert(profile.clone(), decision);
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() as u64 > MAX || crate::cancellation::requested() {
            return Err(invalid(
                "Operator authority change cancelled before publication.",
            ));
        }
        persistence::atomic_write(&root.join(NAME), &bytes, 0o600)
            .map_err(|_| invalid("Cannot confirm the change. Refresh DSPUSRPRF before retrying."))
    }
}

fn enrolled(root: &Path, name: &str, uid: u32, gid: u32) -> io::Result<bool> {
    let terminal = identity::named_group("l400users")?.ok_or_else(|| invalid(REFRESH))?;
    let groups = identity::account_group_ids(uid)?;
    Ok(std::fs::read("/etc/l400/installed")? == b"installed-pg19\n"
        && std::fs::read("/run/l400/boot-mode")? == b"installed\n"
        && groups.contains(&terminal)
        && !groups.contains(&0)
        && identity::named_account(name)? == Some((uid, gid))
        && identity::user_name(uid)? == Some(name.to_ascii_lowercase())
        && super::profiles::admit(root, uid).is_ok())
}

pub(in crate::service) fn permits(session: &Session, role: Role) -> bool {
    let context = &session.context;
    let uid = session.peer.uid;
    if session.control.is_some()
        || session.call_depth != 0
        || uid == 0
        || context.root != Path::new("/l400")
        || uid != context.identity.uid
        || unsafe { libc::geteuid() } != 0
    {
        return false;
    }
    let Ok(data) = Register::load(&context.root) else {
        return false;
    };
    data.profiles
        .get(&context.identity.profile)
        .is_some_and(|d| {
            (uid, session.peer.gid) == (d.uid, d.gid)
                && d.after.contains(&role)
                && enrolled(&context.root, &d.profile, uid, d.gid).unwrap_or(false)
        })
}

pub(super) fn assign(
    session: &Session,
    name: &str,
    uid: u32,
    enabled: bool,
    change: Change,
) -> io::Result<u64> {
    let root = &session.context.root;
    let (id, gid) = identity::named_account(name)?.ok_or_else(|| invalid(REFRESH))?;
    if root != Path::new("/l400")
        || !super::admin(session)
        || uid != id
        || (!change.roles.is_empty() && (!enabled || !enrolled(root, name, uid, gid)?))
    {
        return Err(invalid(REFRESH));
    }
    let mut data = Register::load(root)?;
    let decision = Decision {
        revision: 0,
        profile: name.into(),
        uid,
        gid,
        before: Roles::new(),
        after: Roles::new(),
        actor: session.context.identity.profile.clone(),
        job: session.info().job_id,
        time: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_secs(),
    };
    data.replace(root, change, decision)?;
    Ok(data.revision)
}

pub(super) fn describe(
    root: &Path,
    name: &str,
    uid: u32,
    enabled: bool,
    response: &mut super::Response,
) -> io::Result<()> {
    let data = Register::load(root)?;
    let current = data.profiles.get(name);
    if current.is_some_and(|d| uid != d.uid) {
        return Err(invalid(REFRESH));
    }
    let roles = if uid == 0 {
        "*CONSOLE".to_owned()
    } else {
        current
            .map(|d| labels(&d.after))
            .unwrap_or_else(|| "*NONE".into())
    };
    let effective = if current.is_some_and(|d| {
        !d.after.is_empty() && enabled && enrolled(root, name, uid, d.gid).unwrap_or(false)
    }) {
        "*YES"
    } else {
        "*NO"
    };
    let revision = data.revision.to_string();
    response.message.push_str(&format!(
        "\nSPCAUT {roles}  Active {effective}  Revision {revision}"
    ));
    if !response.tables.is_empty() {
        let row = [
            roles,
            effective.to_owned(),
            revision,
            current.map(|d| d.revision.to_string()).unwrap_or_default(),
            current.map(|d| d.actor.clone()).unwrap_or_default(),
            current.map(|d| d.job.clone()).unwrap_or_default(),
            current.map(|d| d.time.to_string()).unwrap_or_default(),
        ];
        response.tables.push(ResultTable {
            columns: [
                "SPCAUT", "ACTIVE", "REVISION", "CHANGE", "ACTOR", "JOB", "TIME",
            ]
            .map(String::from)
            .into(),
            rows: vec![row.map(Some).into()],
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn event() -> Decision {
        Decision {
            profile: "OPER1".into(),
            uid: 42000,
            gid: 42000,
            before: Roles::new(),
            after: Roles::new(),
            actor: "QSECOFR".into(),
            job: "a".repeat(32),
            time: 1,
            revision: 0,
        }
    }

    fn change(root: &Path, authority: &str, revision: &str) -> io::Result<()> {
        Register::load(root)?.replace(root, Change::parse(authority, revision)?, event())
    }

    #[test]
    fn explicit_roles_never_include_global_bypass_or_duplicate_values() {
        for value in [
            "",
            "*ALL",
            "*ALLOBJ",
            "*PUBLIC",
            "*AUDIT *NONE",
            "*SERVICE *SERVICE",
            "*JOBCTL,*SPLCTL",
        ] {
            assert!(Change::parse(value, "0").is_err());
        }
        for revision in ["", "00", "+1", "-1", " 1"] {
            assert!(Change::parse("*NONE", revision).is_err());
        }
        assert_eq!(
            labels(&Change::parse("*JOBCTL *AUDIT", "0").unwrap().roles),
            "*AUDIT *JOBCTL"
        );
    }

    #[test]
    fn revision_is_global_and_a_revocation_archives_its_predecessor() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        change(root, "*JOBCTL *AUDIT", "0").unwrap();
        let mut peer = event();
        peer.uid += 1;
        peer.profile = "OTHER".into();
        let set = || Change::parse("*SPLCTL", "1").unwrap();
        let mut data = Register::load(root).unwrap();
        assert!(
            data.replace(root, Change::parse("*SPLCTL", "0").unwrap(), event())
                .is_err()
        );
        data.replace(root, set(), peer).unwrap();
        assert!(change(root, "*NONE", "1").is_err());
        assert!(change(root, "*AUDIT *JOBCTL", "2").is_err());
        let mut rebound = event();
        rebound.uid += 10;
        assert!(
            data.replace(root, Change::parse("*NONE", "2").unwrap(), rebound)
                .is_err()
        );
        change(root, "*NONE", "2").unwrap();
        let state = Register::load(root).unwrap();
        assert_eq!(state.revision, 3);
        assert!(state.profiles["OPER1"].after.is_empty());
        assert_eq!(labels(&state.profiles["OTHER"].after), "*SPLCTL");
        let old: Decision =
            serde_json::from_slice(&fs::read(root.join(".operator-authority-1.json")).unwrap())
                .unwrap();
        assert_eq!(old.after, state.profiles["OPER1"].before);
        assert_eq!(old.job, event().job);
    }

    #[test]
    fn publication_in_doubt_requires_redisplay_and_never_reapplies_blindly() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        change(root, "*AUDIT", "0").unwrap();
        let _failure = persistence::fail_after_rename_once(&root.join(NAME));
        assert!(change(root, "*NONE", "1").is_err());
        let data = Register::load(root).unwrap();
        assert_eq!(data.revision, 2);
        assert!(data.profiles["OPER1"].after.is_empty());
        assert!(change(root, "*SERVICE", "1").is_err());
    }

    #[test]
    fn damaged_or_aliased_decisions_are_never_used_for_authority() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        change(root, "*SERVICE", "0").unwrap();
        let path = root.join(NAME);
        let other = root.join("other");
        fs::hard_link(&path, &other).unwrap();
        assert!(Register::load(root).is_err());
        fs::remove_file(&other).unwrap();
        let data = fs::read_to_string(&path).unwrap();
        for bad in [
            data.replace("QSECOFR", "OPER2"),
            data.replace("OPER1", "QSECOFR"),
            data.replace("Service", "ALL"),
            format!("{data}\n"),
        ] {
            fs::write(&path, bad).unwrap();
            assert!(Register::load(root).is_err());
        }
        fs::rename(&path, &other).unwrap();
        std::os::unix::fs::symlink(&other, &path).unwrap();
        assert!(Register::load(root).is_err());
    }
}
