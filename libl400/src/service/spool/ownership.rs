//! CHGOBJOWN changes ownership of cataloged synthetic output queues while preserving writer identities.
use super::*;
use crate::auth_granular::Operation;
use std::{collections::BTreeMap, fs};
impl Manager {
    fn profile_for_transfer(&self, name: &str) -> io::Result<(PathBuf, u32)> {
        object::validate_object_name(name).map_err(invalid)?;
        if name != name.to_ascii_uppercase() {
            return Err(denied());
        }
        let path = self.root.join("QSYS").join(name);
        let metadata = fs::symlink_metadata(&path)?;
        let (uid, _) = crate::identity::named_account(name)?.ok_or_else(denied)?;
        if !metadata.is_file()
            || metadata.nlink() != 1
            || object::describe_object(&path).map_err(invalid)?.objtype != "*USRPRF"
            || xattr::get(&path, auth::L400_PROFILE_UID_ATTR)?.as_deref()
                != Some(uid.to_string().as_bytes())
        {
            return Err(denied());
        }
        Ok((path, uid))
    }
    pub(super) fn change_owner(
        &self,
        session: &Session,
        raw: &str,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        if session.context.root != self.root {
            return Err(denied());
        }
        let tokens = crate::cl::tokenize(raw).map_err(invalid)?;
        if tokens
            .iter()
            .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
        {
            return Err(invalid("CHGOBJOWN requires keywords"));
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields
            .keys()
            .any(|k| !["OBJ", "OBJTYPE", "NEWOWN", "CUROWNAUT", "OBJID"].contains(&k.as_str()))
        {
            return Err(invalid("Unsupported CHGOBJOWN parameter"));
        }
        let required = |k: &str| {
            fields
                .get(k)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{k} required")))
        };
        if required("OBJTYPE")? != "*OUTQ" {
            return Err(invalid("CHGOBJOWN currently supports synthetic OUTQ only"));
        }
        let retain = match fields
            .get("CUROWNAUT")
            .map(String::as_str)
            .unwrap_or("*REVOKE")
        {
            "*REVOKE" => false,
            "*SAME" => true,
            _ => return Err(invalid("CUROWNAUT must be *REVOKE or *SAME")),
        };
        let spec = required("OBJ")?;
        let new_owner = required("NEWOWN")?;
        let _write = catalog
            .try_write()
            .map_err(|_| invalid("Catalog busy; retry CHGOBJOWN"))?;
        session.writer_live()?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() || super::super::filesystem::pending(&self.root)? {
            return Err(invalid("CHGOBJOWN cancelled/catalog recovery required"));
        }
        self.synthetic_fixture()?;
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        self.actor(session, &identity)?;
        // ALL is the legacy conservative projection of *OBJEXIST, not a host privilege.
        let (q, _) = self.authorize(session, spec, L400Authority::All, None)?;
        if fields.get("OBJID").is_some_and(|id| id != &q.object_id) {
            return Err(invalid("OUTQ identity changed; refresh"));
        }
        let path = self.root.join(&q.library).join(&q.name);
        let old_owner =
            String::from_utf8(xattr::get(&path, object::L400_OWNER_ATTR)?.ok_or_else(denied)?)
                .map_err(invalid)?;
        let (old_profile, old_uid) = self.profile_for_transfer(&old_owner)?;
        let (new_profile, new_uid) = self.profile_for_transfer(new_owner)?;
        if xattr::get(&path, object::L400_OWNER_UID_ATTR)?.as_deref()
            != Some(old_uid.to_string().as_bytes())
            || !super::super::authority::permits(&path, &identity, Operation::ObjectExist)
                .map_err(invalid)?
            || !super::super::authority::permits(&old_profile, &identity, Operation::ProfileDelete)
                .map_err(invalid)?
            || !super::super::authority::permits(&new_profile, &identity, Operation::ProfileAdd)
                .map_err(invalid)?
        {
            return Err(denied());
        }
        let _storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool unavailable; no reopen"))?;
        if let Some(store) = _storage.as_ref() {
            store.directory()?; // Includes poisoned-store and live directory binding guards.
            if store
                .queue(&q.object_id)?
                .is_some_and(|registered| registered.identity != q)
            {
                return Err(invalid("OUTQ registration binding changed"));
            }
        }
        if old_owner == *new_owner {
            return Ok(Response::status(
                "CPF0000",
                "OUTQ already belongs to NEWOWN; authorities preserved",
            ));
        }
        let mut grants = auth::get_object_authorities(&path).map_err(invalid)?;
        // Refuse stale NSS bindings rather than silently regenerating unrelated UID grants.
        for (key, value) in auth::authority_attributes(&path, &grants).map_err(invalid)? {
            if xattr::get(&path, &key)?.as_ref() != Some(&value) {
                return Err(invalid(
                    "Authority bindings changed; review before CHGOBJOWN",
                ));
            }
        }
        if retain {
            grants.insert(old_owner, L400Authority::All);
        } else {
            grants.remove(&old_owner);
        }
        let mut values: BTreeMap<String, Option<Vec<u8>>> =
            auth::authority_attributes(&path, &grants)
                .map_err(invalid)?
                .into_iter()
                .map(|(k, v)| (k, Some(v)))
                .collect();
        values.insert(
            object::L400_OWNER_ATTR.into(),
            Some(new_owner.as_bytes().to_vec()),
        );
        values.insert(
            object::L400_OWNER_UID_ATTR.into(),
            Some(new_uid.to_string().into_bytes()),
        );
        let mut ctx = session.context.clone();
        ctx.identity = identity;
        crate::context::with_context(&ctx, || {
            super::super::filesystem::attributes(&self.root, &path, "CHGOBJOWN", values)
        })?;
        Ok(Response::status(
            "CPF0000",
            "OUTQ ownership transferred directly; writer actor and third-party authorities preserved",
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{fixture, rights, run};
    use super::*;
    fn profiles(root: &Path, requester: &Session, other: &Session) {
        let old = "DAEMON";
        for name in [
            old,
            other.context.identity.profile.as_str(),
            requester.context.identity.profile.as_str(),
        ] {
            let (uid, _) = crate::identity::named_account(name).unwrap().unwrap();
            let path = root.join("QSYS").join(name);
            fs::write(&path, []).unwrap();
            xattr::set(&path, "user.l400.objtype", b"*USRPRF").unwrap();
            xattr::set(
                &path,
                auth::L400_PROFILE_UID_ATTR,
                uid.to_string().as_bytes(),
            )
            .unwrap();
            xattr::set(&path, object::L400_OWNER_ATTR, name.as_bytes()).unwrap();
            auth::set_object_authorities(
                &path,
                &[
                    (
                        requester.context.identity.profile.clone(),
                        L400Authority::Change,
                    ),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        }
        fs::write(root.join(".synthetic-spool-fixture"), b"linux400-test-only").unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            root.join(".synthetic-spool-fixture"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
    }
    #[test]
    fn direct_transfer_defaults_revoke_preserves_third_parties_and_writer_actor() {
        if crate::isolated_process_test(
            "service::spool::ownership::tests::direct_transfer_defaults_revoke_preserves_third_parties_and_writer_actor",
        ) {
            return;
        }
        let (root, m, s, other, q) = fixture();
        profiles(root.path(), &s, &other);
        rights(&q, &s, L400Authority::All);
        let mut grants = auth::get_object_authorities(&q).unwrap();
        grants.insert("DAEMON".into(), L400Authority::Use);
        auth::set_object_authorities(&q, &grants).unwrap();
        run(
            &m,
            &s,
            "L400CRTWTR",
            "OUTQ(QSYS/FIXOUTQ) WTR(STOPPED) DEST(SINK)",
        )
        .unwrap();
        let before = fs::read(root.path().join(".spool/state.json")).unwrap();
        let inode = fs::metadata(&q).unwrap().ino();
        let uid = fs::metadata(&q).unwrap().uid();
        run(
            &m,
            &s,
            "CHGOBJOWN",
            &format!(
                "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOWN({})",
                other.context.identity.profile
            ),
        )
        .unwrap();
        assert_eq!(
            xattr::get(&q, object::L400_OWNER_ATTR).unwrap().unwrap(),
            other.context.identity.profile.as_bytes()
        );
        grants.remove("DAEMON");
        assert_eq!(auth::get_object_authorities(&q).unwrap(), grants);
        assert_eq!(
            fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        assert_eq!(fs::metadata(&q).unwrap().ino(), inode);
        assert_eq!(fs::metadata(&q).unwrap().uid(), uid);
        super::super::super::filesystem::recover(root.path()).unwrap();
        assert!(!super::super::super::filesystem::pending(root.path()).unwrap());
    }
    #[test]
    fn same_retains_old_owner_all_as_private_even_if_prior_private_was_exclude() {
        if crate::isolated_process_test(
            "service::spool::ownership::tests::same_retains_old_owner_all_as_private_even_if_prior_private_was_exclude",
        ) {
            return;
        }
        let (root, m, s, other, q) = fixture();
        profiles(root.path(), &s, &other);
        rights(&q, &s, L400Authority::All);
        let mut grants = auth::get_object_authorities(&q).unwrap();
        grants.insert("DAEMON".into(), L400Authority::Exclude);
        auth::set_object_authorities(&q, &grants).unwrap();
        run(
            &m,
            &s,
            "CHGOBJOWN",
            &format!(
                "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOWN({}) CUROWNAUT(*SAME)",
                other.context.identity.profile
            ),
        )
        .unwrap();
        assert_eq!(
            auth::get_object_authorities(&q).unwrap().get("DAEMON"),
            Some(&L400Authority::All)
        );
        let before = auth::get_object_authorities(&q).unwrap();
        run(
            &m,
            &s,
            "CHGOBJOWN",
            &format!(
                "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOWN({})",
                other.context.identity.profile
            ),
        )
        .unwrap();
        assert_eq!(auth::get_object_authorities(&q).unwrap(), before);
    }
    #[test]
    fn transfer_denies_missing_each_authority_stale_uid_paths_and_busy_catalog() {
        if crate::isolated_process_test(
            "service::spool::ownership::tests::transfer_denies_missing_each_authority_stale_uid_paths_and_busy_catalog",
        ) {
            return;
        }
        let (root, m, s, other, q) = fixture();
        profiles(root.path(), &s, &other);
        rights(&q, &s, L400Authority::All);
        let raw = format!(
            "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOWN({})",
            other.context.identity.profile
        );
        let owner = xattr::get(&q, object::L400_OWNER_ATTR).unwrap();
        for target in [
            &q,
            &root.path().join("QSYS/DAEMON"),
            &root
                .path()
                .join("QSYS")
                .join(&other.context.identity.profile),
        ] {
            let saved = auth::get_object_authorities(target).unwrap();
            let mut denied = saved.clone();
            denied.insert(s.context.identity.profile.clone(), L400Authority::Use);
            auth::set_object_authorities(target, &denied).unwrap();
            assert!(run(&m, &s, "CHGOBJOWN", &raw).is_err());
            assert_eq!(xattr::get(&q, object::L400_OWNER_ATTR).unwrap(), owner);
            auth::set_object_authorities(target, &saved).unwrap();
        }
        let catalog = RwLock::new(());
        let _read = catalog.read().unwrap();
        assert!(m.execute(&s, "CHGOBJOWN", &raw, &catalog, None).is_err());
        for bad in [
            format!("{raw} OBJID(stale)"),
            format!("{raw} CONFIRM(*YES)"),
            raw.replace("*OUTQ", "*FILE"),
            raw.replace("QSYS/FIXOUTQ", "QSYS/../FIXOUTQ"),
            format!("{raw} CUROWNAUT(*NO)"),
        ] {
            assert!(run(&m, &s, "CHGOBJOWN", &bad).is_err());
        }
        let profile = root
            .path()
            .join("QSYS")
            .join(&other.context.identity.profile);
        xattr::set(&profile, auth::L400_PROFILE_UID_ATTR, b"123456").unwrap();
        assert!(run(&m, &s, "CHGOBJOWN", &raw).is_err());
        assert_eq!(xattr::get(&q, object::L400_OWNER_ATTR).unwrap(), owner);
        assert!(!super::super::super::filesystem::pending(root.path()).unwrap());
    }
    #[test]
    fn revoked_old_queue_owner_cannot_run_immutable_writer_and_new_owner_cannot_impersonate_it() {
        if crate::isolated_process_test(
            "service::spool::ownership::tests::revoked_old_queue_owner_cannot_run_immutable_writer_and_new_owner_cannot_impersonate_it",
        ) {
            return;
        }
        let (root, m, s, other, q) = fixture();
        profiles(root.path(), &s, &other);
        rights(&q, &s, L400Authority::All);
        xattr::set(
            &q,
            object::L400_OWNER_ATTR,
            s.context.identity.profile.as_bytes(),
        )
        .unwrap();
        xattr::set(
            &q,
            object::L400_OWNER_UID_ATTR,
            s.peer.uid.to_string().as_bytes(),
        )
        .unwrap();
        super::super::tests::admit(&m, &s);
        run(
            &m,
            &s,
            "L400CRTWTR",
            "OUTQ(QSYS/FIXOUTQ) WTR(OLDOWNER) DEST(SINK)",
        )
        .unwrap();
        let before = fs::read(root.path().join(".spool/state.json")).unwrap();
        run(
            &m,
            &s,
            "CHGOBJOWN",
            &format!(
                "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOWN({})",
                other.context.identity.profile
            ),
        )
        .unwrap();
        assert!(run(&m, &s, "L400RUNWTR", "WTR(OLDOWNER)").is_err());
        assert!(run(&m, &other, "L400RUNWTR", "WTR(OLDOWNER)").is_err());
        assert_eq!(
            fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        assert!(!root.path().join(".spool/synthetic").exists());
    }
}
