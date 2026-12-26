//! Journaled synthetic OUTQ lifecycle; registered queues retain their history.
use super::*;
use std::fs;
impl Manager {
    pub(super) fn queue_lifecycle(
        &self,
        session: &Session,
        command: &str,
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
            return Err(invalid("OUTQ lifecycle requires keyword parameters"));
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed = match command {
            "CRTOUTQ" => vec!["OUTQ", "TEXT"],
            "RNMOBJ" => vec!["OBJ", "OBJTYPE", "NEWOBJ", "OBJID"],
            "L400RNMOUTQ" => vec!["OUTQ", "OBJID", "NEWNAME", "CONFIRM"],
            _ => vec!["OUTQ", "OBJID", "CONFIRM"],
        };
        if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err(invalid(
                "Unsupported OUTQ parameter; no owner/authority/path override",
            ));
        }
        let required = |key: &str| {
            fields
                .get(key)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{key} required")))
        };
        let standard = command == "RNMOBJ";
        if standard && required("OBJTYPE")? != "*OUTQ" {
            return Err(invalid("Only OUTQ uses spool rename"));
        }
        let spec = required(if standard { "OBJ" } else { "OUTQ" })?;
        let names: Vec<_> = spec.split('/').collect();
        if names.len() != 2
            || names
                .iter()
                .any(|n| object::validate_object_name(n).is_err())
        {
            return Err(invalid("Explicit LIB/OUTQ required"));
        }
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        if text.len() > 256 || text.chars().any(char::is_control) {
            return Err(invalid("Invalid OUTQ text"));
        }
        if command != "CRTOUTQ" && !standard && required("CONFIRM")? != "*YES" {
            return Err(invalid("OUTQ lifecycle requires CONFIRM(*YES)"));
        }
        let new_name = if command == "L400RNMOUTQ" || standard {
            let name = required(if standard { "NEWOBJ" } else { "NEWNAME" })?;
            object::validate_object_name(name).map_err(invalid)?;
            Some(name)
        } else {
            None
        };
        let _write = catalog
            .try_write()
            .map_err(|_| invalid("Catalog busy; retry OUTQ lifecycle"))?;
        session.writer_live()?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() || super::super::filesystem::pending(&self.root)? {
            return Err(invalid("OUTQ cancelled/catalog recovery required"));
        }
        // Creating a private local queue publishes only a catalog object.
        // Destructive operations and external writers remain separate gates.
        if command != "CRTOUTQ" {
            self.synthetic_fixture()?;
        }
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        self.actor(session, &identity)?;
        let library = self.root.join(names[0]);
        let path = library.join(names[1]);
        if !fs::symlink_metadata(&library)?.is_dir()
            || object::describe_object(&library).map_err(invalid)?.objtype != "*LIB"
            || !auth::check_authority_for_identity(&library, &identity, L400Authority::Change)
                .map_err(invalid)?
        {
            return Err(denied());
        }
        let mut ctx = session.context.clone();
        ctx.identity = identity;
        if command == "CRTOUTQ" {
            match fs::symlink_metadata(&path) {
                Ok(_) => {
                    return Err(invalid(
                        "OUTQ already exists; no replacement/retry overwrite",
                    ));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            crate::context::with_context(&ctx, || {
                super::super::filesystem::create_output_queue(&self.root, &path, text)
            })?;
            return Ok(Response::status(
                "CPF0000",
                "OUTQ created with fresh identity and public *EXCLUDE",
            ));
        }
        let (q, _) = self.authorize(session, spec, L400Authority::All, None)?;
        if (!standard || fields.contains_key("OBJID")) && required("OBJID")? != &q.object_id {
            return Err(invalid("OUTQ identity changed; refresh before lifecycle"));
        }
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool unavailable; no reopen"))?;
        if storage.is_none() {
            match fs::symlink_metadata(self.root.join(".spool")) {
                Ok(_) => *storage = Some(spool::Store::open(&self.root.join(".spool"))?),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        if let Some(name) = new_name {
            let destination = library.join(name);
            match fs::symlink_metadata(&destination) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
                Ok(_) => {
                    return Err(invalid(
                        "OUTQ rename destination exists; no overwrite or alias",
                    ));
                }
            }
            if let Some(store) = storage.as_mut()
                && store.queue(&q.object_id)?.is_some()
            {
                let next = QueueRef {
                    name: name.clone(),
                    ..q.clone()
                };
                store.check_queue_rename(&q, &next)?;
                let writer_names: Vec<_> = store
                    .writers()?
                    .iter()
                    .filter(|w| w.queue == q.object_id)
                    .map(|w| &w.name)
                    .collect();
                let workers = self
                    .workers
                    .lock()
                    .map_err(|_| invalid("Writer registry unavailable"))?;
                let joining = self
                    .joining
                    .lock()
                    .map_err(|_| invalid("Writer join registry unavailable"))?;
                if writer_names
                    .iter()
                    .any(|n| workers.contains_key(*n) || joining.contains_key(*n))
                {
                    return Err(invalid(
                        "OUTQ writer is still in use; finish joining before rename",
                    ));
                }
                crate::context::with_context(&ctx, || {
                    super::super::filesystem::rename_registered_output_queue(
                        &self.root,
                        &path,
                        &destination,
                        store,
                        &q,
                        &next,
                    )
                })?;
            } else {
                crate::context::with_context(&ctx, || {
                    super::super::filesystem::move_or_delete(&self.root, &path, Some(&destination))
                })?;
            }
            return Ok(Response::status(
                "CPF0000",
                "Empty synthetic OUTQ renamed in same library; identity, owner, grants and history preserved",
            ));
        }
        if let Some(store) = storage.as_ref()
            && store.queue(&q.object_id)?.is_some()
        {
            return Err(invalid(
                "OUTQ has durable spool/writer registration; no history purge or implicit detachment",
            ));
        }
        // The exclusive catalog lock excludes admission, configuration and effects.
        crate::context::with_context(&ctx, || {
            super::super::filesystem::move_or_delete(&self.root, &path, None)
        })?;
        Ok(Response::status(
            "CPF0000",
            "Unregistered synthetic OUTQ deleted; history untouched",
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::super::tests::{admit, fixture, rights, run};
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    fn setup(root: &Path, s: &Session) {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.join(".synthetic-spool-fixture"))
            .unwrap();
        f.write_all(b"linux400-test-only").unwrap();
        auth::set_object_authorities(
            &root.join("QSYS"),
            &[
                (s.context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Use),
            ]
            .into(),
        )
        .unwrap();
    }
    #[test]
    fn unregistered_rename_preserves_identity_ownership_grants_and_rejects_retry_collision() {
        if crate::isolated_process_test(
            "service::spool::lifecycle::tests::unregistered_rename_preserves_identity_ownership_grants_and_rejects_retry_collision",
        ) {
            return;
        }
        let (root, m, s, _, _) = fixture();
        setup(root.path(), &s);
        run(
            &m,
            &s,
            "CRTOUTQ",
            "OUTQ(QSYS/OLDQ) TEXT('synthetic rename')",
        )
        .unwrap();
        let from = root.path().join("QSYS/OLDQ");
        let to = root.path().join("QSYS/NEWQ");
        let id = super::super::super::filesystem::object_id(&from).unwrap();
        let attrs = xattr::list(&from)
            .unwrap()
            .map(|k| {
                let v = xattr::get(&from, &k).unwrap();
                (k, v)
            })
            .collect::<Vec<_>>();
        let raw = format!("OUTQ(QSYS/OLDQ) NEWNAME(NEWQ) OBJID({id}) CONFIRM(*YES)");
        run(&m, &s, "L400RNMOUTQ", &raw).unwrap();
        assert!(!from.exists());
        assert_eq!(super::super::super::filesystem::object_id(&to).unwrap(), id);
        for (k, v) in attrs {
            if k != crate::object::L400_CHANGED_ATTR {
                assert_eq!(xattr::get(&to, &k).unwrap(), v);
            }
        }
        assert!(run(&m, &s, "L400RNMOUTQ", &raw).is_err());
        assert!(!root.path().join(".spool").exists());
        assert!(
            run(
                &m,
                &s,
                "L400RNMOUTQ",
                &format!("OUTQ(QSYS/NEWQ) NEWNAME(NEWQ) OBJID({id}) CONFIRM(*YES)")
            )
            .is_err()
        );
        super::super::super::filesystem::recover(root.path()).unwrap();
        assert_eq!(super::super::super::filesystem::object_id(&to).unwrap(), id);
    }
    #[test]
    fn rename_requires_review_confirmation_library_change_and_rejects_paths_or_aliases() {
        if crate::isolated_process_test(
            "service::spool::lifecycle::tests::rename_requires_review_confirmation_library_change_and_rejects_paths_or_aliases",
        ) {
            return;
        }
        let (root, m, s, other, q) = fixture();
        setup(root.path(), &s);
        auth::set_object_authorities(
            &q,
            &[
                (s.context.identity.profile.clone(), L400Authority::All),
                (other.context.identity.profile.clone(), L400Authority::All),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let id = super::super::super::filesystem::object_id(&q).unwrap();
        let raw = format!("OUTQ(QSYS/FIXOUTQ) NEWNAME(NEWQ) OBJID({id}) CONFIRM(*YES)");
        assert!(run(&m, &other, "L400RNMOUTQ", &raw).is_err());
        for bad in [
            raw.replace(&id, "stale"),
            raw.replace("*YES", "*NO"),
            raw.replace("NEWNAME(NEWQ)", "NEWNAME(QGPL/NEWQ)"),
            format!("{raw} USER(ROOT)"),
        ] {
            assert!(run(&m, &s, "L400RNMOUTQ", &bad).is_err());
        }
        std::os::unix::fs::symlink("missing", root.path().join("QSYS/NEWQ")).unwrap();
        assert!(run(&m, &s, "L400RNMOUTQ", &raw).is_err());
        assert!(q.exists());
        assert_eq!(super::super::super::filesystem::object_id(&q).unwrap(), id);
        assert!(!root.path().join(".spool").exists());
    }
    #[test]
    fn empty_registered_rename_preserves_hold_writer_and_cancelled_history() {
        if crate::isolated_process_test(
            "service::spool::lifecycle::tests::empty_registered_rename_preserves_hold_writer_and_cancelled_history",
        ) {
            return;
        }
        for registration in ["held", "writer", "terminal"] {
            let (root, m, s, _, q) = fixture();
            setup(root.path(), &s);
            rights(&q, &s, L400Authority::All);
            match registration {
                "held" => {
                    run(&m, &s, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
                }
                "writer" => {
                    run(
                        &m,
                        &s,
                        "L400CRTWTR",
                        "OUTQ(QSYS/FIXOUTQ) WTR(STOPPED) DEST(SINK)",
                    )
                    .unwrap();
                }
                _ => {
                    admit(&m, &s);
                    run(&m, &s, "DLTSPLF", "SPLF(1) CONFIRM(*YES)").unwrap();
                }
            }
            let id = super::super::super::filesystem::object_id(&q).unwrap();
            let before = fs::read(root.path().join(".spool/state.json")).unwrap();
            run(
                &m,
                &s,
                "RNMOBJ",
                "OBJ(QSYS/FIXOUTQ) OBJTYPE(*OUTQ) NEWOBJ(NEWQ)",
            )
            .unwrap();
            assert!(!q.exists());
            assert_eq!(
                super::super::super::filesystem::object_id(&root.path().join("QSYS/NEWQ")).unwrap(),
                id
            );
            let mut expected: serde_json::Value = serde_json::from_slice(&before).unwrap();
            expected["queues"][0]["identity"]["name"] = "NEWQ".into();
            let after: serde_json::Value =
                serde_json::from_slice(&fs::read(root.path().join(".spool/state.json")).unwrap())
                    .unwrap();
            assert_eq!(expected, after);
            assert!(run(&m, &s, "DSPOUTQ", "OUTQ(QSYS/NEWQ)").is_ok());
            assert!(run(&m, &s, "DSPOUTQ", "OUTQ(QSYS/FIXOUTQ)").is_err());
        }
    }
    #[test]
    fn a_private_local_queue_needs_no_writer_capability() {
        let (root, m, s, other, _) = fixture();
        setup(root.path(), &s);
        fs::remove_file(root.path().join(".synthetic-spool-fixture")).unwrap();
        let queue = "OUTQ(QSYS/LOCAL)";
        assert!(run(&m, &other, "CRTOUTQ", queue).is_err());
        run(&m, &s, "CRTOUTQ", queue).unwrap();
        assert!(run(&m, &other, "DSPOUTQ", queue).is_err());
        assert!(run(&m, &s, "L400CRTWTR", "OUTQ(QSYS/LOCAL) WTR(A) DEST(SINK)").is_err());
        assert!(run(&m, &s, "DLTOUTQ", "OUTQ(QSYS/LOCAL) CONFIRM(*YES)").is_err());
        run(&m, &s, "DSPOUTQ", queue).unwrap();
    }
    #[test]
    fn create_delete_recreate_has_new_id_and_never_overwrites() {
        let (root, m, s, _, _) = fixture();
        setup(root.path(), &s);
        run(&m, &s, "CRTOUTQ", "OUTQ(QSYS/NEWQ) TEXT('synthetic')").unwrap();
        let path = root.path().join("QSYS/NEWQ");
        let id = super::super::super::filesystem::object_id(&path).unwrap();
        assert!(run(&m, &s, "CRTOUTQ", "OUTQ(QSYS/NEWQ)").is_err());
        assert!(run(&m, &s, "DLTOUTQ", &format!("OUTQ(QSYS/NEWQ) OBJID({id})")).is_err());
        run(
            &m,
            &s,
            "DLTOUTQ",
            &format!("OUTQ(QSYS/NEWQ) OBJID({id}) CONFIRM(*YES)"),
        )
        .unwrap();
        run(&m, &s, "CRTOUTQ", "OUTQ(QSYS/NEWQ)").unwrap();
        assert_ne!(
            super::super::super::filesystem::object_id(&path).unwrap(),
            id
        );
        assert!(
            run(
                &m,
                &s,
                "DLTOUTQ",
                &format!("OUTQ(QSYS/NEWQ) OBJID({id}) CONFIRM(*YES)")
            )
            .is_err()
        );
        assert!(path.exists());
    }
    #[test]
    fn authority_paths_and_registered_history_block_delete() {
        let (root, m, s, other, q) = fixture();
        setup(root.path(), &s);
        assert!(run(&m, &other, "CRTOUTQ", "OUTQ(QSYS/NEWQ)").is_err());
        assert!(run(&m, &s, "CRTOUTQ", "OUTQ(QSYS/../BAD)").is_err());
        assert!(run(&m, &s, "CRTOUTQ", "OUTQ(QSYS/NEWQ) USER(ROOT)").is_err());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        let id = super::super::super::filesystem::object_id(&q).unwrap();
        assert!(
            run(
                &m,
                &s,
                "DLTOUTQ",
                &format!("OUTQ(QSYS/FIXOUTQ) OBJID({id}) CONFIRM(*YES)")
            )
            .is_err()
        );
        assert!(q.exists());
    }
    #[test]
    fn writer_configuration_rejects_reviewed_queue_replacement() {
        let (root, m, s, _, q) = fixture();
        setup(root.path(), &s);
        rights(&q, &s, L400Authority::All);
        assert!(
            run(
                &m,
                &s,
                "L400CRTWTR",
                "OUTQ(QSYS/FIXOUTQ) WTR(TEST) DEST(SINK) OBJID(stale)"
            )
            .is_err()
        );
        assert!(m.store.lock().unwrap().is_none());
    }
}
