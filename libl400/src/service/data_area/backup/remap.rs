//! Explicit transfer of a private grant when the same installed operator
//! has a new, previously unused UID and matching private primary group.
//! Only the in-memory projection changes. Keep the verified archive intact.
use super::{CatalogEntry, Identity, ProfileBindings, bad};
use crate::{auth, data::transfer::FileSet, identity, service::Session};
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};

const ERROR: &str = "Check MAPUSER(profile:former-uid:current-uid) and the private grants.";

#[derive(Debug, PartialEq)]
pub(super) struct Mapping {
    profile: String,
    old: u32,
    new: u32,
}

fn check(test: bool) -> io::Result<()> {
    if test { Ok(()) } else { Err(bad(ERROR)) }
}

impl Mapping {
    pub(super) fn parse(text: &str) -> io::Result<Self> {
        let mut parts = text.split(':');
        let profile = parts.next().unwrap_or_default();
        check(
            (1..=10).contains(&profile.len())
                && profile.as_bytes()[0].is_ascii_uppercase()
                && profile
                    .bytes()
                    .all(|v| v.is_ascii_uppercase() || v.is_ascii_digit())
                && !matches!(profile, "QSECOFR" | "ROOT" | "POSTGRES"),
        )?;
        let mut uid = || {
            let token = parts.next().ok_or_else(|| bad(ERROR))?;
            let value: u32 = token.parse().map_err(|_| bad(ERROR))?;
            check((1000..=59999).contains(&value) && token == value.to_string())?;
            Ok::<_, io::Error>(value)
        };
        let old = uid()?;
        let new = uid()?;
        check(old != new && parts.next().is_none())?;
        Ok(Self {
            profile: profile.into(),
            old,
            new,
        })
    }

    pub(super) fn description(&self) -> String {
        format!("{} UID {} -> {}", self.profile, self.old, self.new)
    }

    pub(super) fn table(&self) -> crate::service::ResultTable {
        crate::service::ResultTable {
            columns: ["PROFILE", "OLD_UID", "NEW_UID"].map(String::from).into(),
            rows: vec![
                [
                    self.profile.clone(),
                    self.old.to_string(),
                    self.new.to_string(),
                ]
                .map(Some)
                .into(),
            ],
        }
    }

    pub(super) fn live(&self, root: &Path) -> io::Result<()> {
        let current = self.profile.to_ascii_lowercase();
        let group = identity::named_group("l400users")?.ok_or_else(|| bad(ERROR))?;
        let memberships = identity::account_group_ids(self.new)?;
        check(
            identity::user_name(self.old)?.is_none()
                && identity::group_name(self.old)?.is_none()
                && identity::user_name(self.new)?.as_ref() == Some(&current)
                && identity::group_name(self.new)?.as_ref() == Some(&current)
                && identity::named_account(&self.profile)? == Some((self.new, self.new))
                && identity::named_group(&self.profile)? == Some(self.new)
                && memberships.contains(&group)
                && !memberships.contains(&0)
                && ![self.old, self.new].contains(&unsafe { libc::geteuid() }),
        )?;
        crate::service::operations::profiles::admit(root, self.new)
    }

    fn pair(&self, id: u32) -> bool {
        id == self.old || id == self.new
    }

