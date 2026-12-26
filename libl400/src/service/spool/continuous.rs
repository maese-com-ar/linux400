//! Session-owned synthetic loop. Historical actors never activate workers.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{thread::JoinHandle, time::Duration};

pub(super) struct Worker {
    pub(super) session: String,
    pub(super) stop: Arc<AtomicBool>,
    pub(super) handle: JoinHandle<io::Result<()>>,
}
impl Manager {
    pub(super) fn start_worker(
        &self,
        session: &Session,
        store: &mut spool::Store,
        name: &str,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        self.reconcile_worker(store, name)?;
        let mut workers = self
            .workers
            .lock()
            .map_err(|_| invalid("Writer supervisor unavailable"))?;
        if let Some(w) = workers.get(name) {
            if w.session == session.job_id
                && !w.stop.load(Ordering::Acquire)
                && !w.handle.is_finished()
                && store.writers()?.iter().any(|writer| {
                    writer.name == name && writer.state == spool::WriterState::Running
                })
            {
                return Ok(());
            }
            return Err(invalid(
                "Writer already supervised by a live session; stop first",
            ));
        }
        if workers.len()
            + self
                .joining
                .lock()
                .map_err(|_| invalid("Writer join registry unavailable"))?
                .len()
            >= 64
        {
            return Err(invalid("Continuous writer capacity"));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let snapshot = session.writer_snapshot(stop.clone())?;
        let catalog = snapshot
            .writer_catalog
            .clone()
            .ok_or_else(|| invalid("Live catalog supervisor required"))?;
        let manager = self.clone();
        let name_owned = name.to_string();
        let kernel = guard.cloned();
        store.start_writer(name)?;
        let handle = match std::thread::Builder::new()
            .name(format!("spool-{name}"))
            .spawn(move || manager.worker_loop(&snapshot, &name_owned, &catalog, kernel.as_ref()))
        {
            Ok(handle) => handle,
            Err(error) => {
                store.interrupt_writer(name)?;
                return Err(error);
            }
        };
        workers.insert(
            name.into(),
            Worker {
                session: session.job_id.clone(),
                stop,
                handle,
            },
        );
        Ok(())
    }
    // Caller holds the spool store and has revalidated the selected writer's
    // current authority. A missing/finished owner never implies permission to
    // replay a durable Running writer.
    pub(super) fn reconcile_worker(&self, store: &mut spool::Store, name: &str) -> io::Result<()> {
        let mut workers = self
            .workers
            .lock()
            .map_err(|_| invalid("Writer supervisor unavailable"))?;
        if self
            .joining
            .lock()
            .map_err(|_| invalid("Writer join registry unavailable"))?
            .contains_key(name)
        {
            return Err(invalid(
                "Writer shutdown join pending; reconciliation is blocked",
            ));
        }
        let failure = if workers.get(name).is_some_and(|w| w.handle.is_finished()) {
            workers
                .remove(name)
                .unwrap()
                .handle
                .join()
                .map_err(|_| invalid("Writer worker panicked; explicit reconciliation required"))
                .and_then(|result| result)
                .err()
        } else {
            None
        };
        if !workers.contains_key(name)
            && store
                .writers()?
                .iter()
                .any(|w| w.name == name && w.state == spool::WriterState::Running)
        {
            store.interrupt_writer(name)?;
        }
        failure.map_or(Ok(()), Err)
    }
    pub(super) fn require_no_worker(&self, name: &str) -> io::Result<()> {
        if self
            .workers
            .lock()
            .map_err(|_| invalid("Writer supervisor unavailable"))?
            .contains_key(name)
            || self
                .joining
                .lock()
                .map_err(|_| invalid("Writer join registry unavailable"))?
                .contains_key(name)
        {
            return Err(invalid(
                "Writer still supervised; stop and join before reconciliation or single dispatch",
            ));
        }
        Ok(())
    }
    pub(super) fn end_worker(&self, name: &str) -> io::Result<()> {
        let workers = self
            .workers
            .lock()
            .map_err(|_| invalid("Writer supervisor unavailable"))?;
        let w = workers
            .get(name)
            .filter(|w| !w.handle.is_finished())
            .ok_or_else(|| invalid("No live worker; inspect/reconcile durable state"))?;
        w.stop.store(true, Ordering::Release);
        Ok(())
    }
    /// Observation only: never join or invoke a callback while admitting cleanup.
    /// Unavailable visibility is uncertainty, not proof that no writer exists.
    pub(in crate::service) fn has_session_workers(&self, session: &str) -> io::Result<bool> {
        let workers = self
            .workers
            .try_lock()
            .map_err(|_| invalid("Writer ownership unavailable during controlled admission"))?;
        let joining = self.joining.try_lock().map_err(|_| {
            invalid("Writer join ownership unavailable during controlled admission")
        })?;
        Ok(workers.values().any(|worker| worker.session == session)
            || joining.values().any(|owner| owner == session))
    }
    pub(in crate::service) fn stop_workers(&self, session: Option<&str>) -> io::Result<()> {
        let handles = match self.workers.lock() {
            Ok(mut workers) => {
                let mut joining = self
                    .joining
                    .lock()
                    .map_err(|_| invalid("Writer join registry unavailable"))?;
                if joining
                    .values()
                    .any(|owner| session.is_none_or(|s| owner == s))
                {
                    return Err(invalid("Writer shutdown join already pending"));
                }
                let names: Vec<_> = workers
                    .iter()
                    .filter(|(_, w)| session.is_none_or(|s| w.session == s))
                    .map(|(n, _)| n.clone())
                    .collect();
                for name in &names {
                    joining.insert(name.clone(), workers[name].session.clone());
                }
                names
                    .into_iter()
                    .filter_map(|n| workers.remove(&n).map(|worker| (n, worker)))
                    .collect::<Vec<_>>()
            }
            Err(_) => return Err(invalid("Writer supervisor unavailable")),
        };
        for (_, w) in &handles {
            w.stop.store(true, Ordering::Release);
        }
        let mut failure = None;
        let names: Vec<_> = handles.iter().map(|(name, _)| name.clone()).collect();
        for (_, w) in handles {
            let result = w
                .handle
                .join()
                .map_err(|_| invalid("Writer worker panicked; recovery required"))
                .and_then(|r| r);
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
        }
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool unavailable after worker join"))?;
        if let Some(store) = storage.as_mut() {
            let unsettled: Vec<_> = store
                .writers()?
                .iter()
                .filter(|w| {
                    w.state == spool::WriterState::Running
                        && (session.is_none() || names.contains(&w.name))
                })
                .map(|w| w.name.clone())
                .collect();
            for name in unsettled {
                store.interrupt_writer(&name)?;
                failure.get_or_insert_with(|| {
                    invalid("Writer lost its supervisor; explicit reconciliation required")
                });
            }
        }
        let mut joining = self
            .joining
            .lock()
            .map_err(|_| invalid("Writer join registry unavailable"))?;
        for name in names {
            joining.remove(&name);
        }
        failure.map_or(Ok(()), Err)
    }
    fn settle_worker(&self, name: &str, stopped: bool) -> io::Result<()> {
        let mut storage = self
            .store
            .lock()
            .map_err(|_| invalid("Spool unavailable during worker settlement"))?;
        let store = storage
            .as_mut()
            .ok_or_else(|| invalid("Spool missing during worker settlement"))?;
        if store
            .writers()?
            .iter()
            .any(|w| w.name == name && w.state == spool::WriterState::Running)
        {
            if stopped {
                store.stop_idle_writer(name)
            } else {
                store.interrupt_writer(name)
            }
        } else {
            Ok(())
        }
    }
    fn worker_loop(
        &self,
        session: &Session,
        name: &str,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        loop {
            if session.writer_live().is_err() {
                return self.settle_worker(name, true);
            }
            match catalog.try_read() {
                Ok(_catalog) => {
                    let result = self
                        .store
                        .lock()
                        .map_err(|_| invalid("Spool unavailable"))
                        .and_then(|mut storage| {
                            self.dispatch_policy(
                                session,
                                storage
                                    .as_mut()
                                    .ok_or_else(|| invalid("Spool unavailable"))?,
                                name,
                                guard,
                                false,
                                || {},
                            )
                        });
                    if result.is_err() {
                        return self.settle_worker(name, session.writer_live().is_err());
                    }
                }
                Err(std::sync::TryLockError::WouldBlock) => {}
                Err(_) => {
                    return self.settle_worker(name, false);
                }
            }
            // Catalog and storage are released while idle, including held queues.
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{fixture, rights, run};
    use super::*;
    use std::io::Write;
    use std::os::unix::{fs::OpenOptionsExt, net::UnixStream};
    use std::time::Instant;
    fn live(s: &mut Session) -> UnixStream {
        let (server, client) = UnixStream::pair().unwrap();
        s.writer_channel = Some(server);
        s.writer_catalog = Some(Arc::new(RwLock::new(())));
        s.writer_shutdown = Some(Arc::new(AtomicBool::new(false)));
        client
    }
    fn prepare(m: &Manager, s: &Session, q: &Path) {
        rights(q, s, L400Authority::All);
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(s.context.root.join(".synthetic-spool-fixture"))
            .unwrap();
        f.write_all(b"linux400-test-only").unwrap();
        run(
            m,
            s,
            "L400CRTWTR",
            "OUTQ(QSYS/FIXOUTQ) WTR(LOOP) DEST(SINK)",
        )
        .unwrap();
    }
    fn wait(mut predicate: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !predicate() {
            assert!(Instant::now() < deadline, "worker did not settle");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn state(m: &Manager) -> spool::WriterState {
        m.store.lock().unwrap().as_ref().unwrap().writers().unwrap()[0].state
    }
    fn injected(
        m: &Manager,
        s: &Session,
        panic_after_release: bool,
    ) -> std::sync::mpsc::Sender<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            rx.recv().unwrap();
            assert!(
                !panic_after_release,
                "synthetic writer crash after durable admission"
            );
            Ok(())
        });
        m.workers.lock().unwrap().insert(
            "LOOP".into(),
            Worker {
                session: s.job_id.clone(),
                stop: Arc::new(AtomicBool::new(false)),
                handle,
            },
        );
        tx
    }
    #[test]
    fn live_divergence_never_reconciles_or_returns_false_idempotent_start() {
        let (root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        {
            let mut storage = m.store.lock().unwrap();
            let store = storage.as_mut().unwrap();
            store.start_writer("LOOP").unwrap();
            store.interrupt_writer("LOOP").unwrap();
        }
        let release = injected(&m, &s, false);
        let before = std::fs::read(root.path().join(".spool/state.json")).unwrap();
        for (command, fields) in [
            ("L400STARTWTR", "WTR(LOOP)"),
            ("L400RECONWTR", "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)"),
            ("L400RUNWTR", "WTR(LOOP)"),
        ] {
            assert!(run(&m, &s, command, fields).is_err());
        }
        assert_eq!(
            std::fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        release.send(()).unwrap();
        wait(|| m.workers.lock().unwrap()["LOOP"].handle.is_finished());
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",
        )
        .unwrap();
        assert_eq!(state(&m), spool::WriterState::Stopped);
        assert!(m.workers.lock().unwrap().is_empty());
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn orphan_running_revalidates_authority_then_interrupts_without_adoption() {
        let (root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        m.store
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .start_writer("LOOP")
            .unwrap();
        let before = std::fs::read(root.path().join(".spool/state.json")).unwrap();
        rights(&q, &s, L400Authority::Change);
        assert!(run(&m, &s, "L400STARTWTR", "WTR(LOOP)").is_err());
        assert_eq!(
            std::fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        rights(&q, &s, L400Authority::All);
        assert!(run(&m, &s, "L400STARTWTR", "WTR(LOOP)").is_err());
        assert_eq!(state(&m), spool::WriterState::Interrupted);
        assert!(m.workers.lock().unwrap().is_empty());
        drop(m);
        let m = Manager::new(root.path());
        run(&m, &s, "L400DSPWTR", "WTR(LOOP)").unwrap();
        assert_eq!(state(&m), spool::WriterState::Interrupted);
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",
        )
        .unwrap();
        assert_eq!(state(&m), spool::WriterState::Stopped);
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn panic_after_claim_is_durable_interruption_even_for_session_shutdown() {
        let (root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        run(
            &m,
            &s,
            "L400SPOOL",
            "OUTQ(QSYS/FIXOUTQ) KEY(K1) NAME(REPORT) TEXT('synthetic')",
        )
        .unwrap();
        {
            let mut storage = m.store.lock().unwrap();
            let store = storage.as_mut().unwrap();
            store.start_writer("LOOP").unwrap();
            store.claim("LOOP").unwrap().unwrap();
        }
        let release = injected(&m, &s, true);
        release.send(()).unwrap();
        wait(|| m.workers.lock().unwrap()["LOOP"].handle.is_finished());
        assert!(m.stop_workers(Some(&s.job_id)).is_err());
        assert_eq!(state(&m), spool::WriterState::Interrupted);
        assert_eq!(
            m.store
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .file(1)
                .unwrap()
                .state,
            State::Interrupted
        );
        assert!(m.joining.lock().unwrap().is_empty());
        m.stop_workers(Some(&s.job_id)).unwrap();
        assert!(
            run(
                &m,
                &s,
                "L400RECONWTR",
                "WTR(LOOP) ACTION(DELIVERED) CONFIRM(*YES)"
            )
            .is_err()
        );
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",
        )
        .unwrap();
        assert_eq!(
            m.store
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .file(1)
                .unwrap()
                .state,
            State::Cancelled
        );
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn join_in_progress_remains_supervised_and_blocks_commands_until_settlement() {
        let (root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        m.store
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .start_writer("LOOP")
            .unwrap();
        let release = injected(&m, &s, false);
        let owner = m.clone();
        let session = s.job_id.clone();
        let joining = std::thread::spawn(move || owner.stop_workers(Some(&session)));
        wait(|| m.joining.lock().unwrap().contains_key("LOOP"));
        let before = std::fs::read(root.path().join(".spool/state.json")).unwrap();
        let display = run(&m, &s, "L400DSPWTR", "WTR(LOOP)").unwrap();
        let table = &display.tables[0];
        let index = table.columns.iter().position(|c| c == "LOOP").unwrap();
        assert_eq!(table.rows[0][index].as_deref(), Some("STOPPING"));
        assert!(m.stop_workers(Some(&s.job_id)).is_err());
        for (command, fields) in [
            ("L400STARTWTR", "WTR(LOOP)"),
            ("L400RUNWTR", "WTR(LOOP)"),
            ("L400RECONWTR", "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)"),
        ] {
            assert!(run(&m, &s, command, fields).is_err());
        }
        assert_eq!(
            std::fs::read(root.path().join(".spool/state.json")).unwrap(),
            before
        );
        release.send(()).unwrap();
        assert!(joining.join().unwrap().is_err());
        assert!(m.joining.lock().unwrap().is_empty());
        assert_eq!(state(&m), spool::WriterState::Interrupted);
        run(
            &m,
            &s,
            "L400RECONWTR",
            "WTR(LOOP) ACTION(CANCEL) CONFIRM(*YES)",
        )
        .unwrap();
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn continuous_delivers_later_admissions_once_and_repeat_start_is_idempotent() {
        let (_root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        for n in 1..=2 {
            run(
                &m,
                &s,
                "L400SPOOL",
                &format!("OUTQ(QSYS/FIXOUTQ) KEY(K{n}) NAME(REPORT) TEXT('synthetic {n}')"),
            )
            .unwrap();
            wait(|| {
                m.store
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .file(n)
                    .unwrap()
                    .state
                    == State::Delivered
            });
        }
        assert_eq!(
            std::fs::read_dir(s.context.root.join(".spool/synthetic-output"))
                .unwrap()
                .count(),
            2
        );
        run(&m, &s, "L400ENDWTR", "WTR(LOOP)").unwrap();
        wait(|| state(&m) == spool::WriterState::Stopped);
        m.stop_workers(None).unwrap();
        assert_eq!(
            std::fs::read_dir(s.context.root.join(".spool/synthetic-output"))
                .unwrap()
                .count(),
            2
        );
    }
    #[test]
    fn held_queue_stop_and_connection_close_settle_without_effect_or_adoption() {
        let (_root, m, mut s, _, q) = fixture();
        let client = live(&mut s);
        prepare(&m, &s, &q);
        run(&m, &s, "HLDOUTQ", "OUTQ(QSYS/FIXOUTQ)").unwrap();
        run(
            &m,
            &s,
            "L400SPOOL",
            "OUTQ(QSYS/FIXOUTQ) KEY(K1) NAME(REPORT) TEXT('synthetic')",
        )
        .unwrap();
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        drop(client);
        wait(|| state(&m) == spool::WriterState::Stopped);
        m.stop_workers(None).unwrap();
        assert!(!s.context.root.join(".spool/synthetic-output").exists());
        assert_eq!(
            m.store
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .file(1)
                .unwrap()
                .state,
            State::Ready
        );
    }
    #[test]
    fn idle_authority_revocation_interrupts_before_later_effect() {
        let (_root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        rights(&q, &s, L400Authority::Change);
        wait(|| state(&m) == spool::WriterState::Interrupted);
        m.stop_workers(None).unwrap();
        assert!(!s.context.root.join(".spool/synthetic-output").exists());
        assert!(run(&m, &s, "L400STARTWTR", "WTR(LOOP)").is_err());
    }
    #[test]
    fn stop_after_durable_claim_is_interrupted_without_output_or_replay() {
        let (_root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        let stop = Arc::new(AtomicBool::new(false));
        s.writer_stop = Some(stop.clone());
        run(
            &m,
            &s,
            "L400SPOOL",
            "OUTQ(QSYS/FIXOUTQ) KEY(K1) NAME(REPORT) TEXT('synthetic')",
        )
        .unwrap();
        let mut storage = m.store.lock().unwrap();
        let store = storage.as_mut().unwrap();
        store.start_writer("LOOP").unwrap();
        assert!(
            m.dispatch_policy(&s, store, "LOOP", None, false, || stop
                .store(true, Ordering::Release))
                .is_err()
        );
        assert_eq!(store.file(1).unwrap().state, State::Interrupted);
        assert_eq!(
            store.writers().unwrap()[0].state,
            spool::WriterState::Interrupted
        );
        assert!(!s.context.root.join(".spool/synthetic-output").exists());
        assert!(store.start_writer("LOOP").is_err());
    }
    #[test]
    fn uncertain_stop_persistence_reports_failure_and_never_reopens_in_supervisor() {
        let (root, m, mut s, _, q) = fixture();
        let _client = live(&mut s);
        prepare(&m, &s, &q);
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        let state = root.path().join(".spool/state.json");
        let saved = root.path().join(".spool/saved.json");
        std::fs::rename(&state, &saved).unwrap();
        std::fs::create_dir(&state).unwrap();
        assert!(m.stop_workers(None).is_err());
        assert!(
            m.stop_workers(None).is_err(),
            "drained handles must not hide poisoned durable state"
        );
        assert!(m.store.lock().unwrap().as_ref().unwrap().writers().is_err());
        std::fs::remove_dir(&state).unwrap();
        std::fs::rename(&saved, &state).unwrap();
        drop(m);
        let store = spool::Store::open(&root.path().join(".spool")).unwrap();
        assert_eq!(
            store.writers().unwrap()[0].state,
            spool::WriterState::Interrupted
        );
        assert!(!root.path().join(".spool/synthetic-output").exists());
    }
    #[test]
    fn daemon_shutdown_joins_workers_before_returning_and_requires_live_channel() {
        let (_root, m, mut s, _, q) = fixture();
        prepare(&m, &s, &q);
        assert!(run(&m, &s, "L400STARTWTR", "WTR(LOOP)").is_err());
        assert_eq!(state(&m), spool::WriterState::Stopped);
        let _client = live(&mut s);
        run(&m, &s, "L400STARTWTR", "WTR(LOOP)").unwrap();
        s.writer_shutdown
            .as_ref()
            .unwrap()
            .store(true, Ordering::Release);
        m.stop_workers(None).unwrap();
        assert_eq!(state(&m), spool::WriterState::Stopped);
        assert!(m.workers.lock().unwrap().is_empty());
    }
}
