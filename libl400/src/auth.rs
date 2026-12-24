use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum AuthError {
    #[error("Object error: {0}")]
    Object(#[from] crate::object::ObjectError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid authority: {0}")]
    InvalidAuthority(String),
    #[error("Invalid authorization data: {0}")]
    InvalidManifest(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum L400Authority {
    Use,
    Change,
    All,
    Exclude,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum L400Operation {
    Read,
    Change,
    Execute,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L400Identity {
    pub profile: String,
    pub uid: u32,
    pub owner: String,
    pub groups: Vec<String>,
    pub group_ids: Vec<u32>,
}

impl L400Identity {
    /// Retained API name; credentials are derived from the OS, not the environment.
    pub fn from_env() -> Self {
        if let Some(context) = crate::context::current() {
            return context.identity;
        }
        let profile = crate::audit::current_l400_user();
        let groups = crate::identity::current_groups();
        let group_ids = crate::identity::current_group_ids();
        let profile = if groups.is_ok() && group_ids.is_ok() {
            profile
        } else {
            String::new()
        };
        Self {
            owner: profile.clone(),
            profile,
            uid: unsafe { libc::geteuid() },
            groups: groups.unwrap_or_default(),
            group_ids: group_ids.unwrap_or_default(),
        }
    }
}

impl std::fmt::Display for L400Operation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            L400Operation::Read => write!(f, "READ"),
            L400Operation::Change => write!(f, "CHANGE"),
            L400Operation::Execute => write!(f, "EXECUTE"),
            L400Operation::Admin => write!(f, "ADMIN"),
        }
    }
}

impl std::fmt::Display for L400Authority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            L400Authority::Use => write!(f, "*USE"),
            L400Authority::Change => write!(f, "*CHANGE"),
            L400Authority::All => write!(f, "*ALL"),
            L400Authority::Exclude => write!(f, "*EXCLUDE"),
        }
    }
}

impl std::str::FromStr for L400Authority {
    type Err = AuthError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_uppercase().as_str() {
            "*USE" | "USE" => Ok(L400Authority::Use),
            "*CHANGE" | "CHANGE" => Ok(L400Authority::Change),
            "*ALL" | "ALL" => Ok(L400Authority::All),
            "*EXCLUDE" | "EXCLUDE" => Ok(L400Authority::Exclude),
            _ => Err(AuthError::InvalidAuthority(s.to_string())),
        }
    }
}

/// UID of the account represented by a profile, independent of its object owner.
pub const L400_PROFILE_UID_ATTR: &str = "user.l400.usrprf.uid";

pub const L400_AUTH_ATTR: &str = "user.l400.auth";
pub const L400_AUTH_VERSION_ATTR: &str = "user.l400.auth.version";
pub const L400_AUTH_MANIFEST_ATTR: &str = "user.l400.auth.manifest";
pub const L400_AUTH_MANIFEST_VERSION: u32 = 2;