    fn library(&self, library: &CatalogEntry) -> io::Result<()> {
        let (uids, gids, profiles) =
            crate::component_backup::catalog_subjects(std::slice::from_ref(library))?;
        check(
            !uids.iter().chain(&gids).any(|id| self.pair(*id))
                && !profiles
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(&self.profile)),
        )
    }

    pub(super) fn files(
        &self,
        library: &CatalogEntry,
        domain: &mut crate::postgres::backup::Identity,
        files: &mut FileSet,
    ) -> io::Result<()> {
        self.library(library)?;
        let mut matched = false;
        for file in &mut files.files {
            check(!self.pair(file.owner))?;
            for grant in &mut file.grants {
                if grant.kind == "USER" && grant.subject == self.old {
                    check(grant.label == self.profile && matches!(grant.level, 1 | 2))?;
                    grant.subject = self.new;
                    matched = true;
                } else {
                    check(
                        !self.pair(grant.subject)
                            && !grant.label.eq_ignore_ascii_case(&self.profile),
                    )?;
                }
            }
        }
        check(matched)?;
        domain
            .rebind_private_pair(&self.profile, self.old, self.new)
            .map_err(bad)
    }

    pub(super) fn object(
        &self,
        catalog: &mut [CatalogEntry],
        identity: &mut Identity,
        bindings: &mut ProfileBindings,
    ) -> io::Result<()> {
        let [library, object] = catalog else {
            return Err(bad(ERROR));
        };
        self.library(library)?;
        let attrs = &mut object.attributes;
        let get = |name: &str| -> io::Result<&str> {
            std::str::from_utf8(attrs.get(name).ok_or_else(|| bad(ERROR))?).map_err(bad)
        };
        check(
            !get(crate::object::L400_OWNER_ATTR)?.eq_ignore_ascii_case(&self.profile)
                && !self.pair(
                    get(crate::object::L400_OWNER_UID_ATTR)?
                        .parse()
                        .map_err(bad)?,
                )
                && !attrs.contains_key(auth::L400_AUTH_LIST_ATTR)
                && !attrs.contains_key(crate::service::authority::ATTR),
        )?;
        let flat = get(auth::L400_AUTH_ATTR)?;
        let manifest = get(auth::L400_AUTH_MANIFEST_ATTR)?;
        let mut projection: Vec<_> = flat.split(',').map(String::from).collect();
        let mut index = None;
        for (i, entry) in projection.iter().enumerate() {
            let (name, level) = entry.rsplit_once(':').ok_or_else(|| bad(ERROR))?;
            if name == self.profile {
                check(index.is_none() && matches!(level, "*USE" | "*CHANGE"))?;
                index = Some((i, level.to_owned()));
            } else if let Some(id) = name.strip_prefix("GID:") {
                check(!self.pair(id.parse().map_err(bad)?))?;
            }
        }
        let (i, level) = index.ok_or_else(|| bad(ERROR))?;
        check(projection.get(i + 1) == Some(&format!("UID:{}:{level}", self.old)))?;
        projection[i + 1] = format!("UID:{}:{level}", self.new);
        let projected = projection.join(",");
        let (header, entries) = manifest
            .strip_suffix(&format!(";flat={flat}"))
            .and_then(|m| m.split_once(";entries="))
            .ok_or_else(|| bad(ERROR))?;
        let mut list: Vec<_> = entries.split(',').map(String::from).collect();
        let old = format!("{}:{}:{level}:explicit", self.profile, self.old);
        *list
            .iter_mut()
            .find(|e| **e == old)
            .ok_or_else(|| bad(ERROR))? = format!("{}:{}:{level}:explicit", self.profile, self.new);
        list.sort();
        let updated = format!("{header};entries={};flat={projected}", list.join(","));
        attrs.insert(auth::L400_AUTH_ATTR.into(), projected.into_bytes());
        attrs.insert(auth::L400_AUTH_MANIFEST_ATTR.into(), updated.into_bytes());
        let (_, account) = bindings
            .iter_mut()
            .find(|(p, _)| *p == self.profile)
            .ok_or_else(|| bad(ERROR))?;
        check(*account == Some((self.old, self.old)))?;
        *account = Some((self.new, self.new));
        identity
            .rebind_private_pair(&self.profile, self.old, self.new)
            .map_err(bad)
    }
}

/// Keep the authorized intent before attempting publication. A missing end
/// record means that the operator must inspect the target, never replay.
pub(super) struct Audit(File);

impl Audit {
    pub(super) fn begin(
        session: &Session,
        command: &str,
        save: &str,
        pin: &str,
        target: &str,
        mapping: &Mapping,
    ) -> io::Result<Self> {
        let root = session.context.root.join(".save-files");
        let directory = super::private_dir(&root)?;
        let mut record = tempfile::Builder::new()
            .prefix(".mapuid-")
            .tempfile_in(&root)?;
        let data = serde_json::json!({
            "event":"AUTHORIZED", "actor":session.context.identity.profile, "uid":session.peer.uid,
            "job":session.info().job_id, "command":command, "save":save, "sha256":pin, "target":target,
            "profile":mapping.profile, "from":mapping.old, "to":mapping.new,
            "time":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(bad)?.as_secs()
        });
        writeln!(record, "{data}")?;
        record.as_file().sync_all()?;
        super::same_dir(&directory, &root)?;
        let (file, _) = record.keep().map_err(|e| e.error)?;
        directory.sync_all()?;
        Ok(Self(file))
    }

    pub(super) fn finish(mut self, ok: bool) -> io::Result<()> {
        let event = if ok { "RESTORED" } else { "REVIEW" };
        writeln!(self.0, "{}", serde_json::json!({"event":event}))?;
        self.0.sync_all()
    }
}
