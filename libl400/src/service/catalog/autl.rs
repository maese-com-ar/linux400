//! Reusable authorization lists. A list has no power until an administrator
//! of a specific target explicitly binds it. Every mutation publishes both
//! sides under one catalog intent. The kernel reads the same effective ACL as
//! the service, including explicit exclusions. No peer supplies a UID or path.
pub(crate) mod database;
use super::*;
use crate::auth::{self, GroupAuthorities, L400Authority as Level};
use crate::service::filesystem;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const STATE: &str = "user.l400.autl";
use auth::L400_AUTH_LIST_ATTR as BINDING;
const HEADER: &[u8] = b"L400-AUTL-1\n";
const MAX_ENTRIES: usize = 32;
const MAX_TARGETS: usize = 32;
const MISMATCH: &str = "Authorization list identity or projection changed. Review DSPAUTL.";
type Grants = HashMap<String, Level>;
type Changes = BTreeMap<String, Option<Vec<u8>>>;

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Entry {
    uid: u32,
    authority: String,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Target {
    id: String,
    kind: String,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct State {
    version: u8,
    revision: u64,
    users: BTreeMap<String, Entry>,
    targets: BTreeMap<String, Target>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    pub(super) list: String,
    id: String,
    // Only grants contributed by this list. A private grant, including
    // *EXCLUDE, shadows a list entry for the same person.
    pub(super) applied: BTreeMap<String, String>,
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(failure)
}
fn read<T: Serialize + DeserializeOwned>(path: &Path, key: &str) -> Result<Option<T>> {
    let Some(bytes) = xattr::get(path, key)? else {
        return Ok(None);
    };
    if bytes.len() > 16384 {
        return Err(invalid(MISMATCH));
    }
    let value: T = serde_json::from_slice(&bytes).map_err(|_| invalid(MISMATCH))?;
    if encode(&value)? != bytes {
        return Err(invalid(MISMATCH));
    }
    Ok(Some(value))
}
fn valid_name(name: &str) -> Result<()> {
    if name != name.to_ascii_uppercase() {
        return Err(invalid(MISMATCH));
    }
    object::validate_object_name(name).map_err(failure)
}
fn profile(name: &str) -> Result<u32> {
    valid_name(name)?;
    let (uid, gid) =
        crate::identity::named_account(name)?.ok_or_else(|| invalid("Unknown user profile"))?;
    if crate::identity::account_identity(uid, gid)?.profile != name {
        return Err(invalid("User profile and UID differ"));
    }
    Ok(uid)
}
fn level(value: &str) -> Result<Level> {
    let level: Level = value.parse().map_err(failure)?;
    if level == Level::All || level.to_string() != value {
        return Err(invalid("Use AUT(*USE), AUT(*CHANGE) or AUT(*EXCLUDE)"));
    }
    Ok(level)
}
fn target_path(root: &Path, name: &str, kind: &str) -> Result<PathBuf> {
    let (lib, obj) = name.split_once('/').ok_or_else(|| invalid(MISMATCH))?;
    valid_name(lib)?;
    valid_name(obj)?;
    let path = match kind {
        "*LIB" if lib == "QSYS" && !matches!(obj, "QTEMP" | "QSYS") => root.join(obj),
        "*DTAARA" | "*DTAQ" | "*PGM" | "*FILE" if !matches!(lib, "QTEMP" | "QSYS") => {
            if !std::fs::symlink_metadata(root.join(lib))?.is_dir() {
                return Err(invalid(MISMATCH));
            }
            root.join(lib).join(obj)
        }
        _ => {
            return Err(invalid(
                "Use an ordinary catalog library, data area, data queue, program or source file",
            ));
        }
    };
    if std::fs::symlink_metadata(&path)?.is_symlink()
        || crate::service::authority::active(&path).map_err(failure)?
        || object::describe_object(&path).map_err(failure)?.objtype != kind
    {
        return Err(invalid(MISMATCH));
    }
    Ok(path)
}
struct List {
    name: String,
    path: PathBuf,
    id: String,
    state: State,
}
impl List {
    fn open(root: &Path, name: &str, access: Level) -> Result<Self> {
        valid_name(name)?;
        library_authority("QSYS", Level::Use)?;
        let path = root.join("QSYS").join(name);
        let meta = std::fs::symlink_metadata(&path)?;
        if !meta.is_file()
            || meta.len() != HEADER.len() as u64
            || object::describe_object(&path).map_err(failure)?.objtype != "*AUTL"
        {
            return Err(invalid("Not a managed authorization list"));
        }
        require_filesystem(&path, access)?;
        if std::fs::read(&path)? != HEADER {
            return Err(invalid(MISMATCH));
        }
        let id = filesystem::object_id(&path)?;
        let state = read(&path, STATE)?.unwrap_or_else(|| State {
            version: 1,
            revision: 1,
            users: BTreeMap::new(),
            targets: BTreeMap::new(),
        });
        if state.version != 1
            || state.revision == 0
            || state.users.len() > MAX_ENTRIES
            || state.targets.len() > MAX_TARGETS
        {
            return Err(invalid(MISMATCH));
        }
        for (name, e) in &state.users {
            valid_name(name)?;
            level(&e.authority)?;
        }
        Ok(Self {
            name: name.into(),
            path,
            id,
            state,
        })
    }
    fn check_users(&self) -> Result<()> {
        for (name, entry) in &self.state.users {
            if profile(name)? != entry.uid {
                return Err(invalid(MISMATCH));
            }
        }
        Ok(())
    }
    fn projection(&self, path: &Path, private: &Grants) -> Result<(Grants, Binding)> {
        let owner =
            crate::storage::read_string_attr(path, object::L400_OWNER_ATTR).map_err(failure)?;
        let mut all = private.clone();
        let mut applied = BTreeMap::new();
        for (name, entry) in &self.state.users {
            if !private.contains_key(name) && owner.as_deref() != Some(name.as_str()) {
                all.insert(name.clone(), level(&entry.authority)?);
                applied.insert(name.clone(), entry.authority.clone());
            }
        }
        Ok((
            all,
            Binding {
                list: self.name.clone(),
                id: self.id.clone(),
                applied,
            },
        ))
    }
    fn private(&self, path: &Path, binding: &Binding, mut all: Grants) -> Result<Grants> {
        for (name, rule) in &binding.applied {
            if all.remove(name) != Some(level(rule)?) {
                return Err(invalid(MISMATCH));
            }
        }
        let (_, expected) = self.projection(path, &all)?;
        if *binding != expected {
            return Err(invalid(MISMATCH));
        }
        Ok(all)
    }
    fn target(&self, root: &Path, name: &str) -> Result<PathBuf> {
        let t = self
            .state
            .targets
            .get(name)
            .ok_or_else(|| invalid(MISMATCH))?;
        let path = target_path(root, name, &t.kind)?;
        if filesystem::object_id(&path)? != t.id {
            return Err(invalid(MISMATCH));
        }
        Ok(path)
    }
    fn display(&self) -> Result<CommandOutput> {
        let mut rows = vec![vec![
            Some("AUTL".into()),
            Some(self.name.clone()),
            Some(self.id.clone()),
            None,
            Some(self.state.revision.to_string()),
        ]];
        for (name, e) in &self.state.users {
            rows.push(vec![
                Some("USER".into()),
                Some(name.clone()),
                Some(e.uid.to_string()),
                Some(e.authority.clone()),
                None,
            ]);
        }
        for (name, t) in &self.state.targets {
            rows.push(vec![
                Some(t.kind.clone()),
                Some(name.clone()),
                Some(t.id.clone()),
                None,
                None,
            ]);
        }
        let table = ResultTable {
            columns: ["TYPE", "NAME", "ID", "AUTHORITY", "REVISION"]
                .map(str::to_string)
                .to_vec(),
            rows,
        };
        Ok(CommandOutput {
            message: table.display(),
            tables: vec![table],
        })
    }
    fn save(
        mut self,
        root: &Path,
        command: &str,
        mut actions: Vec<(PathBuf, Changes)>,
    ) -> Result<CommandOutput> {
        self.state.revision = self
            .state
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid(MISMATCH))?;
        let bytes = encode(&self.state)?;
        if bytes.len() > 16384 {
            return Err(invalid("Authorization list capacity exceeded"));
        }
        actions.push((self.path, [(STATE.into(), Some(bytes))].into()));
        filesystem::list_attributes(root, command, actions)?;
        Ok(format!(
            "Authorization list {} revision {} saved",
            self.name, self.state.revision
        )
        .into())
    }
}

/// The object can be accessed without *USE on the list. Read the sealed
/// projection internally and fail closed on stale names, UIDs and links.
pub(crate) fn verify_link(
    path: &Path,
    bytes: &[u8],
    grants: &Grants,
    user: &str,
    uid: Option<u32>,
) -> Result<()> {
    let link: Binding = serde_json::from_slice(bytes).map_err(|_| invalid(MISMATCH))?;
    if encode(&link)? != bytes {
        return Err(invalid(MISMATCH));
    }
    valid_name(&link.list)?;
    let root = object::resolve_l400_root();
    let list = root.join("QSYS").join(&link.list);
    if !std::fs::symlink_metadata(&list)?.is_file()
        || filesystem::object_id(&list)? != link.id
        || xattr::get(&list, "user.l400.objtype")?.as_deref() != Some(b"*AUTL")
    {
        return Err(invalid(MISMATCH));
    }
    let state: State = read(&list, STATE)?.ok_or_else(|| invalid(MISMATCH))?;
    let id = filesystem::object_id(path)?;
    let (name, target) = state
        .targets
        .iter()
        .find(|(_, t)| t.id == id)
        .ok_or_else(|| invalid(MISMATCH))?;
    if state.version != 1 || target_path(&root, name, &target.kind)? != path {
        return Err(invalid(MISMATCH));
    }
    let profile_name = user.to_ascii_uppercase();
    let user = profile_name.as_str();
    if let Some(rule) = link.applied.get(user) {
        let entry = state.users.get(user).ok_or_else(|| invalid(MISMATCH))?;
        if entry.authority != *rule
            || entry.uid != profile(user)?
            || uid.is_some_and(|current| current != entry.uid)
            || grants.get(user) != Some(&level(rule)?)
        {
            return Err(invalid(MISMATCH));
        }
    }
    Ok(())
}

pub(in crate::service) fn check_integrity(path: &Path) -> Result<()> {
    let root = object::resolve_l400_root();
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| invalid(MISMATCH))?;
    let list = List::open(&root, name, Level::Use)?;
    if list.path != path {
        return Err(invalid(MISMATCH));
    }
    list.check_users()?;
    for qualified in list.state.targets.keys() {
        let path = list.target(&root, qualified)?;
        let binding = binding(&path)?.ok_or_else(|| invalid(MISMATCH))?;
        let all = auth::get_object_authorities(&path).map_err(failure)?;
        for (key, bytes) in auth::authority_attributes(&path, &all).map_err(failure)? {
            if xattr::get(&path, &key)?.as_ref() != Some(&bytes) {
                return Err(invalid(MISMATCH));
            }
        }
        list.private(&path, &binding, all)?;
    }
    Ok(())
}

