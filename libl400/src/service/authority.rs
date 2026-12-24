//! Explicit granular MSGQ representation and journaled migration, never automatic.
use crate::auth::{self, AuthError, L400Authority, L400Identity};
use crate::auth_granular::{self, Grant, Operation};
use crate::object;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
mod durable;
mod operations;
pub use durable::MigrationPlans;
pub(super) use operations::Operations;

pub(crate) const ATTR: &str = "user.l400.auth.granular";
const KEYS: &[&str] = &[
    auth::L400_AUTH_ATTR,
    auth::L400_AUTH_VERSION_ATTR,
    auth::L400_AUTH_MANIFEST_ATTR,
    auth::L400_GROUP_AUTH_ATTR,
    ATTR,
    object::L400_OWNER_ATTR,
    object::L400_OWNER_UID_ATTR,
    object::L400_ID_ATTR,
    "user.l400.objtype",
];
fn invalid(value: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, value.to_string())
}
fn label(value: &str) -> io::Result<()> {
    object::validate_object_name(value).map_err(invalid)?;
    if value != value.to_ascii_uppercase() {
        return Err(invalid("Noncanonical authority profile"));
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct User {
    uid: u32,
    profile: String,
    grant: Grant,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    gid: u32,
    profile: String,
    grant: Grant,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    object_id: String,
    owner: String,
    owner_uid: u32,
    users: Vec<User>,
    groups: Vec<Group>,
    public: Option<Grant>,
}
impl Document {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || self.object_id.is_empty()
            || self.object_id.len() > 128
            || !self.object_id.bytes().all(|b| b.is_ascii_graphic())
            || self.users.len() > 128
            || self.groups.len() > auth::MAX_GROUP_AUTHORITIES
        {
            return Err(invalid("Invalid granular document"));
        }
        label(&self.owner)?;
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for user in &self.users {
            label(&user.profile)?;
            if !ids.insert(user.uid) || !names.insert(&user.profile) {
                return Err(invalid("Ambiguous user binding"));
            }
        }
        ids.clear();
        names.clear();
        for group in &self.groups {
            label(&group.profile)?;
            if !ids.insert(group.gid) || !names.insert(&group.profile) {
                return Err(invalid("Ambiguous group binding"));
            }
        }
        if self.users.windows(2).any(|w| w[0].profile >= w[1].profile)
            || self.groups.windows(2).any(|w| w[0].gid >= w[1].gid)
        {
            return Err(invalid("Unsorted authority document"));
        }
        Ok(())
    }
    fn flat(&self) -> String {
        let mut entries = vec![];
        for user in &self.users {
            let level = user.grant.projection();
            entries.push(format!("{}:{level}", user.profile));
            entries.push(format!("UID:{}:{level}", user.uid));
        }
        if let Some(public) = self.public {
            entries.push(format!("*PUBLIC:{}", public.projection()));
        }
        for group in &self.groups {
            entries.push(format!("GID:{}:{}", group.gid, group.grant.projection()));
        }
        entries.join(",")
    }
    fn attributes(&self) -> io::Result<BTreeMap<String, Option<Vec<u8>>>> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(invalid)?;
        if bytes.len() > 32768 {
            return Err(invalid("Granular document exceeds xattr limit"));
        }
        let flat = self.flat();
        let manifest = format!("version=4;granular={};flat={flat}", digest(&bytes));
        Ok(BTreeMap::from([
            (ATTR.into(), Some(bytes)),
            (auth::L400_AUTH_ATTR.into(), Some(flat.into_bytes())),
            (auth::L400_AUTH_VERSION_ATTR.into(), Some(b"4".to_vec())),
            (
                auth::L400_AUTH_MANIFEST_ATTR.into(),
                Some(manifest.into_bytes()),
            ),
            (auth::L400_GROUP_AUTH_ATTR.into(), None),
        ]))
    }
    fn effective(&self, identity: &L400Identity) -> Grant {
        if identity.profile.is_empty() {
            return Grant::legacy(L400Authority::Exclude);
        }
        let owner = identity.uid == self.owner_uid && identity.profile == self.owner;
        // A profile present under another UID is a denial, never public fallback.
        let private = self
            .users
            .iter()
            .find(|u| u.profile == identity.profile || u.uid == identity.uid)
            .map(|u| {
                if u.uid == identity.uid && u.profile == identity.profile {
                    u.grant
                } else {
                    Grant::legacy(L400Authority::Exclude)
                }
            });
        let groups = self
            .groups
            .iter()
            .filter(|g| identity.group_ids.contains(&g.gid))
            .map(|g| {
                if identity
                    .groups
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(&g.profile))
                {
                    g.grant
                } else {
                    Grant::legacy(L400Authority::Exclude)
                }
            });
        auth_granular::effective(owner, private, groups, self.public)
    }
}
fn read_text(path: &Path, key: &str) -> io::Result<String> {
    String::from_utf8(xattr::get(path, key)?.ok_or_else(|| invalid(format!("Missing {key}")))?)
        .map_err(invalid)
}
fn load(path: &Path) -> io::Result<Document> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(invalid(
            "Granular policy requires an unaliased regular object",
        ));
    }
    if read_text(path, "user.l400.objtype")? != "*MSGQ" {
        return Err(invalid("Granular activation is limited to MSGQ"));
    }
    snapshot(path)?; // Unknown authority metadata is never ignored.
    let bytes = xattr::get(path, ATTR)?.ok_or_else(|| invalid("Missing granular authority"))?;
    if bytes.len() > 32768 {
        return Err(invalid("Oversized granular authority"));
    }
    let doc: Document = serde_json::from_slice(&bytes).map_err(invalid)?;
    doc.validate()?;
    if read_text(path, object::L400_ID_ATTR)? != doc.object_id
        || read_text(path, object::L400_OWNER_ATTR)? != doc.owner
        || read_text(path, object::L400_OWNER_UID_ATTR)? != doc.owner_uid.to_string()
    {
        return Err(invalid("Granular object/owner identity mismatch"));
    }
    for (key, expected) in doc.attributes()? {
        // Hash validates exact installed JSON bytes, not a normalized reserialization.
        let expected = if key == auth::L400_AUTH_MANIFEST_ATTR {
            Some(format!("version=4;granular={};flat={}", digest(&bytes), doc.flat()).into_bytes())
        } else if key == ATTR {
            Some(bytes.clone())
        } else {
            expected
        };
        if xattr::get(path, &key)? != expected {
            return Err(invalid("Granular authority projection mismatch"));
        }
    }
    Ok(doc)
}
pub(crate) fn active(path: &Path) -> Result<bool, AuthError> {
    Ok(xattr::get(path, ATTR)?.is_some()
        || xattr::get(path, auth::L400_AUTH_VERSION_ATTR)?.is_some_and(|v| v != b"2" && v != b"3"))
}
pub fn permits(
    path: &Path,
    identity: &L400Identity,
    operation: Operation,
) -> Result<bool, AuthError> {
    let grant = if active(path)? {
        load(path)?.effective(identity)
    } else {
        let users = auth::get_object_authorities(path)?;
        if let Some(bytes) = xattr::get(path, auth::L400_AUTH_LIST_ATTR)? {
            super::catalog::autl::verify_link(
                path,
                &bytes,
                &users,
                &identity.profile,
                Some(identity.uid),
            )
            .map_err(|err| AuthError::InvalidManifest(err.to_string()))?;
        }
        let groups = auth::get_group_authorities(path)?;
        let owner = xattr::get(path, object::L400_OWNER_ATTR)?
            .map(|b| String::from_utf8(b).map_err(invalid))
            .transpose()?
            .is_some_and(|o| o.eq_ignore_ascii_case(&identity.profile));
        auth_granular::effective(
            owner,
            users.get(&identity.profile).copied().map(Grant::legacy),
            groups
                .iter()
                .filter(|(gid, _)| identity.group_ids.contains(gid))
                .map(|(_, g)| Grant::legacy(g.authority)),
            users.get("*PUBLIC").copied().map(Grant::legacy),
        )
    };
    Ok(!identity.profile.is_empty() && grant.permits(operation))
}
pub(crate) fn legacy(
    path: &Path,
    identity: &L400Identity,
    required: L400Authority,
) -> Result<bool, AuthError> {
    let projected = load(path)?.effective(identity).projection();
    Ok(projected != L400Authority::Exclude
        && auth::auth_level(projected) >= auth::auth_level(required))
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    dev: u64,
    ino: u64,
    #[serde(deserialize_with = "durable::unique_attributes")]
    attrs: BTreeMap<String, Option<Vec<u8>>>,
}
fn snapshot(path: &Path) -> io::Result<Snapshot> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(invalid("Migration requires an unaliased regular object"));
    }
    for key in xattr::list(path)? {
        let key = key.to_str().ok_or_else(|| invalid("Invalid xattr name"))?;
        if key.starts_with("user.l400.auth") && !KEYS.contains(&key) {
            return Err(invalid("Unknown authority metadata"));
        }
    }
    Ok(Snapshot {
        dev: metadata.dev(),
        ino: metadata.ino(),
        attrs: KEYS
            .iter()
            .map(|key| Ok((key.to_string(), xattr::get(path, key)?)))
            .collect::<io::Result<_>>()?,
    })
}
/// Internal explicit plan; preparing it changes no metadata. No automatic startup path.
pub struct Migration {
    path: PathBuf,
    before: Snapshot,
    after: Snapshot,
    values: BTreeMap<String, Option<Vec<u8>>>,
}
impl Migration {
    pub fn prepare(path: &Path, identity: &L400Identity) -> io::Result<Self> {
        if active(path).map_err(invalid)? {
            return Err(invalid("Already granular; migration is not a repair"));
        }
        if read_text(path, "user.l400.objtype")? != "*MSGQ"
            || !auth::check_authority_for_identity(path, identity, L400Authority::All)
                .map_err(invalid)?
        {
            return Err(invalid("Migration requires MSGQ administration"));
        }
        let before = snapshot(path)?;
        let users = auth::get_object_authorities(path).map_err(invalid)?;
        let groups = auth::get_group_authorities(path).map_err(invalid)?;
        let expected =
            auth::authority_attributes_with_groups(path, &users, &groups).map_err(invalid)?;
        for (key, value) in expected {
            if xattr::get(path, &key)?.as_deref() != Some(value.as_slice()) {
                return Err(invalid(
                    "Legacy metadata is inconsistent or binding changed",
                ));
            }
        }
        let owner = read_text(path, object::L400_OWNER_ATTR)?;
        let raw_owner_uid = read_text(path, object::L400_OWNER_UID_ATTR)?;
        let owner_uid = raw_owner_uid.parse::<u32>().map_err(invalid)?;
        if raw_owner_uid != owner_uid.to_string() {
            return Err(invalid("Noncanonical owner binding"));
        }
        if auth::uid_for_profile(path, &owner)
            .map_err(invalid)?
            .as_deref()
            != Some(owner_uid.to_string().as_str())
        {
            return Err(invalid("Unbound owner"));
        }
        let mut bound = vec![];
        for (profile, authority) in &users {
            if profile == "*PUBLIC" {
                continue;
            }
            let uid = auth::uid_for_profile(path, profile)
                .map_err(invalid)?
                .ok_or_else(|| invalid("Unbound legacy user"))?
                .parse::<u32>()
                .map_err(invalid)?;
            bound.push(User {
                uid,
                profile: profile.clone(),
                grant: Grant::legacy(*authority),
            });
        }
        bound.sort_by(|a, b| a.profile.cmp(&b.profile));
        for (gid, group) in &groups {
            if crate::identity::named_group(&group.profile)?.as_ref() != Some(gid) {
                return Err(invalid("Unbound legacy group"));
            }
        }
        let doc = Document {
            version: 1,
            object_id: read_text(path, object::L400_ID_ATTR)?,
            owner,
            owner_uid,
            users: bound,
            groups: groups
                .iter()
                .map(|(gid, g)| Group {
                    gid: *gid,
                    profile: g.profile.clone(),
                    grant: Grant::legacy(g.authority),
                })
                .collect(),
            public: users.get("*PUBLIC").copied().map(Grant::legacy),
        };
        let values = doc.attributes()?;
        let mut after = before.clone();
        for (key, value) in &values {
            after.attrs.insert(key.clone(), value.clone());
        }
        Ok(Self {
            path: path.into(),
            before,
            after,
            values,
        })
    }
    pub fn apply(
        &self,
        root: &Path,
        identity: &L400Identity,
        catalog: &std::sync::RwLock<()>,
    ) -> io::Result<()> {
        let _catalog = catalog
            .try_write()
            .map_err(|_| invalid("Catalog is in use; retry migration"))?;
        authenticated(root, identity)?;
        if snapshot(&self.path)? != self.before
            || !auth::check_authority_for_identity(&self.path, identity, L400Authority::All)
                .map_err(invalid)?
        {
            return Err(invalid("Stale or unauthorized migration"));
        }
        // Re-resolve bindings immediately before applying; no guessed/stale IDs.
        if Self::prepare(&self.path, identity)?.values != self.values {
            return Err(invalid("Migration bindings changed"));
        }
        super::filesystem::attributes(root, &self.path, "L400MIGAUT", self.values.clone())
    }
    pub fn rollback(
        &self,
        root: &Path,
        identity: &L400Identity,
        catalog: &std::sync::RwLock<()>,
    ) -> io::Result<()> {
        let _catalog = catalog
            .try_write()
            .map_err(|_| invalid("Catalog is in use; retry rollback"))?;
        authenticated(root, identity)?;
        if snapshot(&self.path)? != self.after
            || !legacy(&self.path, identity, L400Authority::All).map_err(invalid)?
        {
            return Err(invalid("Rollback would overwrite changed authorities"));
        }
        let doc = load(&self.path)?;
        if auth::uid_for_profile(&self.path, &doc.owner)
            .map_err(invalid)?
            .as_deref()
            != Some(doc.owner_uid.to_string().as_str())
        {
            return Err(invalid("Rollback owner binding changed"));
        }
        for user in &doc.users {
            if auth::uid_for_profile(&self.path, &user.profile)
                .map_err(invalid)?
                .as_deref()
                != Some(user.uid.to_string().as_str())
            {
                return Err(invalid("Rollback user binding changed"));
            }
        }
        for group in &doc.groups {
            if crate::identity::named_group(&group.profile)? != Some(group.gid) {
                return Err(invalid("Rollback group binding changed"));
            }
        }
        let values = self
            .values
            .keys()
            .map(|key| (key.clone(), self.before.attrs[key].clone()))
            .collect();
        super::filesystem::attributes(root, &self.path, "L400RBKAUT", values)
    }
}

