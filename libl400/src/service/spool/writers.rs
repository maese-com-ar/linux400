//! Explicit synthetic-only bounded writer dispatch; no production destination.
use super::*;
use crate::spool::{Destination, Receipt, Writer};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    version: u32,
    receipt: Receipt,
    actor: Actor,
    content: String,
}
/// Trusted in-process interface only. An error is uncertain, never permission
/// to retry. Runtime authorization and durable claims remain outside the driver.
trait OutputDriver {
    fn emit(&self, receipt: Receipt, actor: Actor, content: String) -> io::Result<Receipt>;
}
struct SyntheticDriver<'a>(&'a Manager);
impl OutputDriver for SyntheticDriver<'_> {
    fn emit(&self, receipt: Receipt, actor: Actor, content: String) -> io::Result<Receipt> {
        self.0.write_output(receipt.clone(), actor, content)?;
        Ok(receipt)
    }
}
struct Dispatch<'a> {
    label: &'a str,
    guard: Option<&'a KernelGuard>,
    single: bool,
}
impl Manager {
    pub(super) fn synthetic_fixture(&self) -> io::Result<()> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.root.join(".synthetic-spool-fixture"))?;
        let m = file.metadata()?;
        let mut bytes = vec![];
        if !m.is_file()
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.len() != b"linux400-test-only".len() as u64
        {
            return Err(invalid(
                "Private service-owned explicit synthetic fixture marker required",
            ));
        }
        file.take(b"linux400-test-only".len() as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes != b"linux400-test-only" {
            return Err(invalid("Explicit synthetic fixture marker required"));
        }
        Ok(())
    }
    fn writer_authority(
        &self,
        session: &Session,
        store: &spool::Store,
        w: &Writer,
        control: bool,
    ) -> io::Result<()> {
        let q = &store.queue(&w.queue)?.ok_or_else(denied)?.identity;
        self.authorize(session, &q.spec(), L400Authority::All, Some(q))?;
        if control
            && (w.owner.uid != session.peer.uid
                || w.owner.profile != session.context.identity.profile)
        {
            return Err(denied());
        }
        Ok(())
    }
    fn before_writer_effect(
        &self,
        session: &Session,
        store: &spool::Store,
        w: &Writer,
        guard: Option<&KernelGuard>,
    ) -> io::Result<Actor> {
        session.writer_live()?;
        self.synthetic_fixture()?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() || super::super::filesystem::pending(&self.root)? {
            return Err(invalid("Writer cancelled/catalog recovery required"));
        }
        self.writer_authority(session, store, w, true)?;
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        self.actor(session, &identity)
    }
    fn output_directory(&self, create: bool) -> io::Result<(PathBuf, fs::File)> {
        let path = self.root.join(".spool/synthetic-output");
        if create {
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        let dir = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(&path)?;
        let m = dir.metadata()?;
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0 {
            return Err(invalid("Private synthetic output directory required"));
        }
        Ok((path, dir))
    }
    fn write_output(&self, receipt: Receipt, actor: Actor, content: String) -> io::Result<()> {
        let (path, dir) = self.output_directory(true)?;
        let bytes = serde_json::to_vec(&Output {
            version: 1,
            receipt: receipt.clone(),
            actor,
            content,
        })
        .map_err(invalid)?;
        if bytes.len() > 256 * 1024 {
            return Err(invalid("Synthetic output capacity exceeded"));
        }
        // No overwrite/replay even if an earlier attempt left a partial file.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path.join(format!("{}.json", receipt.claim.number)))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        dir.sync_all()
    }
    fn read_receipt(&self, store: &spool::Store, w: &Writer) -> io::Result<Receipt> {
        let claim = w
            .claim
            .as_ref()
            .ok_or_else(|| invalid("Interrupted writer has no effect claim"))?;
        let (path, _) = self.output_directory(false)?;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path.join(format!("{}.json", claim.number)))?;
        let m = file.metadata()?;
        if !m.is_file()
            || m.nlink() != 1
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o077 != 0
            || m.len() > 256 * 1024
        {
            return Err(invalid("Unsafe synthetic output receipt"));
        }
        let bytes = crate::persistence::read_bounded(file, 256 * 1024)?;
        let output: Output = serde_json::from_slice(&bytes).map_err(invalid)?;
        let f = store.file(claim.spool)?;
        if output.version != 1
            || output.receipt.writer != w.name
            || output.receipt.claim != *claim
            || output.actor.uid != w.owner.uid
            || output.actor.profile != w.owner.profile
            || output.actor.job == Some(0)
            || output.content != f.content
            || spool::digest(output.content.as_bytes()) != claim.digest
        {
            return Err(invalid(
                "Synthetic output does not prove this exact claim/content/actor",
            ));
        }
        Ok(output.receipt)
    }
    fn dispatch_with(
        &self,
        session: &Session,
        store: &mut spool::Store,
        label: &str,
        guard: Option<&KernelGuard>,
        after_claim: impl FnOnce(),
    ) -> io::Result<()> {
        self.dispatch_policy(session, store, label, guard, true, after_claim)
    }
    pub(super) fn dispatch_policy(
        &self,
        session: &Session,
        store: &mut spool::Store,
        label: &str,
        guard: Option<&KernelGuard>,
        single: bool,
        after_claim: impl FnOnce(),
    ) -> io::Result<()> {
        self.dispatch_driver(
            session,
            store,
            Dispatch {
                label,
                guard,
                single,
            },
            after_claim,
            &SyntheticDriver(self),
        )
    }
    fn dispatch_driver(
        &self,
        session: &Session,
        store: &mut spool::Store,
        dispatch: Dispatch<'_>,
        after_claim: impl FnOnce(),
        driver: &impl OutputDriver,
    ) -> io::Result<()> {
        let Dispatch {
            label,
            guard,
            single,
        } = dispatch;
        let w = store
            .writers()?
            .iter()
            .find(|w| w.name == label)
            .cloned()
            .ok_or_else(denied)?;
        self.before_writer_effect(session, store, &w, guard)?;
        if single {
            store.start_writer(label)?;
        }
        let claimed = match store.claim(label) {
            Ok(c) => c,
            Err(e) => {
                if single {
                    store.stop_idle_writer(label)?;
                }
                return Err(e);
            }
        };
        let Some((claim, file)) = claimed else {
            return if single {
                store.stop_idle_writer(label)
            } else {
                Ok(())
            };
        };
        after_claim();
        let result = (|| {
            // Revalidate after the durable claim and immediately before effect.
            let actor = self.before_writer_effect(session, store, &w, guard)?;
            let receipt = Receipt {
                writer: label.into(),
                claim,
            };
            let receipt = driver.emit(receipt, actor, file.content)?;
            if single {
                store.complete_and_stop(label, receipt)
            } else {
                store.complete(label, receipt)
            }
        })();
        if let Err(error) = result {
            return match store.interrupt_writer(label) {
                Ok(()) => Err(error),
                Err(persist) => Err(invalid(format!(
                    "{error}; interruption uncertain: {persist}; restart/reconcile required"
                ))),
            };
        }
        Ok(())
    }
    pub(super) fn writer_command(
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
        if crate::cl::tokenize(raw)
            .map_err(invalid)?
            .iter()
            .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
        {
            return Err(invalid("Writer requires keyword parameters"));
        }
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed: &[&str] = match command {
            "L400CRTWTR" => &["OUTQ", "WTR", "DEST", "OBJID"],
            "L400DSPWTR" => &["OUTQ", "WTR"],
            "L400RECONWTR" => &["WTR", "ACTION", "CONFIRM"],
            _ => &["WTR"],
        };
        if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err(invalid(
                "Unsupported writer parameter; no identity/path/real destination override",
            ));
        }
        let required = |k: &str| {
            fields
                .get(k)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{k} required")))
        };
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy; retry writer"))?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() || super::super::filesystem::pending(&self.root)? {
            return Err(invalid("Writer cancelled/catalog recovery required"));
        }
        let identity = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
        if identity.uid != session.context.identity.uid
            || identity.profile != session.context.identity.profile
        {
            return Err(denied());
        }
        if command != "L400DSPWTR" {
            self.synthetic_fixture()?;
        }
        if command == "L400CRTWTR" {
            object::validate_object_name(required("WTR")?).map_err(invalid)?;
            object::validate_object_name(required("DEST")?).map_err(invalid)?;
        }
        let query = fields
            .get("OUTQ")
            .map(|q| self.authorize(session, q, L400Authority::All, None))
            .transpose()?;
        if command == "L400CRTWTR"
            && fields
                .get("OBJID")
                .is_some_and(|id| query.as_ref().is_none_or(|(q, _)| id != &q.object_id))
        {
            return Err(invalid(
                "OUTQ identity changed; review writer configuration again",
            ));
        }
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool storage unavailable; no automatic reopen"))?;
        if storage.is_none() {
            match fs::symlink_metadata(self.root.join(".spool")) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound && command == "L400DSPWTR" => {
                    return Ok(writer_table(vec![]));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && command == "L400CRTWTR" => {}
                Err(e) => return Err(e),
            }
            *storage = Some(spool::Store::open(&self.root.join(".spool"))?);
        }
        let store = storage.as_mut().unwrap();
        if command == "L400CRTWTR" {
            let q = query
                .as_ref()
                .ok_or_else(|| invalid("OUTQ required"))?
                .0
                .clone();
            store.configure_writer_for_queue(
                required("WTR")?,
                q,
                self.actor(session, &identity)?,
                Destination::Synthetic {
                    name: required("DEST")?.clone(),
                },
            )?;
        } else if command == "L400RUNWTR" {
            let label = required("WTR")?;
            let w = store
                .writers()?
                .iter()
                .find(|w| w.name == *label)
                .cloned()
                .ok_or_else(denied)?;
            self.before_writer_effect(session, store, &w, guard)?;
            self.reconcile_worker(store, label)?;
            self.require_no_worker(label)?;
            self.dispatch_with(session, store, label, guard, || {})?;
        } else if command == "L400STARTWTR" {
            let label = required("WTR")?;
            let w = store
                .writers()?
                .iter()
                .find(|w| w.name == *label)
                .cloned()
                .ok_or_else(denied)?;
            self.before_writer_effect(session, store, &w, guard)?;
            self.start_worker(session, store, label, guard)?;
        } else if command == "L400ENDWTR" {
            let label = required("WTR")?;
            let w = store
                .writers()?
                .iter()
                .find(|w| w.name == *label)
                .cloned()
                .ok_or_else(denied)?;
            self.before_writer_effect(session, store, &w, guard)?;
            self.reconcile_worker(store, label)?;
            self.end_worker(label)?;
        } else if command == "L400RECONWTR" {
            let label = required("WTR")?;
            let w = store
                .writers()?
                .iter()
                .find(|w| w.name == *label)
                .cloned()
                .ok_or_else(denied)?;
            self.before_writer_effect(session, store, &w, guard)?;
            if required("CONFIRM")? != "*YES" {
                return Err(invalid("Reconciliation requires CONFIRM(*YES)"));
            }
            let receipt = match required("ACTION")?.as_str() {
                "DELIVERED" => Some(self.read_receipt(store, &w)?),
                "CANCEL" => None,
                _ => {
                    return Err(invalid(
                        "Only DELIVERED/CANCEL reconciliation supported; no replay",
                    ));
                }
            };
            self.reconcile_worker(store, label)?;
            self.require_no_worker(label)?;
            store.reconcile(label, receipt)?;
        }
        let mut rows = vec![];
        for w in store.writers()? {
            if fields.get("WTR").is_some_and(|n| n != &w.name)
                || query.as_ref().is_some_and(|(q, _)| q.object_id != w.queue)
            {
                continue;
            }
            if self.writer_authority(session, store, w, false).is_ok() {
                let mut row = writer_row(store, w)?;
                let workers = self
                    .workers
                    .lock()
                    .map_err(|_| invalid("Writer supervisor unavailable"))?;
                let worker = workers.get(&w.name);
                let joining = self
                    .joining
                    .lock()
                    .map_err(|_| invalid("Writer join registry unavailable"))?;
                let joining_session = joining.get(&w.name);
                row.push(
                    worker
                        .map(|w| w.session.clone())
                        .or_else(|| joining_session.cloned()),
                );
                row.push(
                    worker
                        .map(|w| {
                            if w.handle.is_finished() {
                                "FINISHED"
                            } else if w.stop.load(std::sync::atomic::Ordering::Acquire) {
                                "STOPPING"
                            } else {
                                "ACTIVE"
                            }
                            .into()
                        })
                        .or_else(|| joining_session.map(|_| "STOPPING".into())),
                );
                rows.push(row);
            }
        }
        if rows.len() > 64 {
            return Err(invalid("Writer query capacity; select WTR/OUTQ"));
        }
        if fields.contains_key("WTR") && rows.is_empty() {
            return Err(denied());
        }
        Ok(writer_table(rows))
    }
}
fn writer_row(store: &spool::Store, w: &Writer) -> io::Result<Vec<Option<String>>> {
    let q = &store.queue(&w.queue)?.ok_or_else(denied)?.identity;
    let Destination::Synthetic { name } = &w.destination;
    Ok(vec![
        Some(w.name.clone()),
        Some(q.spec()),
        Some(q.object_id.clone()),
        Some(w.owner.uid.to_string()),
        Some(w.owner.profile.clone()),
        Some(w.owner.session.as_str().into()),
        Some(name.clone()),
        Some(format!("{:?}", w.state)),
        w.claim.as_ref().map(|c| c.spool.to_string()),
        w.claim.as_ref().map(|c| c.number.to_string()),
    ])
}
fn writer_table(rows: Vec<Vec<Option<String>>>) -> Response {
    Response {
        tables: vec![ResultTable {
            columns: [
                "WTR",
                "OUTQ",
                "QUEUE_ID",
                "UID",
                "USER",
                "SESSION_ID",
                "DEST",
                "STATE",
                "SPLF",
                "CLAIM",
                "WORKER_SESSION",
                "LOOP",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows,
        }],
        ..Response::status(
            "CPF0000",
            "Synthetic-only bounded writer service; no real print/export or automatic replay",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{admit, fixture, rights, run};
    use super::*;
    struct RecordingDriver {
        effects: Mutex<Vec<(Receipt, Actor, String)>>,
        outcome: u8,
    }
    impl OutputDriver for RecordingDriver {
        fn emit(&self, mut receipt: Receipt, actor: Actor, content: String) -> io::Result<Receipt> {
            self.effects
                .lock()
                .unwrap()
                .push((receipt.clone(), actor, content));
            match self.outcome {
                0 => Ok(receipt),
                1 => {
                    receipt.writer = "OTHER".into();
                    Ok(receipt)
                }
                2 => {
                    receipt.claim.digest = "0".repeat(64);
                    Ok(receipt)
                }
                _ => Err(io::Error::other(
                    "Driver result unknown after synthetic effect",
                )),
            }
        }
    }
    #[test]
    fn driver_contract_requires_exact_receipt_and_never_retries_uncertain_effect() {
        if crate::isolated_process_test(
            "service::spool::writers::tests::driver_contract_requires_exact_receipt_and_never_retries_uncertain_effect",
        ) {
            return;
        }
        for outcome in 0..4 {
            let (root, m, s, _, q) = fixture();
            marker(root.path());
            rights(&q, &s, L400Authority::All);
            admit(&m, &s);
            configure(&m, &s);
            let driver = RecordingDriver {
                effects: Mutex::new(vec![]),
                outcome,
            };
            let mut lock = m.store.lock().unwrap();
            let store = lock.as_mut().unwrap();
            let result = m.dispatch_driver(
                &s,
                store,
                Dispatch {
                    label: "TESTWRITER",
                    guard: None,
                    single: true,
                },
                || {},
                &driver,
            );
            assert_eq!(result.is_ok(), outcome == 0);
            assert_eq!(
                store.file(1).unwrap().state,
                if outcome == 0 {
                    State::Delivered
                } else {
                    State::Interrupted
                }
            );
            let effects = driver.effects.lock().unwrap();
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0].1.session.as_str(), s.job_id);
            assert_eq!(effects[0].2, "private synthetic report");
            assert_eq!(
                effects[0].0.claim.digest,
                spool::digest(effects[0].2.as_bytes())
            );
            drop(effects);
            let _ = m.dispatch_driver(
                &s,
                store,
                Dispatch {
                    label: "TESTWRITER",
                    guard: None,
                    single: true,
                },
                || {},
                &driver,
            );
            assert_eq!(driver.effects.lock().unwrap().len(), 1);
            assert!(!root.path().join(".spool/synthetic-output").exists());
        }
    }
    #[test]
    fn unauthorized_or_held_queue_does_not_invoke_injected_driver() {
        if crate::isolated_process_test(
            "service::spool::writers::tests::unauthorized_or_held_queue_does_not_invoke_injected_driver",
        ) {
            return;
        }
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        run(&m, &s, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        let driver = RecordingDriver {
            effects: Mutex::new(vec![]),
            outcome: 0,
        };
        {
            let mut lock = m.store.lock().unwrap();
            let store = lock.as_mut().unwrap();
            m.dispatch_driver(
                &s,
                store,
                Dispatch {
                    label: "TESTWRITER",
                    guard: None,
                    single: true,
                },
                || {},
                &driver,
            )
            .unwrap();
            assert!(driver.effects.lock().unwrap().is_empty());
        }
        run(&m, &s, "RLSOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        rights(&q, &s, L400Authority::Exclude);
        let mut lock = m.store.lock().unwrap();
        let store = lock.as_mut().unwrap();
        assert!(
            m.dispatch_driver(
                &s,
                store,
                Dispatch {
                    label: "TESTWRITER",
                    guard: None,
                    single: true
                },
                || {},
                &driver
            )
            .is_err()
        );
        assert!(driver.effects.lock().unwrap().is_empty());
        assert_eq!(store.file(1).unwrap().state, State::Ready);
    }
    fn marker(root: &Path) {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.join(".synthetic-spool-fixture"))
            .unwrap();
        f.write_all(b"linux400-test-only").unwrap();
    }
    fn configure(m: &Manager, s: &Session) {
        run(
            m,
            s,
            "L400CRTWTR",
            "OUTQ(QSYS/FIXOUTQ) WTR(TESTWRITER) DEST(FIXSINK)",
        )
        .unwrap();
    }
    #[test]
    fn another_all_operator_may_inspect_but_does_not_inherit_writer_ownership() {
        let (root, m, s, other, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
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
        run(&m, &other, "L400DSPWTR", "WTR(TESTWRITER)").unwrap();
        assert!(run(&m, &other, "L400RUNWTR", "WTR(TESTWRITER)").is_err());
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn queue_and_file_hold_leave_dispatch_idle_without_output() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        run(&m, &s, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").unwrap();
        run(&m, &s, "RLSOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        run(&m, &s, "HLDSPOOL", "SPLF(1)").unwrap();
        run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").unwrap();
        assert!(!root.path().join(".spool/synthetic-output").exists());
        assert_eq!(
            run(&m, &s, "L400DSPWTR", "WTR(TESTWRITER)").unwrap().tables[0].rows[0][7].as_deref(),
            Some("Stopped")
        );
    }
    #[test]
    fn queue_replacement_after_claim_denies_effect_without_rebinding() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        let mut lock = m.store.lock().unwrap();
        let store = lock.as_mut().unwrap();
        assert!(
            m.dispatch_with(&s, store, "TESTWRITER", None, || xattr::set(
                &q,
                object::L400_ID_ATTR,
                b"replaced-after-claim"
            )
            .unwrap())
                .is_err()
        );
        assert_eq!(store.file(1).unwrap().state, State::Interrupted);
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn activation_requires_explicit_private_fixture_and_current_all() {
        let (root, m, s, other, q) = fixture();
        rights(&q, &s, L400Authority::All);
        assert!(
            run(
                &m,
                &s,
                "L400CRTWTR",
                "OUTQ(QSYS/FIXOUTQ) WTR(TESTWRITER) DEST(FIXSINK)"
            )
            .is_err()
        );
        assert!(!root.path().join(".spool").exists());
        marker(root.path());
        assert!(
            run(
                &m,
                &other,
                "L400CRTWTR",
                "OUTQ(QSYS/FIXOUTQ) WTR(OTHER) DEST(FIXSINK)"
            )
            .is_err()
        );
        for bad in [
            "DEST('/tmp/output')",
            "DEST(FIXSINK) USER(ROOT)",
            "DEST(FIXSINK) PATH('/tmp/output')",
        ] {
            assert!(
                run(
                    &m,
                    &s,
                    "L400CRTWTR",
                    &format!("OUTQ(QSYS/FIXOUTQ) WTR(TESTWRITER) {bad}")
                )
                .is_err()
            );
            assert!(!root.path().join(".spool").exists());
        }
        configure(&m, &s);
        assert_eq!(
            run(&m, &s, "L400DSPWTR", "WTR(TESTWRITER)").unwrap().tables[0].rows[0][3],
            Some(s.peer.uid.to_string())
        );
        rights(&q, &s, L400Authority::Use);
        assert!(run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").is_err());
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn one_dispatch_persists_exact_effect_actor_receipt_and_stopped_state() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").unwrap();
        let path = root.path().join(".spool/synthetic-output/1.json");
        let bytes = fs::read(&path).unwrap();
        let output: Output = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(output.actor.session.as_str(), s.job_id);
        assert_eq!(output.content, "private synthetic report");
        assert_eq!(
            output.receipt.claim.digest,
            spool::digest(output.content.as_bytes())
        );
        assert_eq!(
            run(&m, &s, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows[0][3].as_deref(),
            Some("Delivered")
        );
        assert_eq!(
            run(&m, &s, "L400DSPWTR", "WTR(TESTWRITER)").unwrap().tables[0].rows[0][7].as_deref(),
            Some("Stopped")
        );
        run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
    #[test]
    fn revocation_between_claim_and_effect_retains_interruption_without_output() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        let mut lock = m.store.lock().unwrap();
        let store = lock.as_mut().unwrap();
        assert!(
            m.dispatch_with(&s, store, "TESTWRITER", None, || rights(
                &q,
                &s,
                L400Authority::Exclude
            ))
            .is_err()
        );
        assert_eq!(store.file(1).unwrap().state, State::Interrupted);
        assert!(!root.path().join(".spool/synthetic-output").exists());
        rights(&q, &s, L400Authority::All);
        assert!(
            m.dispatch_with(&s, store, "TESTWRITER", None, || {})
                .is_err()
        );
        drop(lock);
        assert!(
            run(
                &m,
                &s,
                "L400RECONWTR",
                "WTR(TESTWRITER) ACTION(DELIVERED) CONFIRM(*YES)"
            )
            .is_err()
        );
        assert!(run(&m, &s, "L400RECONWTR", "WTR(TESTWRITER) ACTION(CANCEL)").is_err());
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(TESTWRITER) ACTION(CANCEL) CONFIRM(*YES)",
        )
        .unwrap();
        assert_eq!(run(&m, &s, "WRKSPLF", "").unwrap().tables[0].rows.len(), 0);
    }
    #[test]
    fn preexisting_output_is_never_overwritten_or_accepted_as_receipt() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        let (directory, _) = m.output_directory(true).unwrap();
        let path = directory.join("1.json");
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        f.write_all(b"unrelated synthetic output").unwrap();
        assert!(run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"unrelated synthetic output");
        assert!(
            run(
                &m,
                &s,
                "L400RECONWTR",
                "WTR(TESTWRITER) ACTION(DELIVERED) CONFIRM(*YES)"
            )
            .is_err()
        );
        assert_eq!(
            run(&m, &s, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows[0][3].as_deref(),
            Some("Interrupted")
        );
    }
    #[test]
    fn lost_ack_reopen_reconciles_only_exact_private_output_without_replay() {
        let (root, m, s, _, q) = fixture();
        marker(root.path());
        rights(&q, &s, L400Authority::All);
        admit(&m, &s);
        configure(&m, &s);
        let mut lock = m.store.lock().unwrap();
        let store = lock.as_mut().unwrap();
        store.start_writer("TESTWRITER").unwrap();
        let (claim, file) = store.claim("TESTWRITER").unwrap().unwrap();
        m.write_output(
            Receipt {
                writer: "TESTWRITER".into(),
                claim,
            },
            m.actor(&s, &s.context.identity).unwrap(),
            file.content,
        )
        .unwrap();
        let bytes = fs::read(root.path().join(".spool/synthetic-output/1.json")).unwrap();
        drop(lock);
        drop(m);
        let m = Manager::new(root.path());
        assert_eq!(
            run(&m, &s, "L400DSPWTR", "WTR(TESTWRITER)").unwrap().tables[0].rows[0][7].as_deref(),
            Some("Interrupted")
        );
        assert!(run(&m, &s, "L400RUNWTR", "WTR(TESTWRITER)").is_err());
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(TESTWRITER) ACTION(DELIVERED) CONFIRM(*YES)",
        )
        .unwrap();
        assert_eq!(
            fs::read(root.path().join(".spool/synthetic-output/1.json")).unwrap(),
            bytes
        );
        assert_eq!(
            run(&m, &s, "DSPSPLF", "SPLF(1)").unwrap().tables[0].rows[0][3].as_deref(),
            Some("Delivered")
        );
    }
}