pub(super) fn binding(path: &Path) -> Result<Option<Binding>> {
    read(path, BINDING)
}
fn attributes(
    path: &Path,
    all: &Grants,
    groups: &GroupAuthorities,
    binding: Option<&Binding>,
) -> Result<Changes> {
    let attrs = auth::authority_attributes_with_groups(path, all, groups).map_err(failure)?;
    if attrs[auth::L400_AUTH_ATTR].len() > 4096 {
        return Err(invalid("Authority projection exceeds the kernel buffer"));
    }
    let mut changes: Changes = attrs.into_iter().map(|(k, v)| (k, Some(v))).collect();
    changes.insert(BINDING.into(), binding.map(encode).transpose()?);
    Ok(changes)
}

pub(super) struct Overlay(List);
impl Overlay {
    pub(super) fn begin(path: &Path, name: &str, grants: &mut Grants) -> Result<Option<Self>> {
        let Some(binding) = binding(path)? else {
            return Ok(None);
        };
        let root = object::resolve_l400_root();
        let list = List::open(&root, &binding.list, Level::Use)?;
        if list.target(&root, name)? != path {
            return Err(invalid(MISMATCH));
        }
        list.check_users()?;
        *grants = list.private(path, &binding, std::mem::take(grants))?;
        Ok(Some(Self(list)))
    }
    pub(super) fn changed(
        self,
        path: &Path,
        grants: &Grants,
        groups: &GroupAuthorities,
    ) -> Result<Changes> {
        let (all, binding) = self.0.projection(path, grants)?;
        attributes(path, &all, groups, Some(&binding))
    }
}

