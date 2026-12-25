//! Private, explicit migration plans. Reopen never applies or rolls back a plan.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
};
const LIMIT: u64 = 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    root_dev: u64,
    root_ino: u64,
    author_uid: u32,
    author_profile: String,
    relative: String,
    before: Snapshot,
    after: Snapshot,
    #[serde(deserialize_with = "unique_attributes")]
    values: BTreeMap<String, Option<Vec<u8>>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    record: Record,
    sha256: String,
}

pub(super) fn unique_attributes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Option<Vec<u8>>>, D::Error> {
    struct Attributes;
    impl<'de> serde::de::Visitor<'de> for Attributes {
        type Value = BTreeMap<String, Option<Vec<u8>>>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("unique, known authority attributes")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut input: A,
        ) -> Result<Self::Value, A::Error> {
            let mut attributes = BTreeMap::new();
            while let Some((key, value)) = input.next_entry::<String, Option<Vec<u8>>>()? {
                if !KEYS.contains(&key.as_str()) || attributes.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom(
                        "Unknown or duplicate authority attribute",
                    ));
                }
            }
            Ok(attributes)
        }
    }
    deserializer.deserialize_map(Attributes)
}

/// A single owner of private plan storage; no remote activation entry point.
pub struct MigrationPlans {
    root: PathBuf,
    directory: PathBuf,
    _lease: File,
    anchor: File,
    poisoned: bool,
}
impl MigrationPlans {
    pub fn open(root: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(root)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o022 != 0
        {
            return Err(invalid("Unsafe migration catalog root"));
        }
        let root = fs::canonicalize(root)?;
        let directory = root.join(".migration-plans");
        match fs::DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => File::open(&root)?.sync_all()?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let metadata = fs::symlink_metadata(&directory)?;
        if !metadata.is_dir()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(invalid("Migration plans must be private and service-owned"));
        }
        let lease = crate::service::lock_catalog_root(&directory)?;
        let anchor = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&directory)?;
        Ok(Self {
            root,
            directory,
            _lease: lease,
            anchor,
            poisoned: false,
        })
    }
    fn ready(&self) -> io::Result<()> {
        if self.poisoned {
            return Err(invalid(
                "Uncertain plan persistence; reopen and inspect before retrying",
            ));
        }
        let current = fs::symlink_metadata(&self.directory)?;
        let anchor = self.anchor.metadata()?;
        if !current.is_dir()
            || current.uid() != unsafe { libc::geteuid() }
            || current.mode() & 0o077 != 0
            || current.dev() != anchor.dev()
            || current.ino() != anchor.ino()
        {
            return Err(invalid("Plan directory changed or became unsafe"));
        }
        Ok(())
    }
    fn file(&self, key: &str) -> io::Result<PathBuf> {
        if key.is_empty()
            || key.len() > 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(invalid("Invalid migration plan key"));
        }
        Ok(self.directory.join(format!("{key}.json")))
    }
    fn record(&self, migration: &Migration, identity: &L400Identity) -> io::Result<Record> {
        let root = fs::symlink_metadata(&self.root)?;
        let relative = migration
            .path
            .strip_prefix(&self.root)
            .map_err(invalid)?
            .to_str()
            .ok_or_else(|| invalid("Invalid plan path"))?
            .to_string();
        Ok(Record {
            version: 1,
            root_dev: root.dev(),
            root_ino: root.ino(),
            author_uid: identity.uid,
            author_profile: identity.profile.clone(),
            relative,
            before: migration.before.clone(),
            after: migration.after.clone(),
            values: migration.values.clone(),
        })
    }
    fn bytes(record: Record) -> io::Result<Vec<u8>> {
        let sha256 = digest(&serde_json::to_vec(&record)?);
        let bytes = serde_json::to_vec(&Envelope { record, sha256 })?;
        if bytes.len() as u64 > LIMIT {
            return Err(invalid("Migration plan exceeds storage limit"));
        }
        Ok(bytes)
    }
    fn read(&self, key: &str) -> io::Result<Record> {
        self.ready()?;
        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.file(key)?)?;
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
            || metadata.len() > LIMIT
        {
            return Err(invalid("Unsafe migration plan file"));
        }
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(invalid("Oversized migration plan"));
        }
        let envelope: Envelope = serde_json::from_slice(&bytes).map_err(invalid)?;
        if envelope.sha256 != digest(&serde_json::to_vec(&envelope.record)?) {
            return Err(invalid("Migration plan checksum mismatch"));
        }
        Ok(envelope.record)
    }
    /// Save a prepared plan before applying. A key is immutable, including on retry.
    pub fn save(
        &mut self,
        key: &str,
        migration: &Migration,
        identity: &L400Identity,
        catalog: &std::sync::RwLock<()>,
    ) -> io::Result<()> {
        self.save_with(key, migration, identity, catalog, |path, bytes| {
            crate::persistence::atomic_write(path, bytes, 0o600)
        })
    }
    fn save_with(
        &mut self,
        key: &str,
        migration: &Migration,
        identity: &L400Identity,
        catalog: &std::sync::RwLock<()>,
        writer: impl FnOnce(&Path, &[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        self.ready()?;
        authenticated(&self.root, identity)?;
        let _catalog = catalog
            .try_read()
            .map_err(|_| invalid("Catalog is in use; retry plan preparation"))?;
        let record = self.record(migration, identity)?;
        let checked = record.validate(&self.root, identity)?;
        if snapshot(&checked.path)? != checked.before
            || Migration::prepare(&checked.path, identity)?.values != checked.values
        {
            return Err(invalid("Plan is stale before saving"));
        }
        let path = self.file(key)?;
        let bytes = Self::bytes(record)?;
        match self.read(key) {
            Ok(existing) => {
                if Self::bytes(existing)? == bytes {
                    return Ok(());
                }
                return Err(invalid(
                    "Plan key already holds a different immutable proposal",
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if let Err(e) = writer(&path, &bytes) {
            self.poisoned = true;
            return Err(e);
        }
        Ok(())
    }
    /// Reopen a plan only for its original author with administration still current.
    /// No metadata is modified; apply/rollback perform their own locked revalidation.
    pub fn load(
        &self,
        key: &str,
        identity: &L400Identity,
        catalog: &std::sync::RwLock<()>,
    ) -> io::Result<Migration> {
        self.ready()?;
        authenticated(&self.root, identity)?;
        let _catalog = catalog
            .try_read()
            .map_err(|_| invalid("Catalog is in use; retry plan inspection"))?;
        let migration = self.read(key)?.validate(&self.root, identity)?;
        if !auth::check_authority_for_identity(&migration.path, identity, L400Authority::All)
            .map_err(invalid)?
        {
            return Err(invalid("Plan administration revoked"));
        }
        let current = snapshot(&migration.path)?;
        if current != migration.before && current != migration.after {
            return Err(invalid(
                "Plan object/authorities changed; explicitly re-plan",
            ));
        }
        Ok(migration)
    }
}
impl Record {
    fn validate(&self, root: &Path, identity: &L400Identity) -> io::Result<Migration> {
        let root_metadata = fs::symlink_metadata(root)?;
        if self.version != 1
            || self.root_dev != root_metadata.dev()
            || self.root_ino != root_metadata.ino()
            || self.author_uid != identity.uid
            || self.author_profile != identity.profile
        {
            return Err(invalid("Plan version, catalog or author mismatch"));
        }
        let relative = Path::new(&self.relative);
        let components = relative.components().collect::<Vec<_>>();
        if components.len() != 2 {
            return Err(invalid("Plan requires a catalog library/object path"));
        }
        for component in components {
            let std::path::Component::Normal(name) = component else {
                return Err(invalid("Invalid relative plan path"));
            };
            object::validate_object_name(
                name.to_str()
                    .ok_or_else(|| invalid("Invalid plan path encoding"))?,
            )
            .map_err(invalid)?;
        }
        let path = root.join(relative);
        let parent = path
            .parent()
            .ok_or_else(|| invalid("Missing plan library"))?;
        if !fs::symlink_metadata(parent)?.is_dir() {
            return Err(invalid("Plan library cannot be symbolic or replaced"));
        }
        for state in [&self.before, &self.after] {
            if state.attrs.len() != KEYS.len()
                || KEYS.iter().any(|key| !state.attrs.contains_key(*key))
                || state
                    .attrs
                    .values()
                    .flatten()
                    .any(|bytes| bytes.len() > 32768)
            {
                return Err(invalid("Unsupported plan authority snapshot"));
            }
        }
        let bytes = self
            .values
            .get(ATTR)
            .and_then(Option::as_deref)
            .ok_or_else(|| invalid("Missing planned granular document"))?;
        let doc: Document = serde_json::from_slice(bytes).map_err(invalid)?;
        doc.validate()?;
        // The plan is a representation conversion, never a grant-changing proposal.
        for grant in doc
            .users
            .iter()
            .map(|u| u.grant)
            .chain(doc.groups.iter().map(|g| g.grant))
            .chain(doc.public)
        {
            if Grant::legacy(grant.projection()) != grant {
                return Err(invalid("Migration plan contains nonlegacy rights"));
            }
        }
        if doc.attributes()? != self.values {
            return Err(invalid("Migration plan target is inconsistent"));
        }
        let mut expected = self.before.clone();
        for (key, value) in &self.values {
            expected.attrs.insert(key.clone(), value.clone());
        }
        if expected != self.after || self.before.attrs[ATTR].is_some() {
            return Err(invalid(
                "Migration plan changes identity or baseline unexpectedly",
            ));
        }
        let baseline = &self.before.attrs;
        let owner_uid = doc.owner_uid.to_string();
        for (key, value) in [
            (object::L400_ID_ATTR, doc.object_id.as_bytes()),
            (object::L400_OWNER_ATTR, doc.owner.as_bytes()),
            (object::L400_OWNER_UID_ATTR, owner_uid.as_bytes()),
            ("user.l400.objtype", b"*MSGQ"),
        ] {
            if baseline[key].as_deref() != Some(value) {
                return Err(invalid("Migration plan baseline identity mismatch"));
            }
        }
        let version = match baseline[auth::L400_AUTH_VERSION_ATTR].as_deref() {
            Some(b"2") => 2,
            Some(b"3") => 3,
            _ => return Err(invalid("Unsupported legacy plan version")),
        };
        if version == 2 && !doc.groups.is_empty() {
            return Err(invalid("Legacy group version mismatch"));
        }
        let mut users = doc
            .users
            .iter()
            .map(|u| (u.profile.clone(), u.grant.projection()))
            .collect::<std::collections::HashMap<_, _>>();
        if let Some(public) = doc.public {
            users.insert("*PUBLIC".into(), public.projection());
        }
        let groups = doc
            .groups
            .iter()
            .map(|g| {
                (
                    g.gid,
                    auth::GroupGrant {
                        profile: g.profile.clone(),
                        authority: g.grant.projection(),
                    },
                )
            })
            .collect::<auth::GroupAuthorities>();
        for user in &doc.users {
            if auth::uid_for_profile(&path, &user.profile)
                .map_err(invalid)?
                .as_deref()
                != Some(user.uid.to_string().as_str())
            {
                return Err(invalid("Saved user binding changed"));
            }
        }
        if auth::uid_for_profile(&path, &doc.owner)
            .map_err(invalid)?
            .as_deref()
            != Some(doc.owner_uid.to_string().as_str())
        {
            return Err(invalid("Saved owner binding changed"));
        }
        for group in &doc.groups {
            if crate::identity::named_group(&group.profile)? != Some(group.gid) {
                return Err(invalid("Saved group binding changed"));
            }
        }
        let flat = doc.flat();
        let manifest =
            auth::build_auth_manifest(&path, &users, &groups, version, &flat).map_err(invalid)?;
        let group_bytes = if version == 3 {
            Some(auth::encode_groups(&groups).map_err(invalid)?)
        } else {
            None
        };
        if baseline[auth::L400_AUTH_ATTR].as_deref() != Some(flat.as_bytes())
            || baseline[auth::L400_AUTH_MANIFEST_ATTR].as_deref() != Some(manifest.as_bytes())
            || baseline[auth::L400_GROUP_AUTH_ATTR] != group_bytes
        {
            return Err(invalid(
                "Saved baseline does not preserve target legacy authorities",
            ));
        }
        Ok(Migration {
            path,
            before: self.before.clone(),
            after: self.after.clone(),
            values: self.values.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    fn fixture() -> (
        tempfile::TempDir,
        PathBuf,
        crate::context::ExecutionContext,
        std::sync::RwLock<()>,
        Migration,
        MigrationPlans,
    ) {
        let (root, path, context) = super::super::tests::fixture();
        let catalog = std::sync::RwLock::new(());
        let plan = Migration::prepare(&path, &context.identity).unwrap();
        let store = MigrationPlans::open(root.path()).unwrap();
        (root, path, context, catalog, plan, store)
    }
    #[test]
    fn durable_plan_survives_new_process_for_explicit_apply_and_rollback() {
        const CHILD: &str = "L400_SYNTHETIC_PLAN_CHILD";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            assert_eq!(
                fs::read(root.join(".synthetic-durable-plan")).unwrap(),
                b"fixture-only"
            );
            let path = root.join("QSYS/FIXTURE");
            assert_eq!(
                read_text(&path, object::L400_ID_ATTR).unwrap(),
                "fixture-msgq-id"
            );
            let identity = crate::identity::account_identity(unsafe { libc::geteuid() }, unsafe {
                libc::getegid()
            })
            .unwrap();
            let context = crate::context::ExecutionContext {
                identity: identity.clone(),
                root: root.clone(),
                qtemp: root.join(".jobs/REOPEN/QTEMP"),
                current_library: "QSYS".into(),
                library_list: vec!["QSYS".into()],
            };
            let catalog = std::sync::RwLock::new(());
            let store = MigrationPlans::open(&root).unwrap();
            crate::context::with_context(&context, || {
                let plan = store.load("reviewed", &identity, &catalog).unwrap();
                match std::env::var("L400_SYNTHETIC_PLAN_PHASE").unwrap().as_str() {
                    "apply" => plan.apply(&root, &identity, &catalog).unwrap(),
                    "rollback" => plan.rollback(&root, &identity, &catalog).unwrap(),
                    _ => panic!("Unsupported synthetic phase"),
                }
            });
            return;
        }
        let (root, path, context, catalog, plan, mut store) = fixture();
        let before = snapshot(&path).unwrap();
        crate::context::with_context(&context, || {
            store.save("reviewed", &plan, &context.identity, &catalog)
        })
        .unwrap();
        assert_eq!(before, snapshot(&path).unwrap());
        assert_eq!(
            fs::metadata(store.file("reviewed").unwrap())
                .unwrap()
                .mode()
                & 0o777,
            0o600
        );
        drop(store);
        fs::write(root.path().join(".synthetic-durable-plan"), b"fixture-only").unwrap();
        for phase in ["apply", "rollback"] {
            let result=std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact","service::authority::durable::tests::durable_plan_survives_new_process_for_explicit_apply_and_rollback","--test-threads=1"]).env(CHILD,root.path()).env("L400_SYNTHETIC_PLAN_PHASE",phase).output().unwrap();
            assert!(
                result.status.success(),
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            if phase == "apply" {
                assert_eq!(snapshot(&path).unwrap(), plan.after);
            }
        }
        assert_eq!(snapshot(&path).unwrap(), before);
    }
    #[test]
    fn duplicate_key_is_idempotent_but_never_overwrites_a_changed_proposal() {
        let (root, path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            store
                .save("same", &plan, &context.identity, &catalog)
                .unwrap();
            store
                .save("same", &plan, &context.identity, &catalog)
                .unwrap();
            auth::set_object_authorities(
                &path,
                &[(context.identity.profile.clone(), L400Authority::All)].into(),
            )
            .unwrap();
            let changed = Migration::prepare(&path, &context.identity).unwrap();
            assert!(
                store
                    .save("same", &changed, &context.identity, &catalog)
                    .is_err()
            );
        });
        assert_eq!(
            fs::read_dir(root.path().join(".migration-plans"))
                .unwrap()
                .count(),
            2
        ); // plan and lease
    }
    #[test]
    fn uncertain_save_poison_blocks_retries_until_explicit_reopen() {
        let (root, _path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            assert!(
                store
                    .save_with(
                        "uncertain",
                        &plan,
                        &context.identity,
                        &catalog,
                        |path, bytes| {
                            crate::persistence::atomic_write(path, bytes, 0o600)?;
                            Err(io::Error::other("Injected error after actual replacement"))
                        }
                    )
                    .is_err()
            );
            assert!(
                store
                    .load("uncertain", &context.identity, &catalog)
                    .is_err()
            );
            assert!(
                store
                    .save("another", &plan, &context.identity, &catalog)
                    .is_err()
            );
        });
        drop(store);
        let reopened = MigrationPlans::open(root.path()).unwrap();
        crate::context::with_context(&context, || {
            assert!(
                reopened
                    .load("uncertain", &context.identity, &catalog)
                    .is_ok()
            )
        });
    }
    #[test]
    fn valid_checksum_cannot_smuggle_a_grant_expansion_or_identity_change() {
        let (_root, _path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            store
                .save("tamper", &plan, &context.identity, &catalog)
                .unwrap();
            let path = store.file("tamper").unwrap();
            let mut record = store.read("tamper").unwrap();
            let mut doc: Document =
                serde_json::from_slice(record.values[ATTR].as_ref().unwrap()).unwrap();
            doc.public = Some(Grant::legacy(L400Authority::All));
            record.values = doc.attributes().unwrap();
            record.after = record.before.clone();
            for (key, value) in &record.values {
                record.after.attrs.insert(key.clone(), value.clone());
            }
            fs::write(&path, MigrationPlans::bytes(record).unwrap()).unwrap();
            assert!(store.load("tamper", &context.identity, &catalog).is_err());
            let mut record = store.record(&plan, &context.identity).unwrap();
            record.after.ino += 1;
            fs::write(&path, MigrationPlans::bytes(record).unwrap()).unwrap();
            assert!(store.load("tamper", &context.identity, &catalog).is_err());
        });
    }
    #[test]
    fn unsupported_version_path_catalog_and_author_fail_closed() {
        let (_root, _path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            store
                .save("invalid", &plan, &context.identity, &catalog)
                .unwrap();
            let path = store.file("invalid").unwrap();
            for kind in 0..4 {
                let mut record = store.record(&plan, &context.identity).unwrap();
                match kind {
                    0 => record.version = 2,
                    1 => record.relative = "../QSYS/FIXTURE".into(),
                    2 => record.root_ino += 1,
                    _ => record.author_uid = record.author_uid.wrapping_add(1),
                };
                fs::write(&path, MigrationPlans::bytes(record).unwrap()).unwrap();
                assert!(store.load("invalid", &context.identity, &catalog).is_err());
            }
            for key in ["", "../escape", ".runtime.lock", "with space"] {
                assert!(store.file(key).is_err());
            }
        });
    }
    #[test]
    fn corrupted_existing_plan_is_not_repaired_or_overwritten() {
        let (_root, _path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            store
                .save("broken", &plan, &context.identity, &catalog)
                .unwrap();
            let path = store.file("broken").unwrap();
            let original = String::from_utf8(fs::read(&path).unwrap()).unwrap();
            let duplicated = original.replacen(
                "\"user.l400.auth\":[",
                "\"user.l400.auth\":null,\"user.l400.auth\":[",
                1,
            );
            assert_ne!(duplicated, original);
            fs::write(&path, duplicated).unwrap();
            assert!(store.load("broken", &context.identity, &catalog).is_err());
            fs::write(&path, b"{}").unwrap();
            assert!(store.load("broken", &context.identity, &catalog).is_err());
            assert!(
                store
                    .save("broken", &plan, &context.identity, &catalog)
                    .is_err()
            );
            assert_eq!(fs::read(&path).unwrap(), b"{}");
        });
    }
    #[test]
    fn stale_authorities_or_revocation_prevent_reopen_and_rollback() {
        let (root, path, context, catalog, plan, mut store) = fixture();
        crate::context::with_context(&context, || {
            store
                .save("stale", &plan, &context.identity, &catalog)
                .unwrap();
            plan.apply(root.path(), &context.identity, &catalog)
                .unwrap();
            super::super::fixture_grant(
                root.path(),
                &path,
                context.identity.uid,
                &context.identity.profile,
                Grant::legacy(L400Authority::Exclude),
            )
            .unwrap();
            assert!(store.load("stale", &context.identity, &catalog).is_err());
        });
    }
    #[test]
    fn private_storage_lease_alias_and_directory_checks_are_enforced() {
        let (root, _path, context, catalog, plan, mut store) = fixture();
        assert!(MigrationPlans::open(root.path()).is_err());
        crate::context::with_context(&context, || {
            store
                .save("safe", &plan, &context.identity, &catalog)
                .unwrap();
            let path = store.file("safe").unwrap();
            let alias = store.directory.join("alias.json");
            fs::hard_link(&path, &alias).unwrap();
            assert!(store.load("safe", &context.identity, &catalog).is_err());
            fs::remove_file(&alias).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(store.load("safe", &context.identity, &catalog).is_err());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            fs::set_permissions(&store.directory, fs::Permissions::from_mode(0o777)).unwrap();
            assert!(store.load("safe", &context.identity, &catalog).is_err());
            fs::set_permissions(&store.directory, fs::Permissions::from_mode(0o700)).unwrap();
            fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink(".runtime.lock", &path).unwrap();
            assert!(store.load("safe", &context.identity, &catalog).is_err());
        });
    }
}