fn authenticated(root: &Path, identity: &L400Identity) -> io::Result<()> {
    let context = crate::context::current()
        .ok_or_else(|| invalid("Migration requires an authenticated catalog context"))?;
    if context.root != root
        || context.identity.uid != identity.uid
        || context.identity.profile != identity.profile
        || context.identity.group_ids != identity.group_ids
    {
        return Err(invalid("Migration actor/context mismatch"));
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
pub(super) fn fixture_grant(
    root: &Path,
    path: &Path,
    uid: u32,
    profile: &str,
    grant: Grant,
) -> io::Result<()> {
    let mut doc = load(path)?;
    if let Some(user) = doc
        .users
        .iter_mut()
        .find(|u| u.uid == uid && u.profile == profile)
    {
        user.grant = grant;
    } else {
        doc.users.push(User {
            uid,
            profile: profile.into(),
            grant,
        });
        doc.users.sort_by(|a, b| a.profile.cmp(&b.profile));
    }
    super::filesystem::attributes(root, path, "FIXTURE_GRANT", doc.attributes()?)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(super) fn fixture() -> (tempfile::TempDir, PathBuf, crate::context::ExecutionContext) {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("QSYS")).unwrap();
        super::super::filesystem::recover(root.path()).unwrap();
        let identity = crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
            libc::getegid()
        })
        .unwrap();
        let context = crate::context::ExecutionContext {
            identity: identity.clone(),
            root: root.path().into(),
            qtemp: root.path().join(".jobs/FIXTURE/QTEMP"),
            current_library: "QSYS".into(),
            library_list: vec!["QSYS".into()],
        };
        let path = root.path().join("QSYS/FIXTURE");
        fs::write(&path, []).unwrap();
        xattr::set(&path, "user.l400.objtype", b"*MSGQ").unwrap();
        xattr::set(&path, object::L400_OWNER_ATTR, identity.profile.as_bytes()).unwrap();
        xattr::set(
            &path,
            object::L400_OWNER_UID_ATTR,
            identity.uid.to_string().as_bytes(),
        )
        .unwrap();
        xattr::set(&path, object::L400_ID_ATTR, b"fixture-msgq-id").unwrap();
        auth::set_object_authorities(
            &path,
            &[
                (identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Use),
            ]
            .into(),
        )
        .unwrap();
        (root, path, context)
    }
    fn outsider() -> L400Identity {
        L400Identity {
            profile: "FIXTUREUSER".into(),
            uid: 12345,
            owner: "FIXTUREUSER".into(),
            groups: vec![],
            group_ids: vec![],
        }
    }
    #[test]
    fn explicit_journaled_migration_preserves_aggregates_and_reverses_exactly() {
        let (root, path, context) = fixture();
        let before = snapshot(&path).unwrap();
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        assert_eq!(before, snapshot(&path).unwrap());
        assert!(
            plan.apply(root.path(), &context.identity, &std::sync::RwLock::new(()))
                .is_err()
        ); // No authenticated context.
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &std::sync::RwLock::new(()))
                .unwrap();
            assert!(
                auth::check_authority_for_identity(&path, &context.identity, L400Authority::All)
                    .unwrap()
            );
            assert!(
                auth::check_authority_for_identity(&path, &outsider(), L400Authority::Use).unwrap()
            );
            assert!(
                !auth::check_authority_for_identity(&path, &outsider(), L400Authority::Change)
                    .unwrap()
            );
            assert!(
                auth::check_authority(&path, &context.identity.profile, L400Authority::All)
                    .is_err()
            ); // No numeric binding.
            assert!(
                auth::set_object_authorities(
                    &path,
                    &[("*PUBLIC".into(), L400Authority::All)].into()
                )
                .is_err()
            );
            plan.rollback(root.path(), &context.identity, &std::sync::RwLock::new(()))
                .unwrap();
        });
        assert_eq!(before, snapshot(&path).unwrap());
        assert_eq!(
            fs::read_dir(root.path().join(".catalog-audit"))
                .unwrap()
                .count(),
            2
        );
    }
    #[test]
    fn concurrent_changes_and_revocation_invalidate_apply_and_rollback() {
        let (root, path, context) = fixture();
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &std::sync::RwLock::new(()))
        })
        .unwrap();
        let mut doc = load(&path).unwrap();
        doc.public = Some(Grant::legacy(L400Authority::Exclude));
        crate::context::with_context(&context, || {
            super::super::filesystem::attributes(
                root.path(),
                &path,
                "FIXTURE_REVOKE",
                doc.attributes().unwrap(),
            )
        })
        .unwrap();
        assert!(!permits(&path, &outsider(), Operation::Read).unwrap());
        assert!(
            crate::context::with_context(&context, || plan.rollback(
                root.path(),
                &context.identity,
                &std::sync::RwLock::new(())
            ))
            .is_err()
        );
        assert!(
            crate::context::with_context(&context, || plan.apply(
                root.path(),
                &context.identity,
                &std::sync::RwLock::new(())
            ))
            .is_err()
        );
    }
    #[test]
    fn sender_projection_and_private_uid_binding_never_grant_read() {
        let (root, path, context) = fixture();
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &std::sync::RwLock::new(()))
        })
        .unwrap();
        let mut doc = load(&path).unwrap();
        let sender = outsider();
        doc.public = Some(Grant::legacy(L400Authority::All));
        doc.users.push(User {
            uid: sender.uid,
            profile: sender.profile.clone(),
            grant: Grant::message_sender(),
        });
        doc.users.sort_by(|a, b| a.profile.cmp(&b.profile));
        crate::context::with_context(&context, || {
            super::super::filesystem::attributes(
                root.path(),
                &path,
                "FIXTURE_SENDER",
                doc.attributes().unwrap(),
            )
        })
        .unwrap();
        assert!(permits(&path, &sender, Operation::SendMessage).unwrap());
        assert!(!permits(&path, &sender, Operation::Read).unwrap());
        assert!(!permits(&path, &sender, Operation::ReplyMessage).unwrap());
        assert!(!auth::check_authority_for_identity(&path, &sender, L400Authority::Use).unwrap());
        let mut spoof = sender;
        spoof.uid += 1;
        assert!(!permits(&path, &spoof, Operation::SendMessage).unwrap());
        assert!(!permits(&path, &spoof, Operation::Admin).unwrap());
    }
    #[test]
    fn corrupt_projection_owner_or_document_fails_closed_even_for_owner() {
        for key in [
            auth::L400_AUTH_ATTR,
            auth::L400_AUTH_MANIFEST_ATTR,
            object::L400_OWNER_ATTR,
            object::L400_ID_ATTR,
            ATTR,
            auth::L400_AUTH_VERSION_ATTR,
        ] {
            let (root, path, context) = fixture();
            let plan = Migration::prepare(&path, &context.identity).unwrap();
            crate::context::with_context(&context, || {
                plan.apply(root.path(), &context.identity, &std::sync::RwLock::new(()))
            })
            .unwrap();
            xattr::set(&path, key, b"CORRUPT").unwrap();
            assert!(
                permits(&path, &context.identity, Operation::Admin).is_err(),
                "{key}"
            );
            assert!(
                auth::check_authority_for_identity(&path, &context.identity, L400Authority::All)
                    .is_err(),
                "{key}"
            );
        }
    }
    #[test]
    fn ambiguous_unbound_or_incomplete_baseline_cannot_migrate() {
        let (_root, path, context) = fixture();
        auth::set_object_authorities(
            &path,
            &[("UNBOUND_FIXTURE".into(), L400Authority::All)].into(),
        )
        .unwrap();
        assert!(Migration::prepare(&path, &context.identity).is_err());
        xattr::set(&path, auth::L400_AUTH_VERSION_ATTR, b"99").unwrap();
        assert!(Migration::prepare(&path, &context.identity).is_err());
    }
    #[test]
    fn replaced_object_or_changed_binding_invalidates_plan() {
        let (root, path, context) = fixture();
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        xattr::set(&path, object::L400_OWNER_UID_ATTR, b"4294967295").unwrap();
        assert!(
            crate::context::with_context(&context, || plan.apply(
                root.path(),
                &context.identity,
                &std::sync::RwLock::new(())
            ))
            .is_err()
        );
        assert!(Migration::prepare(&path, &context.identity).is_err());
    }
    #[test]
    fn migration_and_rollback_cannot_run_through_an_active_catalog_reader() {
        let (root, path, context) = fixture();
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        let catalog = std::sync::RwLock::new(());
        let reader = catalog.read().unwrap();
        assert!(
            crate::context::with_context(&context, || plan.apply(
                root.path(),
                &context.identity,
                &catalog
            ))
            .is_err()
        );
        drop(reader);
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &catalog)
        })
        .unwrap();
        let reader = catalog.read().unwrap();
        assert!(
            crate::context::with_context(&context, || plan.rollback(
                root.path(),
                &context.identity,
                &catalog
            ))
            .is_err()
        );
        drop(reader);
        crate::context::with_context(&context, || {
            plan.rollback(root.path(), &context.identity, &catalog)
        })
        .unwrap();
    }
    #[test]
    fn mismatched_uid_or_group_label_cannot_fall_back_to_permissive_public() {
        let doc = Document {
            version: 1,
            object_id: "fixture".into(),
            owner: "DAEMON".into(),
            owner_uid: 1,
            users: vec![User {
                uid: 1001,
                profile: "ORIGINAL".into(),
                grant: Grant::legacy(L400Authority::Exclude),
            }],
            groups: vec![Group {
                gid: 42,
                profile: "ORIGINAL_GROUP".into(),
                grant: Grant::legacy(L400Authority::Change),
            }],
            public: Some(Grant::legacy(L400Authority::All)),
        };
        let mut actor = outsider();
        actor.uid = 1001;
        actor.profile = "RENAMED".into();
        assert!(!doc.effective(&actor).permits(Operation::Read));
        actor.uid = 1002;
        actor.group_ids = vec![42];
        actor.groups = vec!["RENAMED_GROUP".into()];
        assert!(!doc.effective(&actor).permits(Operation::Read));
        actor.groups = vec!["ORIGINAL_GROUP".into()];
        assert!(doc.effective(&actor).permits(Operation::ReplyMessage));
        assert!(!doc.effective(&actor).permits(Operation::Admin));
    }
    #[test]
    fn rollback_rejects_a_catalog_profile_rebound_after_migration() {
        let (root, path, context) = fixture();
        let alias = root.path().join("QSYS/FIXTURE_ALIAS");
        fs::write(&alias, []).unwrap();
        xattr::set(&alias, auth::L400_PROFILE_UID_ATTR, b"12345").unwrap();
        auth::set_object_authorities(
            &path,
            &[
                (context.identity.profile.clone(), L400Authority::All),
                ("FIXTURE_ALIAS".into(), L400Authority::Use),
            ]
            .into(),
        )
        .unwrap();
        let catalog = std::sync::RwLock::new(());
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &catalog)
        })
        .unwrap();
        xattr::set(&alias, auth::L400_PROFILE_UID_ATTR, b"12346").unwrap();
        assert!(
            crate::context::with_context(&context, || plan.rollback(
                root.path(),
                &context.identity,
                &catalog
            ))
            .is_err()
        );
        assert!(legacy(&path, &context.identity, L400Authority::All).unwrap());
    }
    #[test]
    fn partial_projection_is_denied_until_the_durable_journal_recovers_it() {
        let (root, path, context) = fixture();
        let catalog = std::sync::RwLock::new(());
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        crate::context::with_context(&context, || {
            plan.apply(root.path(), &context.identity, &catalog)
        })
        .unwrap();
        let audit = fs::read_dir(root.path().join(".catalog-audit"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut operation: serde_json::Value =
            serde_json::from_slice(&fs::read(&audit).unwrap()).unwrap();
        // Inject a partial application of the actual recorded operation, not a repaired empty ACL.
        xattr::set(
            &path,
            auth::L400_AUTH_VERSION_ATTR,
            plan.before.attrs[auth::L400_AUTH_VERSION_ATTR]
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        assert!(legacy(&path, &context.identity, L400Authority::All).is_err());
        operation["next"] = serde_json::json!(0);
        fs::write(&audit, serde_json::to_vec(&operation).unwrap()).unwrap();
        fs::rename(
            &audit,
            root.path()
                .join(".catalog-pending")
                .join(audit.file_name().unwrap()),
        )
        .unwrap();
        super::super::filesystem::recover(root.path()).unwrap();
        assert_eq!(snapshot(&path).unwrap(), plan.after);
        assert!(legacy(&path, &context.identity, L400Authority::All).unwrap());
    }
}