pub(super) fn link(
    command: &str,
    fields: &BTreeMap<String, String>,
    name: &str,
    path: &Path,
    all: Grants,
    groups: &GroupAuthorities,
) -> Result<CommandOutput> {
    let attach = command == "GRTOBJAUT";
    if !matches!(command, "GRTOBJAUT" | "RVKOBJAUT")
        || fields.contains_key("USER")
        || fields.contains_key("GROUP")
        || fields
            .get("AUT")
            .is_some_and(|v| !v.eq_ignore_ascii_case(if attach { "*AUTL" } else { "*ALL" }))
    {
        return Err(invalid(
            "AUTL is exclusive with USER and GROUP. Omit AUT for a list.",
        ));
    }
    require_filesystem(path, Level::All)?;
    let root = object::resolve_l400_root();
    let kind = required(fields, "OBJTYPE")?.to_ascii_uppercase();
    if target_path(&root, name, &kind)? != path {
        return Err(invalid(MISMATCH));
    }
    let list_name = required(fields, "AUTL")?.to_ascii_uppercase();
    let mut list = List::open(&root, &list_name, Level::All)?;
    let prior = binding(path)?;
    let changes = if attach {
        if prior.is_some() || list.state.targets.contains_key(name) {
            return Err(invalid("Detach the current authorization list first"));
        }
        if list.state.targets.len() >= MAX_TARGETS {
            return Err(invalid("Too many secured objects"));
        }
        list.check_users()?;
        let (grants, link) = list.projection(path, &all)?;
        list.state.targets.insert(
            name.into(),
            Target {
                id: filesystem::object_id(path)?,
                kind,
            },
        );
        attributes(path, &grants, groups, Some(&link))?
    } else {
        if list.target(&root, name)? != path {
            return Err(invalid(MISMATCH));
        }
        let grants = list.private(path, &prior.ok_or_else(|| invalid(MISMATCH))?, all)?;
        list.state.targets.remove(name);
        attributes(path, &grants, groups, None)?
    };
    list.save(&root, command, vec![(path.to_owned(), changes)])
}

