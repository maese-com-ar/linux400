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
        let mut workers = self
            .workers
            .lock()
            .map_err(|_| invalid("Writer supervisor unavailable"))?;
        let finished: Vec<_> = workers
            .iter()
            .filter(|(_, w)| w.handle.is_finished())
            .map(|(n, _)| n.clone())
            .collect();
        for name in finished {
            workers
                .remove(&name)
                .unwrap()
                .handle
                .join()
                .map_err(|_| invalid("Writer worker panicked; inspect/recover before restart"))??;
        }
        if let Some(w) = workers.get(name) {
            if w.session == session.job_id && !w.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            return Err(invalid(
                "Writer already supervised by a live session; stop first",
            ));
        }
        if workers.len() >= 64 {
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
    pub(in crate::service) fn stop_workers(&self, session: Option<&str>) -> io::Result<()> {
        let handles = match self.workers.lock() {
            Ok(mut workers) => {
                let names: Vec<_> = workers
                    .iter()
                    .filter(|(_, w)| session.is_none_or(|s| w.session == s))
                    .map(|(n, _)| n.clone())
                    .collect();
                names
                    .into_iter()
                    .filter_map(|n| workers.remove(&n))
                    .collect::<Vec<_>>()
            }
            Err(_) => return Err(invalid("Writer supervisor unavailable")),
        };
        for w in &handles {
            w.stop.store(true, Ordering::Release);
        }
        let mut failure = None;
        for w in handles {
            let result = w
                .handle
                .join()
                .map_err(|_| invalid("Writer worker panicked; recovery required"))
                .and_then(|r| r);
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
        }
        if failure.is_none() {
            let storage = self
                .store
                .lock()
                .map_err(|_| invalid("Spool unavailable after worker join"))?;
            if let Some(store) = storage.as_ref() {
                let writers = store.writers()?;
                if session.is_none()
                    && writers
                        .iter()
                        .any(|w| w.state == spool::WriterState::Running)
                {
                    return Err(invalid(
                        "Writer remains Running after supervisor shutdown; recovery required",
                    ));
                }
            }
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
