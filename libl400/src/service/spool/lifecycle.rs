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
        let allowed = if command == "CRTOUTQ" {
            vec!["OUTQ", "TEXT"]
        } else {
            vec!["OUTQ", "OBJID", "CONFIRM"]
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
        let spec = required("OUTQ")?;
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
        if command == "DLTOUTQ" && required("CONFIRM")? != "*YES" {
            return Err(invalid("DLTOUTQ requires CONFIRM(*YES)"));
        }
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
        self.synthetic_fixture()?;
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
                "Synthetic OUTQ created with fresh identity and public *EXCLUDE",
            ));
        }
        let (q, _) = self.authorize(session, spec, L400Authority::All, None)?;
        if required("OBJID")? != &q.object_id {
            return Err(invalid("OUTQ identity changed; refresh before delete"));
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