pub(in crate::service) fn handles(command: &str) -> bool {
    matches!(
        command,
        "CRTAUTL" | "DSPAUTL" | "DLTAUTL" | "ADDAUTLE" | "CHGAUTLE" | "RMVAUTLE"
    )
}
pub(super) fn execute(command: &str, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(failure)?;
    let allowed: &[&str] = match command {
        "CRTAUTL" | "DSPAUTL" => &["AUTL"],
        "DLTAUTL" => &["AUTL", "REV", "CONFIRM"],
        "ADDAUTLE" | "CHGAUTLE" => &["AUTL", "USER", "AUT", "REV"],
        "RMVAUTLE" => &["AUTL", "USER", "REV"],
        _ => return Err(invalid("Invalid list operation")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported authorization list parameter"));
    }
    let name = required(&fields, "AUTL")?.to_ascii_uppercase();
    valid_name(&name)?;
    let root = object::resolve_l400_root();
    if command == "CRTAUTL" {
        library_authority("QSYS", Level::All)?;
        filesystem::create_catalog_payload(
            &root,
            &root.join("QSYS").join(&name),
            "*AUTL",
            "AUTL",
            "Authorization list",
            HEADER,
            command,
        )?;
        return Ok(format!("Authorization list {name} created").into());
    }
    if command == "DSPAUTL" {
        return List::open(&root, &name, Level::Use)?.display();
    }
    let mut list = List::open(&root, &name, Level::All)?;
    if fields
        .get("REV")
        .is_some_and(|v| *v != list.state.revision.to_string())
    {
        return Err(invalid("Authorization list changed. Repeat DSPAUTL."));
    }
    if command == "DLTAUTL" {
        library_authority("QSYS", Level::All)?;
        if !list.state.targets.is_empty()
            || !fields.contains_key("REV")
            || !required(&fields, "CONFIRM")?.eq_ignore_ascii_case("*YES")
        {
            return Err(invalid(
                "Detach every object and specify current REV and CONFIRM(*YES)",
            ));
        }
        filesystem::delete_list(&root, &list.path)?;
        return Ok(format!("Authorization list {name} deleted").into());
    }
    let user = required(&fields, "USER")?.to_ascii_uppercase();
    valid_name(&user)?;
    let existing = list.state.users.contains_key(&user);
    if existing == (command == "ADDAUTLE") {
        return Err(invalid(
            "Use ADDAUTLE for a new user and CHGAUTLE or RMVAUTLE for an existing user",
        ));
    }
    let mut prepared = Vec::new();
    // Validate every reverse link before staging the first mutation. Never
    // proceed with just the objects currently visible to the caller.
    for name in list.state.targets.keys() {
        let path = list.target(&root, name)?;
        let prior = binding(&path)?.ok_or_else(|| invalid(MISMATCH))?;
        let all = auth::get_object_authorities(&path).map_err(failure)?;
        let private = list.private(&path, &prior, all)?;
        let groups = auth::get_group_authorities(&path).map_err(failure)?;
        prepared.push((path, private, groups));
    }
    if command == "RMVAUTLE" {
        list.state.users.remove(&user);
    } else {
        let uid = profile(&user)?;
        if list
            .state
            .users
            .get(&user)
            .is_some_and(|entry| entry.uid != uid)
        {
            return Err(invalid(MISMATCH));
        }
        let authority = level(&required(&fields, "AUT")?.to_ascii_uppercase())?.to_string();
        list.state.users.insert(user, Entry { uid, authority });
    }
    if list.state.users.len() > MAX_ENTRIES {
        return Err(invalid("Authorization list is full"));
    }
    list.check_users()?;
    let mut actions = Vec::new();
    for (path, private, groups) in prepared {
        let (grants, link) = list.projection(&path, &private)?;
        let changes = attributes(&path, &grants, &groups, Some(&link))?;
        actions.push((path, changes));
    }
    list.save(&root, command, actions)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::L400_AUTH_ATTR;
    use crate::context::{ExecutionContext, with_context};
    use std::fs;

    fn fixture(test: impl FnOnce(&Path, &L400Identity)) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let identity = L400Identity::from_env();
        let ctx = ExecutionContext {
            root: root.into(),
            identity,
            qtemp: root.join(".jobs/AUTL/qt"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into(), "QSYS".into()],
        };
        with_context(&ctx, || {
            crate::bootstrap_l400_root(root).unwrap();
            filesystem::initialize_retaining(root).unwrap();
            let (uid, gid) = crate::identity::named_account(if ctx.identity.uid == 65534 {
                "root"
            } else {
                "nobody"
            })
            .unwrap()
            .unwrap();
            let peer = crate::identity::account_identity(uid, gid).unwrap();
            for name in ["A", "B"] {
                filesystem::create_catalog_payload(
                    root,
                    &root.join("QGPL").join(name),
                    "*DTAARA",
                    "DTAARA",
                    "area",
                    b"",
                    "CRTDTAARA",
                )
                .unwrap();
            }
            execute("CRTAUTL", "AUTL(SALES)").unwrap();
            test(root, &peer)
        })
    }
    fn change(command: &str, who: &L400Identity, auth: &str) -> Result<CommandOutput> {
        execute(
            command,
            &format!("AUTL(SALES) USER({}) {auth}", who.profile),
        )
    }
    fn connect(verb: &str, name: &str) -> Result<CommandOutput> {
        super::super::filesystem_authority(
            verb,
            &format!("OBJ(QGPL/{name}) OBJTYPE(*DTAARA) AUTL(SALES)"),
        )
    }
    #[test]
    fn list_updates_revoke_both_objects_preserve_private_exclusion_and_remove_projection() {
        fixture(|root, peer| {
            let a = root.join("QGPL/A");
            let b = root.join("QGPL/B");
            let grants =
                |path: &Path| check_authority_for_identity(path, peer, Level::Change).unwrap();
            change("ADDAUTLE", peer, "AUT(*CHANGE) REV(1)").unwrap();
            assert!(change("ADDAUTLE", peer, "AUT(*USE)").is_err());
            for name in ["A", "B"] {
                connect("GRTOBJAUT", name).unwrap();
            }
            assert!(grants(&a) && grants(&b));
            let mut forged = peer.clone();
            forged.uid = peer.uid.wrapping_add(1);
            assert!(check_authority_for_identity(&a, &forged, Level::Use).is_err());
            assert!(
                crate::service::authority::permits(
                    &a,
                    &forged,
                    crate::auth_granular::Operation::Read
                )
                .is_err()
            );
            assert!(
                crate::service::authority::permits(&a, peer, crate::auth_granular::Operation::Read)
                    .unwrap()
            );
            check_integrity(&root.join("QSYS/SALES")).unwrap();
            let acl = String::from_utf8(xattr::get(&b, L400_AUTH_ATTR).unwrap().unwrap()).unwrap();
            assert!(acl.contains(&format!("UID:{}:*CHANGE", peer.uid)));
            let prior = format!("OBJ(QGPL/A) OBJTYPE(*DTAARA) USER({})", peer.profile);
            super::super::filesystem_authority("GRTOBJAUT", &format!("{prior} AUT(*EXCLUDE)"))
                .unwrap();
            assert!(!grants(&a) && grants(&b));
            assert!(execute("DLTAUTL", "AUTL(SALES) REV(4) CONFIRM(*YES)").is_err());
            assert!(change("CHGAUTLE", peer, "AUT(*USE) REV(3)").is_err());
            change("CHGAUTLE", peer, "AUT(*USE) REV(4)").unwrap();
            assert!(!grants(&a) && !grants(&b));
            assert!(!check_authority_for_identity(&a, peer, Level::Use).unwrap());
            super::super::filesystem_authority("RVKOBJAUT", &format!("{prior} AUT(*ALL)")).unwrap();
            assert!(check_authority_for_identity(&a, peer, Level::Use).unwrap());
            change("RMVAUTLE", peer, "REV(5)").unwrap();
            assert!(!check_authority_for_identity(&a, peer, Level::Use).unwrap());
            for name in ["A", "B"] {
                connect("RVKOBJAUT", name).unwrap();
                let path = root.join("QGPL").join(name);
                assert!(binding(&path).unwrap().is_none());
                assert!(
                    !auth::get_object_authorities(&path)
                        .unwrap()
                        .contains_key(&peer.profile)
                );
            }
            execute("DLTAUTL", "AUTL(SALES) REV(8) CONFIRM(*YES)").unwrap();
            assert!(!root.join("QSYS/SALES").exists());
        });
    }
    #[test]
    fn stale_or_replaced_target_rejects_every_change_before_any_projection() {
        fixture(|root, peer| {
            change("ADDAUTLE", peer, "AUT(*USE)").unwrap();
            for name in ["A", "B"] {
                connect("GRTOBJAUT", name).unwrap();
            }
            let a = root.join("QGPL/A");
            let b = root.join("QGPL/B");
            let before = xattr::get(&a, L400_AUTH_ATTR).unwrap();
            let list = root.join("QSYS/SALES");
            let state = xattr::get(&list, STATE).unwrap();
            assert!(auth::grant_object_authority(&a, &peer.profile, Level::Change).is_err());
            assert!(filesystem::move_or_delete(root, &a, None).is_err());
            fs::rename(&b, root.join("QGPL/C")).unwrap();
            fs::write(&b, b"other").unwrap();
            assert!(check_integrity(&list).is_err());
            assert!(change("CHGAUTLE", peer, "AUT(*CHANGE)").is_err());
            assert_eq!(before, xattr::get(&a, L400_AUTH_ATTR).unwrap());
            assert_eq!(state, xattr::get(&list, STATE).unwrap());
            assert!(!filesystem::pending(root).unwrap());
            xattr::set(&a, BINDING, b"{malformed").unwrap();
            assert!(check_authority_for_identity(&a, peer, Level::Use).is_err());
        });
    }
    #[test]
    fn reject_physical_names_aliases_unsupported_parameters_and_bootstrap_markers() {
        fixture(|_, peer| {
            for args in [
                "AUTL(../A)",
                "AUTL(QSYS/NAME)",
                "AUTL(SALES) AUTL(SALES)",
                "AUTL(QPGMRAUT)",
                "AUTL(SALES) REV(1)",
            ] {
                assert!(execute("DSPAUTL", args).is_err());
            }
            for value in [
                "AUT(*ALL)",
                "AUT(*USE) REV(0)",
                "AUT(*USE) UID(0)",
                "AUT(*USE) GROUP(ROOT)",
                "AUT(*USE) AUT(*CHANGE)",
            ] {
                assert!(change("ADDAUTLE", peer, value).is_err());
            }
            assert!(execute("DLTAUTL", "AUTL(SALES) CONFIRM(*YES)").is_err());
        })
    }
}