pub(crate) const L400_AUTH_LIST_ATTR: &str = "user.l400.auth.autl";
pub const L400_GROUP_AUTH_ATTR: &str = "user.l400.auth.groups";
pub const MAX_GROUP_AUTHORITIES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroupGrant {
    pub profile: String,
    pub authority: L400Authority,
}
pub(crate) type GroupAuthorities = std::collections::BTreeMap<u32, GroupGrant>;
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupDocument {
    version: u32,
    entries: Vec<GroupEntry>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupEntry {
    gid: u32,
    profile: String,
    authority: String,
}

pub(crate) fn encode_groups(groups: &GroupAuthorities) -> Result<Vec<u8>, AuthError> {
    if groups.len() > MAX_GROUP_AUTHORITIES {
        return Err(AuthError::InvalidManifest(
            "Too many group authorities".into(),
        ));
    }
    for grant in groups.values() {
        validate_profile(&grant.profile)?;
        if grant.profile.starts_with('*') || grant.profile != grant.profile.to_uppercase() {
            return Err(AuthError::InvalidManifest("Invalid group label".into()));
        }
    }
    serde_json::to_vec(&GroupDocument {
        version: 1,
        entries: groups
            .iter()
            .map(|(gid, grant)| GroupEntry {
                gid: *gid,
                profile: grant.profile.clone(),
                authority: grant.authority.to_string(),
            })
            .collect(),
    })
    .map_err(|e| AuthError::InvalidManifest(e.to_string()))
}

pub(crate) fn get_group_authorities(path: &Path) -> Result<GroupAuthorities, AuthError> {
    let raw = xattr::get(path, L400_GROUP_AUTH_ATTR)?;
    let flat = xattr::get(path, L400_AUTH_ATTR)?.unwrap_or_default();
    let text = std::str::from_utf8(&flat)
        .map_err(|_| AuthError::InvalidManifest("Invalid flat authority encoding".into()))?;
    let projection = text
        .split(',')
        .filter(|entry| entry.starts_with("GID:"))
        .collect::<Vec<_>>();
    let version = xattr::get(path, L400_AUTH_VERSION_ATTR)?;
    let Some(raw) = raw else {
        if !projection.is_empty() || version.as_deref() == Some(b"3") {
            return Err(AuthError::InvalidManifest(
                "Missing typed group metadata".into(),
            ));
        }
        return Ok(GroupAuthorities::new());
    };
    if raw.len() > 32768 || version.as_deref() != Some(b"3") {
        return Err(AuthError::InvalidManifest(
            "Invalid group metadata version or size".into(),
        ));
    }
    let document: GroupDocument =
        serde_json::from_slice(&raw).map_err(|e| AuthError::InvalidManifest(e.to_string()))?;
    if document.version != 1 || document.entries.len() > MAX_GROUP_AUTHORITIES {
        return Err(AuthError::InvalidManifest(
            "Unsupported group document".into(),
        ));
    }
    let mut groups = GroupAuthorities::new();
    for entry in document.entries {
        if groups
            .insert(
                entry.gid,
                GroupGrant {
                    profile: entry.profile,
                    authority: entry.authority.parse()?,
                },
            )
            .is_some()
        {
            return Err(AuthError::InvalidManifest("Duplicate group ID".into()));
        }
    }
    encode_groups(&groups)?;
    let expected = groups
        .iter()
        .map(|(gid, g)| format!("GID:{gid}:{}", g.authority))
        .collect::<Vec<_>>();
    if projection != expected {
        return Err(AuthError::InvalidManifest(
            "Group metadata and flat projection differ".into(),
        ));
    }
    Ok(groups)
}

/// Lee las autorizaciones de un objeto (formato "USER:PERM,PUBLIC:PERM")
pub fn get_object_authorities(path: &Path) -> Result<HashMap<String, L400Authority>, AuthError> {
    if crate::service::authority::active(path)? {
        return Err(AuthError::InvalidManifest(
            "Granular authorities require the typed evaluator; legacy mutation is denied".into(),
        ));
    }
    let mut auths = HashMap::new();
    if let Some(raw) = xattr::get(path, L400_AUTH_ATTR)? {
        let text = std::str::from_utf8(&raw)
            .map_err(|_| AuthError::InvalidManifest("non-UTF-8 authority data".into()))?;
        if text.is_empty() {
            return Ok(auths);
        }
        for entry in text.split(',') {
            // UID entries are a derived kernel projection, not profile names.
            if let Some(derived) = entry
                .strip_prefix("UID:")
                .or_else(|| entry.strip_prefix("GID:"))
            {
                let (uid, permission) = derived
                    .split_once(':')
                    .ok_or_else(|| AuthError::InvalidManifest(entry.into()))?;
                uid.parse::<u32>()
                    .map_err(|_| AuthError::InvalidManifest(entry.into()))?;
                permission.parse::<L400Authority>()?;
                continue;
            }
            let (profile, permission) = entry
                .split_once(':')
                .ok_or_else(|| AuthError::InvalidManifest(entry.into()))?;
            validate_profile(profile)?;
            if auths
                .insert(profile.to_uppercase(), permission.parse()?)
                .is_some()
            {
                return Err(AuthError::InvalidManifest("duplicate profile".into()));
            }
        }
    }
    Ok(auths)
}

fn validate_profile(profile: &str) -> Result<(), AuthError> {
    if profile == "*PUBLIC" {
        return Ok(());
    }
    crate::object::validate_object_name(profile)?;
    Ok(())
}

/// Guarda las autorizaciones en un objeto
pub fn set_object_authorities(
    path: &Path,
    auths: &HashMap<String, L400Authority>,
) -> Result<(), AuthError> {
    if xattr::get(path, L400_AUTH_LIST_ATTR)?.is_some() {
        return Err(AuthError::InvalidManifest(
            "Use service authority commands for a list-bound object".into(),
        ));
    }
    for (name, value) in authority_attributes(path, auths)? {
        xattr::set(path, name, &value)?;
    }
    Ok(())
}

pub(crate) fn authority_attributes(
    path: &Path,
    auths: &HashMap<String, L400Authority>,
) -> Result<std::collections::BTreeMap<String, Vec<u8>>, AuthError> {
    let groups = get_group_authorities(path)?;
    authority_attributes_with_groups(path, auths, &groups)
}

pub(crate) fn authority_attributes_with_groups(
    path: &Path,
    auths: &HashMap<String, L400Authority>,
    groups: &GroupAuthorities,
) -> Result<std::collections::BTreeMap<String, Vec<u8>>, AuthError> {
    if crate::service::authority::active(path)? {
        return Err(AuthError::InvalidManifest(
            "Cannot overwrite active granular authorities with legacy grants".into(),
        ));
    }
    for profile in auths.keys() {
        validate_profile(profile)?;
    }
    let mut entries = auths.iter().collect::<Vec<_>>();
    entries.sort_by(
        |(left, _), (right, _)| match (*left == "*PUBLIC", *right == "*PUBLIC") {
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            _ => left.cmp(right),
        },
    );

    let mut parts = Vec::new();
    for (user, perm) in entries {
        parts.push(format!("{}:{}", user, perm));
        if let Some(uid) = uid_for_profile(path, user)? {
            parts.push(format!("UID:{}:{}", uid, perm));
        }
    }
    for (gid, grant) in groups {
        parts.push(format!("GID:{gid}:{}", grant.authority));
    }
    let version = if !groups.is_empty()
        || xattr::get(path, L400_AUTH_VERSION_ATTR)?.as_deref() == Some(b"3")
    {
        3
    } else {
        L400_AUTH_MANIFEST_VERSION
    };
    let serialized = parts.join(",");
    let mut attributes: std::collections::BTreeMap<String, Vec<u8>> = [
        (L400_AUTH_ATTR.into(), serialized.clone().into_bytes()),
        (
            L400_AUTH_VERSION_ATTR.into(),
            version.to_string().into_bytes(),
        ),
        (
            L400_AUTH_MANIFEST_ATTR.into(),
            build_auth_manifest(path, auths, groups, version, &serialized)?.into_bytes(),
        ),
    ]
    .into();
    if version == 3 {
        attributes.insert(L400_GROUP_AUTH_ATTR.into(), encode_groups(groups)?);
    }
    Ok(attributes)
}

pub(crate) fn build_auth_manifest(
    path: &Path,
    auths: &HashMap<String, L400Authority>,
    groups: &GroupAuthorities,
    version: u32,
    serialized: &str,
) -> Result<String, AuthError> {
    let mut entries = Vec::new();
    for (profile, authority) in auths {
        let origin = if profile == "*PUBLIC" {
            "public"
        } else {
            "explicit"
        };
        let uid = uid_for_profile(path, profile)?.unwrap_or_else(|| "-".to_string());
        entries.push(format!("{profile}:{uid}:{authority}:{origin}"));
    }
    for (gid, grant) in groups {
        entries.push(format!("{}:{gid}:{}:group", grant.profile, grant.authority));
    }
    entries.sort();
    Ok(format!(
        "version={};entries={};flat={serialized}",
        version,
        entries.join(",")
    ))
}

pub(crate) fn uid_for_profile(
    object_path: &Path,
    profile: &str,
) -> Result<Option<String>, AuthError> {
    let profile = profile.trim().to_uppercase();
    if profile.is_empty() || profile.starts_with('*') || profile.starts_with("UID:") {
        return Ok(None);
    }

    if let Some((uid, _)) = crate::identity::named_account(&profile)? {
        return Ok(Some(uid.to_string()));
    }
    let root = object_path
        .ancestors()
        .find(|candidate| candidate.join("QSYS").exists())
        .map(Path::to_path_buf)
        .unwrap_or_else(crate::object::resolve_l400_root);
    let profile_path = root.join("QSYS").join(&profile);
    if !profile_path.exists() {
        return Ok(None);
    }
    let Some(raw) = xattr::get(&profile_path, L400_PROFILE_UID_ATTR)? else {
        return Ok(None);
    };
    let Ok(uid) = String::from_utf8(raw) else {
        return Ok(None);
    };
    Ok(uid.trim().parse::<u32>().ok().map(|uid| uid.to_string()))
}

/// Otorga un permiso específico a un usuario sobre un objeto
pub fn grant_object_authority(
    path: &Path,
    user: &str,
    authority: L400Authority,
) -> Result<(), AuthError> {
    let mut auths = get_object_authorities(path)?;
    validate_profile(user)?;
    auths.insert(user.to_uppercase(), authority);
    set_object_authorities(path, &auths)?;
    Ok(())
}

/// Revoca los permisos específicos de un usuario sobre un objeto
pub fn revoke_object_authority(path: &Path, user: &str) -> Result<(), AuthError> {
    let mut auths = get_object_authorities(path)?;
    validate_profile(user)?;
    if auths.remove(&user.to_uppercase()).is_some() {
        set_object_authorities(path, &auths)?;
    }
    Ok(())
}

/// Chequea si un usuario tiene al menos el permiso requerido
pub fn check_authority(
    path: &Path,
    user: &str,
    required: L400Authority,
) -> Result<bool, AuthError> {
    check_authority_with_groups(path, user, None, &[], required)
}

pub fn check_authority_for_identity(
    path: &Path,
    identity: &L400Identity,
    required: L400Authority,
) -> Result<bool, AuthError> {
    if identity.profile.is_empty() {
        return Ok(false);
    }
    if crate::service::authority::active(path)? {
        return crate::service::authority::legacy(path, identity, required);
    }
    check_authority_with_groups(
        path,
        &identity.profile,
        Some(identity.uid),
        &identity.group_ids,
        required,
    )
}

fn check_authority_with_groups(
    path: &Path,
    user: &str,
    uid: Option<u32>,
    groups: &[u32],
    required: L400Authority,
) -> Result<bool, AuthError> {
    let auths = get_object_authorities(path)?;
    let group_grants = get_group_authorities(path)?;

    let owner = xattr::get(path, crate::object::L400_OWNER_ATTR)?
        .map(|raw| {
            String::from_utf8(raw)
                .map_err(|_| AuthError::InvalidManifest("Invalid owner profile".into()))
        })
        .transpose()?
        .is_some_and(|owner| owner.eq_ignore_ascii_case(user));
    if !owner && let Some(bytes) = xattr::get(path, L400_AUTH_LIST_ATTR)? {
        crate::service::catalog::autl::verify_link(path, &bytes, &auths, user, uid)
            .map_err(|err| AuthError::InvalidManifest(err.to_string()))?;
    }
    let result = effective_authority(
        owner,
        auths.get(&user.to_uppercase()).copied(),
        groups
            .iter()
            .filter_map(|gid| group_grants.get(gid).map(|grant| grant.authority)),
        auths.get("*PUBLIC").copied(),
    );
    Ok(result != L400Authority::Exclude && auth_level(result) >= auth_level(required))
}

pub(crate) fn effective_authority(
    owner: bool,
    private: Option<L400Authority>,
    groups: impl Iterator<Item = L400Authority>,
    public: Option<L400Authority>,
) -> L400Authority {
    if owner {
        return L400Authority::All;
    }
    private
        .or_else(|| groups.max_by_key(|authority| auth_level(*authority)))
        .or(public)
        .unwrap_or(L400Authority::Exclude)
}

pub fn required_authority_for_operation(operation: L400Operation) -> L400Authority {
    match operation {
        L400Operation::Read | L400Operation::Execute => L400Authority::Use,
        L400Operation::Change => L400Authority::Change,
        L400Operation::Admin => L400Authority::All,
    }
}

pub fn required_operation_for_command(command: &str) -> L400Operation {
    match command.trim().to_uppercase().as_str() {
        "CALL" => L400Operation::Execute,
        "DSPOBJ" | "DSPOBJAUT" | "DSPPFM" | "DSPDTAQ" | "WRKOBJ" | "WRKLIB" => L400Operation::Read,
        "GRTOBJAUT" | "RVKOBJAUT" | "CHGOBJD" | "DLTOBJ" | "CLRPFM" => L400Operation::Admin,
        "WRTPFM" | "SNDDTAQ" | "RCVDTAQ" | "CPYOBJ" => L400Operation::Change,
        "CRTUSRPRF" | "CHGUSRPRF" | "DLTUSRPRF" => L400Operation::Admin,
        "DSPUSRPRF" | "WRKUSRPRF" => L400Operation::Read,
        "CRTJOBQ" | "DLTJOBQ" | "HLDJOBQ" | "RLSJOBQ" => L400Operation::Admin,
        "WRKJOBQ" | "WRKACTJOB" | "WRKJOB" => L400Operation::Read,
        "CRTOUTQ" | "DLTOUTQ" | "HLDOUTQ" | "RLSOUTQ" => L400Operation::Admin,
        "WRKOUTQ" | "DSPOUTQ" | "WRKSPLF" => L400Operation::Read,
        "HLDSPOOL" | "RLSSPOOL" | "DLTSPLF" => L400Operation::Change,
        _ => L400Operation::Read,
    }
}

pub fn check_command_authority(path: &Path, user: &str, command: &str) -> Result<bool, AuthError> {
    let operation = required_operation_for_command(command);
    let identity = L400Identity {
        profile: user.trim().to_uppercase(),
        uid: unsafe { libc::geteuid() },
        owner: user.trim().to_uppercase(),
        group_ids: if user.eq_ignore_ascii_case(&crate::identity::current_profile()) {
            crate::identity::current_group_ids()?
        } else {
            Vec::new()
        },
        // This API evaluates a named profile. Only attach OS groups when the
        // requested profile is the effective process identity.
        groups: if user.eq_ignore_ascii_case(&crate::identity::current_profile()) {
            crate::identity::current_groups()?
        } else {
            Vec::new()
        },
    };
    let allowed =
        check_authority_for_identity(path, &identity, required_authority_for_operation(operation))?;
    if !allowed {
        let _ = crate::audit::audit_event(
            "AUTH_DENIED",
            user,
            path,
            &format!("source=runtime command={} operation={}", command, operation),
        );
    }
    Ok(allowed)
}

pub fn authority_matrix_rows() -> Vec<(&'static str, L400Operation, L400Authority)> {
    vec![
        ("CALL", L400Operation::Execute, L400Authority::Use),
        ("DSPOBJD/DSPOBJAUT", L400Operation::Read, L400Authority::Use),
        ("WRKOBJ/WRKLIB", L400Operation::Read, L400Authority::Use),
        ("DSPPFM/DSPDTAQ", L400Operation::Read, L400Authority::Use),
        (
            "WRTPFM/SNDDTAQ/RCVDTAQ",
            L400Operation::Change,
            L400Authority::Change,
        ),
        ("CPYOBJ", L400Operation::Change, L400Authority::Change),
        (
            "GRTOBJAUT/RVKOBJAUT",
            L400Operation::Admin,
            L400Authority::All,
        ),
        (
            "CHGOBJD/DLTOBJ/CLRPFM",
            L400Operation::Admin,
            L400Authority::All,
        ),
    ]
}

pub(crate) fn auth_level(auth: L400Authority) -> u8 {
    match auth {
        L400Authority::Exclude => 0,
        L400Authority::Use => 1,
        L400Authority::Change => 2,
        L400Authority::All => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::{catalog_object, create_library, create_object_with_metadata};

    #[test]
    fn public_exclude_denies_call_authority() {
        let root = tempfile::tempdir().expect("tempdir");
        let lib = create_library(root.path(), "QGPL").expect("create library");
        let pgm = lib.join("HELLO");
        std::fs::write(&pgm, "#!/bin/sh\nexit 0\n").expect("write pgm");
        catalog_object(&pgm, "*PGM", Some("CL"), Some("test")).expect("catalog pgm");
        grant_object_authority(&pgm, "*PUBLIC", L400Authority::Exclude).expect("grant exclude");

        assert!(!check_command_authority(&pgm, "QPGMR", "CALL").expect("check authority"));
    }

    #[test]
    fn explicit_user_use_allows_call_when_public_missing() {
        let root = tempfile::tempdir().expect("tempdir");
        let lib = create_library(root.path(), "QGPL").expect("create library");
        let pgm = lib.join("HELLO");
        std::fs::write(&pgm, "#!/bin/sh\nexit 0\n").expect("write pgm");
        catalog_object(&pgm, "*PGM", Some("CL"), Some("test")).expect("catalog pgm");
        grant_object_authority(&pgm, "QPGMR", L400Authority::Use).expect("grant use");

        assert!(check_command_authority(&pgm, "QPGMR", "CALL").expect("check authority"));
    }

    #[test]
    fn grant_profile_authority_writes_uid_entry_for_ebpf() {
        let root = tempfile::tempdir().expect("tempdir");
        let qsys = root.path().join("QSYS");
        std::fs::create_dir_all(&qsys).expect("create qsys dir");
        catalog_object(&qsys, "*LIB", Some("LIB"), Some("System library")).expect("catalog qsys");
        create_object_with_metadata(&qsys, "QPGMR", "*USRPRF", Some("USRPRF"), Some("profile"))
            .expect("create profile");
        let lib = root.path().join("QGPL");
        std::fs::create_dir_all(&lib).expect("create qgpl dir");
        catalog_object(&lib, "*LIB", Some("LIB"), Some("General library")).expect("catalog qgpl");
        let pgm = lib.join("HELLO");
        std::fs::write(&pgm, "#!/bin/sh\nexit 0\n").expect("write pgm");
        catalog_object(&pgm, "*PGM", Some("CL"), Some("test")).expect("catalog pgm");

        grant_object_authority(&pgm, "QPGMR", L400Authority::Use).expect("unbound grant");
        let unbound = xattr::get(&pgm, L400_AUTH_ATTR).unwrap().unwrap();
        assert!(!String::from_utf8(unbound).unwrap().contains("UID:"));
        xattr::set(qsys.join("QPGMR"), L400_PROFILE_UID_ATTR, b"12345").unwrap();
        grant_object_authority(&pgm, "*PUBLIC", L400Authority::Exclude).expect("grant exclude");
        grant_object_authority(&pgm, "QPGMR", L400Authority::Use).expect("grant use");

        let auth = xattr::get(&pgm, L400_AUTH_ATTR)
            .expect("auth attr")
            .expect("auth present");
        let auth = String::from_utf8(auth).expect("auth utf8");
        assert!(auth.contains("QPGMR:*USE"));
        assert!(auth.contains("UID:12345:*USE"));
    }

    #[test]
    fn typed_group_authority_is_distinct_from_a_same_named_user() {
        let root = tempfile::tempdir().expect("tempdir");
        let lib = create_library(root.path(), "QGPL").expect("create library");
        let file = lib.join("DATA");
        std::fs::write(&file, "data").expect("write file");
        catalog_object(&file, "*FILE", Some("PF"), Some("test")).expect("catalog file");
        grant_object_authority(&file, "*PUBLIC", L400Authority::Exclude).unwrap();
        grant_object_authority(&file, "DEVGRP", L400Authority::Use).expect("grant group use");

        let version = xattr::get(&file, L400_AUTH_VERSION_ATTR)
            .expect("version attr")
            .expect("version present");
        let manifest = xattr::get(&file, L400_AUTH_MANIFEST_ATTR)
            .expect("manifest attr")
            .expect("manifest present");
        assert_eq!(
            String::from_utf8(version).unwrap(),
            L400_AUTH_MANIFEST_VERSION.to_string()
        );
        let manifest = String::from_utf8(manifest).unwrap();
        assert!(manifest.contains("version=2"));
        assert!(manifest.contains("DEVGRP:-:*USE:explicit"));
        assert!(manifest.contains("flat=DEVGRP:*USE"));

        let identity = L400Identity {
            profile: "QUSER".to_string(),
            uid: 1000,
            owner: "QUSER".to_string(),
            groups: vec!["DEVGRP".to_string()],
            group_ids: vec![42],
        };
        assert!(!check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        let mut groups: GroupAuthorities = [(
            42,
            GroupGrant {
                profile: "DEVGRP".into(),
                authority: L400Authority::Use,
            },
        )]
        .into();
        let store = |groups: &GroupAuthorities| {
            let users = get_object_authorities(&file).unwrap();
            for (key, value) in authority_attributes_with_groups(&file, &users, groups).unwrap() {
                xattr::set(&file, key, &value).unwrap();
            }
        };
        store(&groups);
        assert!(check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        assert_eq!(
            xattr::get(&file, L400_AUTH_VERSION_ATTR).unwrap().unwrap(),
            b"3"
        );
        grant_object_authority(&file, "QUSER", L400Authority::Exclude).unwrap();
        assert!(!check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        revoke_object_authority(&file, "QUSER").unwrap();
        assert!(check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        groups.get_mut(&42).unwrap().authority = L400Authority::Exclude;
        store(&groups);
        grant_object_authority(&file, "*PUBLIC", L400Authority::Use).unwrap();
        assert!(!check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        groups.insert(
            43,
            GroupGrant {
                profile: "SECONDGRP".into(),
                authority: L400Authority::Change,
            },
        );
        store(&groups);
        let mut combined = identity.clone();
        combined.group_ids.push(43);
        assert!(check_authority_for_identity(&file, &combined, L400Authority::Change).unwrap());
        let mut name_only = identity.clone();
        name_only.group_ids.clear();
        grant_object_authority(&file, "*PUBLIC", L400Authority::Exclude).unwrap();
        assert!(!check_authority_for_identity(&file, &name_only, L400Authority::Use).unwrap());
        grant_object_authority(&file, "*PUBLIC", L400Authority::Use).unwrap();
        groups.clear();
        store(&groups);
        assert!(check_authority_for_identity(&file, &identity, L400Authority::Use).unwrap());
        assert_eq!(
            xattr::get(&file, L400_AUTH_VERSION_ATTR).unwrap().unwrap(),
            b"3"
        );
    }

    #[test]
    fn invalid_group_documents_and_projections_fail_closed() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("OBJECT");
        std::fs::write(&file, b"data").unwrap();
        catalog_object(&file, "*PGM", Some("ELF"), None).unwrap();
        xattr::set(&file, L400_AUTH_VERSION_ATTR, b"3").unwrap();
        xattr::set(&file, L400_AUTH_ATTR, b"*PUBLIC:*ALL,GID:42:*USE").unwrap();
        assert!(get_group_authorities(&file).is_err());
        let valid =
            br#"{"version":1,"entries":[{"gid":42,"profile":"DEVGRP","authority":"*USE"}]}"#;
        for invalid in [br#"{"version":99,"entries":[]}"#.as_slice(),br#"{"version":1,"entries":[{"gid":42,"profile":"DEVGRP","authority":"*ALL"}]}"#.as_slice(),br#"{"version":1,"entries":[{"gid":42,"profile":"DEVGRP","authority":"*USE"},{"gid":42,"profile":"ALIAS","authority":"*USE"}]}"#.as_slice(),br#"{"version":1,"entries":[],"unknown":true}"#.as_slice(),br#"{"version":1,"entries":[{"gid":42,"profile":"*PUBLIC","authority":"*USE"}]}"#.as_slice()] {
            xattr::set(&file,L400_GROUP_AUTH_ATTR,invalid).unwrap();
            assert!(check_authority(&file,"ANYUSER",L400Authority::Use).is_err());
        }
        xattr::set(&file, L400_GROUP_AUTH_ATTR, valid).unwrap();
        assert_eq!(get_group_authorities(&file).unwrap().len(), 1);
        xattr::set(&file, L400_AUTH_VERSION_ATTR, b"2").unwrap();
        assert!(get_group_authorities(&file).is_err());
    }

    #[test]
    fn owner_authority_allows_runtime_operation_when_public_excluded() {
        let root = tempfile::tempdir().expect("tempdir");
        let lib = create_library(root.path(), "QGPL").expect("create library");
        let file = lib.join("OWNED");
        std::fs::write(&file, "data").expect("write file");
        catalog_object(&file, "*FILE", Some("PF"), Some("test")).expect("catalog file");
        xattr::set(&file, crate::object::L400_OWNER_ATTR, b"QOWNER").expect("owner attr");
        grant_object_authority(&file, "*PUBLIC", L400Authority::Exclude).expect("grant exclude");

        let identity = L400Identity {
            profile: "QOWNER".to_string(),
            uid: 1000,
            owner: "QOWNER".to_string(),
            groups: Vec::new(),
            group_ids: Vec::new(),
        };
        assert!(
            check_authority_for_identity(&file, &identity, L400Authority::Change)
                .expect("check owner authority")
        );
    }
    #[test]
    fn malformed_authority_metadata_fails_closed() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("DATA");
        std::fs::write(&file, "").unwrap();
        for raw in [
            "QUSER:*USE,broken,*PUBLIC:*ALL",
            "QUSER:*USE,QUSER:*ALL",
            "UID:x:*ALL",
            "../OTHER:*ALL",
        ] {
            xattr::set(&file, L400_AUTH_ATTR, raw.as_bytes()).unwrap();
            assert!(check_authority(&file, "QUSER", L400Authority::Use).is_err());
        }
        xattr::set(&file, L400_AUTH_ATTR, &[0xff]).unwrap();
        assert!(get_object_authorities(&file).is_err());
    }
}
