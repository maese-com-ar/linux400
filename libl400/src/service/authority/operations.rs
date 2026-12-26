//! Administrative inspection and immutable representation proposals. No activation.
use super::{
    ATTR, Document, Grant, Migration, MigrationPlans, active, authenticated, digest, invalid, load,
    permits, snapshot,
};
use crate::service::{Response, ResultTable, Session, kernel_guard::KernelGuard};
use crate::{
    auth::{self, L400Authority, L400Identity},
    auth_granular::Operation,
    object,
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Mutex, RwLock},
};

pub(in crate::service) struct Operations {
    root: PathBuf,
    plans: Mutex<Option<MigrationPlans>>,
}
impl Operations {
    pub(in crate::service) fn new(root: &Path) -> Self {
        Self {
            root: root.into(),
            plans: Mutex::new(None),
        }
    }
    pub(in crate::service) fn handles(command: &str) -> bool {
        matches!(command, "L400DSPGRANT" | "L400AUTPLAN")
    }
    pub(in crate::service) fn execute(
        &self,
        session: &Session,
        command: &str,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        let tokens = crate::cl::tokenize(raw).map_err(invalid)?;
        if tokens
            .iter()
            .any(|token| crate::cl::named_argument(token).ok().flatten().is_none())
        {
            return Err(invalid("Keyword parameters required"));
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed: &[&str] = match command {
            "L400DSPGRANT" => &["OBJ"],
            "L400AUTPLAN" => &["OBJ", "OP", "PLAN"],
            _ => return Err(invalid("Unsupported administrative command")),
        };
        if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(invalid("Unsupported administrative parameter"));
        }
        let required = |key: &str| {
            fields
                .get(key)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{key} is required")))
        };
        let spec = required("OBJ")?;
        let operation = if command == "L400AUTPLAN" {
            let op = required("OP")?.to_ascii_uppercase();
            if !matches!(op.as_str(), "PREPARE" | "DISPLAY") {
                return Err(invalid(
                    "Only PREPARE/DISPLAY are supported; no activation endpoint",
                ));
            }
            let key = required("PLAN")?;
            if key.len() > 64
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Err(invalid("Invalid plan key"));
            }
            Some((op, key))
        } else {
            None
        };
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if session.context.root != self.root
            || identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(invalid("Authenticated administrative identity changed"));
        }
        let mut context = session.context.clone();
        context.identity = identity.clone();
        let _catalog = catalog
            .try_read()
            .map_err(|_| invalid("Catalog is in use; retry administrative command"))?;
        if let Some(guard) = kernel {
            guard.check()?;
        }
        if crate::cancellation::requested() || crate::service::filesystem::pending(&self.root)? {
            return Err(invalid(
                "Administrative operation cancelled or catalog recovery required",
            ));
        }
        crate::context::with_context(&context, || {
            authenticated(&self.root, &identity)?;
            let path = object::resolve_typed_object_path(&self.root, spec, None, "*MSGQ")
                .map_err(invalid)?;
            let relative_path = path.strip_prefix(&self.root).map_err(invalid)?;
            if relative_path.components().count()!=2 || relative_path.components().any(|component|!matches!(component,std::path::Component::Normal(name) if name.to_str().is_some_and(|name|object::validate_object_name(name).is_ok()))) {return Err(invalid("Only permanent library MSGQ objects are supported"));}
            self.authorize(&path, &identity)?;
            if let Some((operation, key)) = operation {
                let mut plans = self
                    .plans
                    .try_lock()
                    .map_err(|_| invalid("Plan storage unavailable; no automatic reopen"))?;
                if operation == "PREPARE" {
                    let migration = Migration::prepare(&path, &identity)?;
                    if plans.is_none() {
                        *plans = Some(MigrationPlans::open(&self.root)?);
                    }
                    plans
                        .as_mut()
                        .unwrap()
                        .save(key, &migration, &identity, catalog)?;
                } else if plans.is_none() {
                    // A read never creates missing storage, resets a failure or saves a proposal.
                    if !std::fs::symlink_metadata(self.root.join(".migration-plans"))?.is_dir() {
                        return Err(invalid("Invalid plan storage"));
                    }
                    *plans = Some(MigrationPlans::open(&self.root)?);
                }
                let migration = plans.as_ref().unwrap().load(key, &identity, catalog)?;
                if migration.path != path {
                    return Err(invalid("Plan is bound to another object"));
                }
                self.authorize(&path, &identity)?;
                let current = snapshot(&path)?;
                let state = if current == migration.before {
                    "PREPARED"
                } else if current == migration.after {
                    "APPLIED"
                } else {
                    return Err(invalid("Plan changed before inspection"));
                };
                let document = proposal(&migration)?;
                Ok(Response {
                    tables: vec![
                        ResultTable {
                            columns: [
                                "PLAN",
                                "OBJ",
                                "ID",
                                "STATE",
                                "AUTHOR_UID",
                                "AUTHOR_PROFILE",
                                "BASELINE_SHA256",
                                "CANDIDATE_SHA256",
                            ]
                            .into_iter()
                            .map(String::from)
                            .collect(),
                            rows: vec![vec![
                                Some(key.clone()),
                                Some(relative(&self.root, &path)?),
                                Some(document.object_id.clone()),
                                Some(state.into()),
                                Some(identity.uid.to_string()),
                                Some(identity.profile.clone()),
                                Some(digest(&serde_json::to_vec(&migration.before)?)),
                                Some(digest(&serde_json::to_vec(&migration.after)?)),
                            ]],
                        },
                        grants(&self.root, &path, &document, "PROPOSED")?,
                    ],
                    ..Response::status(
                        "CPF0000",
                        "Immutable representation proposal inspected; no authorities changed",
                    )
                })
            } else {
                let (document, format) = if active(&path).map_err(invalid)? {
                    (load(&path)?, "GRANULAR")
                } else {
                    (proposal(&Migration::prepare(&path, &identity)?)?, "LEGACY")
                };
                Ok(Response {
                    tables: vec![grants(&self.root, &path, &document, format)?],
                    ..Response::status(
                        "CPF0000",
                        "Stored grants inspected; bindings are observations, not new authority",
                    )
                })
            }
        })
    }
    fn authorize(&self, path: &Path, identity: &L400Identity) -> io::Result<()> {
        if !auth::check_authority_for_identity(
            path.parent()
                .ok_or_else(|| invalid("Invalid object library"))?,
            identity,
            L400Authority::Use,
        )
        .map_err(invalid)?
            || !permits(path, identity, Operation::Admin).map_err(invalid)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "MSGQ administration unavailable",
            ));
        }
        Ok(())
    }
}
fn relative(root: &Path, path: &Path) -> io::Result<String> {
    Ok(path
        .strip_prefix(root)
        .map_err(invalid)?
        .to_str()
        .ok_or_else(|| invalid("Invalid object path"))?
        .into())
}
fn proposal(migration: &Migration) -> io::Result<Document> {
    serde_json::from_slice(
        migration
            .values
            .get(ATTR)
            .and_then(|v| v.as_deref())
            .ok_or_else(|| invalid("Missing proposal"))?,
    )
    .map_err(invalid)
}
fn grants(root: &Path, path: &Path, doc: &Document, format: &str) -> io::Result<ResultTable> {
    let spec = relative(root, path)?;
    let mut rows = vec![];
    let mut push =
        |kind: &str, profile: &str, id_type: &str, id: Option<u32>, grant: Grant, bound: bool| {
            rows.push(vec![
                Some(spec.clone()),
                Some(doc.object_id.clone()),
                Some(format.into()),
                Some(kind.into()),
                Some(profile.into()),
                Some(id_type.into()),
                id.map(|id| id.to_string()),
                Some(grant.rights().to_string()),
                Some(grant.projection().to_string()),
                Some(if bound { "MATCH" } else { "MISMATCH" }.into()),
            ]);
        };
    let bound = |profile: &str, uid: u32| -> io::Result<bool> {
        Ok(auth::uid_for_profile(path, profile)
            .map_err(invalid)?
            .as_deref()
            == Some(uid.to_string().as_str()))
    };
    push(
        "OWNER",
        &doc.owner,
        "UID",
        Some(doc.owner_uid),
        Grant::legacy(L400Authority::All),
        bound(&doc.owner, doc.owner_uid)?,
    );
    for user in &doc.users {
        push(
            "USER",
            &user.profile,
            "UID",
            Some(user.uid),
            user.grant,
            bound(&user.profile, user.uid)?,
        );
    }
    for group in &doc.groups {
        push(
            "GROUP",
            &group.profile,
            "GID",
            Some(group.gid),
            group.grant,
            crate::identity::named_group(&group.profile)?.as_ref() == Some(&group.gid),
        );
    }
    if let Some(grant) = doc.public {
        push("PUBLIC", "*PUBLIC", "PUBLIC", None, grant, true);
    }
    Ok(ResultTable {
        columns: [
            "OBJ",
            "ID",
            "FORMAT",
            "TYPE",
            "PROFILE",
            "IDTYPE",
            "SUBJECT_ID",
            "RIGHTS",
            "PROJECTION",
            "BINDING",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::{PeerCredentials, Request, execute_request, messages};
    fn fixture() -> (tempfile::TempDir, PathBuf, Session, Operations) {
        let (root, path, context) = super::super::tests::fixture();
        let library = path.parent().unwrap();
        object::catalog_object(library, "*LIB", None, None).unwrap();
        xattr::set(
            library,
            object::L400_OWNER_ATTR,
            context.identity.profile.as_bytes(),
        )
        .unwrap();
        xattr::set(
            library,
            object::L400_OWNER_UID_ATTR,
            context.identity.uid.to_string().as_bytes(),
        )
        .unwrap();
        auth::set_object_authorities(
            library,
            &[
                (context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Use),
            ]
            .into(),
        )
        .unwrap();
        std::fs::create_dir_all(root.path().join(".jobs")).unwrap();
        let mut session = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: context.identity.uid,
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        session.context.current_library = "QSYS".into();
        session.context.library_list = vec!["QSYS".into()];
        let operations = Operations::new(root.path());
        (root, path, session, operations)
    }
    fn command(
        ops: &Operations,
        session: &Session,
        command: &str,
        arguments: &str,
    ) -> io::Result<Response> {
        ops.execute(session, command, arguments, &RwLock::new(()), None)
    }
    #[test]
    fn legacy_inspection_and_preparation_leave_authorities_byte_exact() {
        let (root, path, session, ops) = fixture();
        let original = snapshot(&path).unwrap();
        let grants = command(&ops, &session, "L400DSPGRANT", "OBJ(QSYS/FIXTURE)").unwrap();
        assert!(
            grants.tables[0]
                .rows
                .iter()
                .all(|row| row[2].as_deref() == Some("LEGACY"))
        );
        assert!(!root.path().join(".migration-plans").exists());
        let prepare = command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        )
        .unwrap();
        assert_eq!(prepare.tables[0].rows[0][3].as_deref(), Some("PREPARED"));
        assert_eq!(prepare.tables[1].rows.len(), grants.tables[0].rows.len());
        assert_eq!(snapshot(&path).unwrap(), original);
        assert!(
            command(
                &ops,
                &session,
                "L400AUTPLAN",
                "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)"
            )
            .is_ok()
        );
        assert_eq!(snapshot(&path).unwrap(), original);
    }
    #[test]
    fn new_owner_reopens_plan_without_applying_or_rewriting_it() {
        let (root, path, session, ops) = fixture();
        let original = snapshot(&path).unwrap();
        command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        )
        .unwrap();
        let file = root.path().join(".migration-plans/one.json");
        let bytes = std::fs::read(&file).unwrap();
        drop(ops);
        let ops = Operations::new(root.path());
        let display = command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(DISPLAY) PLAN(one)",
        )
        .unwrap();
        assert_eq!(display.tables[0].rows[0][3].as_deref(), Some("PREPARED"));
        assert_eq!(std::fs::read(file).unwrap(), bytes);
        assert_eq!(snapshot(&path).unwrap(), original);
    }
    #[test]
    fn display_does_not_create_missing_storage_or_accept_activation_arguments() {
        let (root, path, session, ops) = fixture();
        let original = snapshot(&path).unwrap();
        for arguments in [
            "OBJ(QSYS/FIXTURE) OP(DISPLAY) PLAN(missing)",
            "OBJ(QSYS/FIXTURE) OP(APPLY) PLAN(one)",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one) CONFIRM(*YES)",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(../escape)",
            "OBJ(QSYS/FIXTURE) OBJ(QSYS/OTHER) OP(PREPARE) PLAN(one)",
            "ignored OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        ] {
            assert!(command(&ops, &session, "L400AUTPLAN", arguments).is_err());
        }
        assert!(!root.path().join(".migration-plans").exists());
        assert_eq!(snapshot(&path).unwrap(), original);
    }
    #[test]
    fn administrative_revocation_and_catalog_writer_block_without_mutation() {
        let (root, path, session, ops) = fixture();
        command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        )
        .unwrap();
        let catalog = RwLock::new(());
        let _writer = catalog.write().unwrap();
        assert!(
            ops.execute(
                &session,
                "L400DSPGRANT",
                "OBJ(QSYS/FIXTURE)",
                &catalog,
                None
            )
            .is_err()
        );
        auth::set_object_authorities(
            path.parent().unwrap(),
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        xattr::remove(path.parent().unwrap(), object::L400_OWNER_ATTR).unwrap();
        let before = snapshot(&path).unwrap();
        assert!(
            command(
                &ops,
                &session,
                "L400AUTPLAN",
                "OBJ(QSYS/FIXTURE) OP(DISPLAY) PLAN(one)"
            )
            .is_err()
        );
        assert_eq!(snapshot(&path).unwrap(), before);
        assert!(root.path().join(".migration-plans/one.json").exists());
    }
    #[test]
    fn corrupted_plan_or_changed_authorities_never_overwrite_or_repair() {
        let (root, path, session, ops) = fixture();
        command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        )
        .unwrap();
        let file = root.path().join(".migration-plans/one.json");
        std::fs::write(&file, b"{}").unwrap();
        assert!(
            command(
                &ops,
                &session,
                "L400AUTPLAN",
                "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)"
            )
            .is_err()
        );
        assert_eq!(std::fs::read(file).unwrap(), b"{}");
        command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(two)",
        )
        .unwrap();
        auth::set_object_authorities(
            &path,
            &[
                (session.context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let changed = snapshot(&path).unwrap();
        assert!(
            command(
                &ops,
                &session,
                "L400AUTPLAN",
                "OBJ(QSYS/FIXTURE) OP(DISPLAY) PLAN(two)"
            )
            .is_err()
        );
        assert_eq!(snapshot(&path).unwrap(), changed);
    }
    #[test]
    fn active_grants_inspection_preserves_sender_projection_and_applied_state() {
        let (root, path, session, ops) = fixture();
        command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)",
        )
        .unwrap();
        let catalog = RwLock::new(());
        crate::context::with_context(&session.context, || {
            Migration::prepare(&path, &session.context.identity)
                .unwrap()
                .apply(root.path(), &session.context.identity, &catalog)
                .unwrap()
        });
        let applied = command(
            &ops,
            &session,
            "L400AUTPLAN",
            "OBJ(QSYS/FIXTURE) OP(DISPLAY) PLAN(one)",
        )
        .unwrap();
        assert_eq!(applied.tables[0].rows[0][3].as_deref(), Some("APPLIED"));
        crate::context::with_context(&session.context, || {
            super::super::fixture_grant(
                root.path(),
                &path,
                65534,
                "NOBODY",
                Grant::message_sender(),
            )
            .unwrap()
        });
        let before = snapshot(&path).unwrap();
        let response = command(&ops, &session, "L400DSPGRANT", "OBJ(QSYS/FIXTURE)").unwrap();
        let row = response.tables[0]
            .rows
            .iter()
            .find(|row| row[4].as_deref() == Some("NOBODY"))
            .unwrap();
        assert_eq!(row[7].as_deref(), Some("9"));
        assert_eq!(row[8].as_deref(), Some("*EXCLUDE"));
        assert_eq!(snapshot(&path).unwrap(), before);
    }
    #[test]
    fn actor_mismatch_and_wire_identity_are_denied_before_plan_storage() {
        let (root, _path, mut session, ops) = fixture();
        assert!(
            command(
                &ops,
                &session,
                "L400DSPGRANT",
                "OBJ(QSYS/FIXTURE) USER(ROOT)"
            )
            .is_err()
        );
        session.context.identity.profile = "FORGED".into();
        assert!(
            command(
                &ops,
                &session,
                "L400AUTPLAN",
                "OBJ(QSYS/FIXTURE) OP(PREPARE) PLAN(one)"
            )
            .is_err()
        );
        assert!(!root.path().join(".migration-plans").exists());
    }
    #[test]
    fn dispatch_uses_shared_authenticated_manager_and_binds_response_identity() {
        let (root, path, mut session, _ops) = fixture();
        let original = snapshot(&path).unwrap();
        session.messages = Some(messages::Manager::open(root.path()).unwrap());
        let response = execute_request(
            &mut session,
            Request {
                version: crate::service::PROTOCOL_VERSION,
                command: "L400AUTPLAN".into(),
                arguments: vec![
                    "OBJ(QSYS/FIXTURE)".into(),
                    "OP(PREPARE)".into(),
                    "PLAN(dispatch)".into(),
                ],
                structured: true,
            },
            &RwLock::new(()),
            None,
        );
        assert!(response.succeeded(), "{}", response.message);
        assert_eq!(response.session.unwrap().uid, session.peer.uid);
        assert_eq!(snapshot(&path).unwrap(), original);
    }
}
