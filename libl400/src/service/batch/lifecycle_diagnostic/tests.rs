use super::*;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

fn original_scope<T>(session: &Session, run: impl FnOnce() -> T) -> T {
    crate::storage::with_runtime_lifetime(&session.lifetime, || {
        crate::context::with_context(&session.context, run)
    })
    .unwrap()
}

struct Fixture {
    viewer: Option<Session>,
    worker: Option<Session>,
    service: Option<super::super::super::Service>,
    control: Option<Arc<Control>>,
    manager: Option<Arc<Manager>>,
    number: u64,
    root: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        let service =
            super::super::super::Service::bind(root.path(), &root.path().join("s")).unwrap();
        let session = || {
            let (channel, _) = UnixStream::pair().unwrap();
            Session::create_with_lifetime(
                root.path(),
                super::super::super::peer_credentials(&channel).unwrap(),
                None,
                service.lifetime_owner.lease().unwrap(),
            )
            .unwrap()
        };
        let viewer = session();
        let worker = session();
        // A real executable image and real compiler-manifest codec, no compiler
        // execution or fake callable/Resource type is needed for this fixture.
        let path = root.path().join("QGPL/TRUE");
        fs::copy("/bin/true", &path).unwrap();
        crate::catalog_object(&path, "*PGM", Some("C"), None).unwrap();
        crate::storage::write_toolchain_manifest(&path, "c400c", env!("CARGO_PKG_VERSION"), None)
            .unwrap();
        // Service::bind already owns this Scheduler. Reuse that exact owner;
        // an additional Manager::open must continue failing its exclusive lock.
        let manager = service.batch.clone();
        let response = original_scope(&viewer, || {
            super::super::tests::request(
                &manager,
                &viewer,
                "SBMJOB",
                "CMD(CALL PGM(QGPL/TRUE)) JOB(TEST)",
            )
        })
        .unwrap();
        let number: u64 = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        {
            let mut store = manager.store.lock().unwrap();
            let job = store.claim_next().unwrap().unwrap();
            assert_eq!(job.number, number);
            store
                .bind_session(
                    number,
                    worker.job_id.clone().try_into().unwrap(),
                    &job.context,
                )
                .unwrap();
        }
        let control = Control::new(manager.store.clone(), number);
        manager
            .controls
            .lock()
            .unwrap()
            .insert(number, control.clone());
        Self {
            viewer: Some(viewer),
            worker: Some(worker),
            service: Some(service),
            control: Some(control),
            manager: Some(manager),
            number,
            root,
        }
    }
    fn manager(&self) -> &Arc<Manager> {
        self.manager.as_ref().unwrap()
    }
    fn control(&self) -> &Arc<Control> {
        self.control.as_ref().unwrap()
    }
    fn viewer(&self) -> &Session {
        self.viewer.as_ref().unwrap()
    }
    fn reap(&self) {
        original_scope(self.worker.as_ref().unwrap(), || {
            super::super::super::call::fixture_observe_owned_wait(
                self.worker.as_ref().unwrap(),
                self.control().clone(),
            )
        })
        .unwrap();
    }
    fn query(&self) -> io::Result<Response> {
        crate::storage::with_runtime_lifetime(&self.viewer().lifetime, || {
            crate::context::with_context(&self.viewer().context, || {
                super::super::tests::request(
                    self.manager(),
                    self.viewer(),
                    "WRKJOB",
                    &format!("JOB({})", self.number),
                )
            })
        })?
    }
    fn fact(response: &Response, name: &str) -> String {
        response.tables[1]
            .rows
            .iter()
            .find(|r| r[0].as_deref() == Some(name))
            .unwrap()[1]
            .clone()
            .unwrap()
    }
    fn conservative(response: &Response) {
        for (name, value) in [
            ("LIFECYCLE_DECISION", "RetainOnly"),
            ("CALLER_DELIVERY", "NotRecorded"),
            ("EXTERNAL_EFFECTS", "NotAttested"),
            ("SESSION_AND_QTEMP_CLOSE", "NOT_CERTIFIED"),
            ("PROCESS_GROUP_CLOSURE", "NOT_CERTIFIED"),
        ] {
            assert_eq!(Self::fact(response, name), value);
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.viewer.take();
        self.worker.take();
        self.service.take();
        self.control.take();
        self.manager.take();
        crate::storage::close_sled_under(self.root.path()).unwrap();
    }
}

#[test]
fn the_selected_job_accepts_only_a_complete_read_only_observation() {
    use crate::service::JobView;
    let fixture = Fixture::new();
    let response = fixture.query().unwrap();
    let jobs = JobView::decode(&response).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].number, fixture.number);
    // WRKJOB may lose the live control between sampling and publication.
    // A race is an observation, never a reason to discard the durable job.
    let mut changed = fixture.query().unwrap();
    changed.tables[1] = table(
        "CHANGED_DURING_SAMPLE",
        "UNAVAILABLE",
        "UNAVAILABLE",
        "UNAVAILABLE",
        None,
    );
    assert_eq!(JobView::decode(&changed).unwrap()[0].number, fixture.number);
    let bytes = serde_json::to_vec(&response).unwrap();
    for fault in 0..8 {
        let mut bad: Response = serde_json::from_slice(&bytes).unwrap();
        match fault {
            0 => {
                bad.tables[1].rows.pop();
            }
            1 => bad.tables[1].rows[1] = bad.tables[1].rows[0].clone(),
            2 => bad.tables[1].columns[0] = "UNKNOWN".into(),
            3 => bad.tables[1].rows[0][1] = Some("Recovered".into()),
            4 => bad.tables[1].rows[1][1] = None,
            5 => bad.tables[1].rows[1].push(None),
            6 => bad.tables.push(fixture.query().unwrap().tables.remove(1)),
            _ => {
                let mut second = bad.tables[0].rows[0].clone();
                second[0] = Some((fixture.number + 1).to_string());
                bad.tables[0].rows.push(second);
            }
        }
        assert!(JobView::decode(&bad).is_err(), "detail fault {fault}");
    }
}

#[test]
fn real_owned_wait_is_visible_in_actual_wrkjob_without_terminal_promotion() {
    let f = Fixture::new();
    f.reap();
    let before = serde_json::to_vec(f.manager().store.lock().unwrap().snapshot().unwrap()).unwrap();
    let response = f.query().unwrap();
    Fixture::conservative(&response);
    assert_eq!(
        Fixture::fact(&response, "OWNED_PRIMARY_WAIT"),
        "OBSERVED_AT_OWNED_WAIT"
    );
    assert!(response.message.contains("OBSERVED_AT_OWNED_WAIT"));
    assert_eq!(
        f.manager().store.lock().unwrap().snapshot().unwrap().jobs[&f.number].state,
        JobState::Running
    );
    assert_eq!(
        before,
        serde_json::to_vec(f.manager().store.lock().unwrap().snapshot().unwrap()).unwrap()
    );
}
#[test]
fn durable_result_and_empty_groups_cannot_mint_a_wait_observation() {
    let f = Fixture::new();
    f.control().state.lock().unwrap().outcome = Some(JobResult::Exit(0));
    let response = f.query().unwrap();
    Fixture::conservative(&response);
    assert_eq!(
        Fixture::fact(&response, "OWNED_PRIMARY_WAIT"),
        "NOT_RECORDED"
    );
}
#[test]
fn actual_empty_resource_finish_is_not_called_closed() {
    let f = Fixture::new();
    f.reap();
    let (_, report) = super::super::super::own_services::Job::for_channel()
        .finish_with_report(f.worker.as_ref().unwrap());
    f.control().note_resource_cleanup(report);
    let response = f.query().unwrap();
    Fixture::conservative(&response);
    assert_eq!(
        Fixture::fact(&response, "LAST_RESOURCE_FINISH_BOUNDARY"),
        "NO_ACTIVE_RESOURCE_OBSERVED"
    );
}
#[test]
fn another_sessions_actual_finish_is_not_adopted() {
    let f = Fixture::new();
    f.reap();
    let (_, report) =
        super::super::super::own_services::Job::for_channel().finish_with_report(f.viewer());
    f.control().note_resource_cleanup(report);
    assert_eq!(
        Fixture::fact(&f.query().unwrap(), "LAST_RESOURCE_FINISH_BOUNDARY"),
        "NOT_RECORDED"
    );
}
#[test]
fn retired_control_leaves_live_facts_unavailable_even_with_durable_success() {
    let f = Fixture::new();
    f.reap();
    f.manager()
        .store
        .lock()
        .unwrap()
        .finish(f.number, JobResult::Exit(0))
        .unwrap();
    f.manager().controls.lock().unwrap().remove(&f.number);
    let response = f.query().unwrap();
    Fixture::conservative(&response);
    assert_eq!(
        Fixture::fact(&response, "OWNED_PRIMARY_WAIT"),
        "UNAVAILABLE"
    );
}
#[test]
fn wait_receipt_rejects_another_original_root() {
    let f = Fixture::new();
    f.reap();
    let other = Fixture::new();
    let identity = f.manager().store.lock().unwrap().snapshot().unwrap().jobs[&f.number]
        .process
        .clone()
        .unwrap();
    let state = f.control().state.lock().unwrap();
    assert!(
        !state
            .reaped_child
            .as_ref()
            .unwrap()
            .matches(other.viewer(), &identity)
            .unwrap()
    );
}
#[test]
fn cancellation_and_catalog_revocation_withhold_live_facts() {
    let f = Fixture::new();
    f.reap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.query().is_err())
    });
    let queue = f.root.path().join("QSYS/QBATCH");
    xattr::set(&queue, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
    crate::auth::set_object_authorities(
        &queue,
        &std::collections::HashMap::from([(
            f.viewer().context.identity.profile.clone(),
            crate::auth::L400Authority::Exclude,
        )]),
    )
    .unwrap();
    assert_eq!(
        Fixture::fact(&f.query().unwrap(), "OWNED_PRIMARY_WAIT"),
        "UNAVAILABLE"
    );
}
#[test]
fn scheduler_lock_is_released_before_waiting_for_control_state() {
    let f = Fixture::new();
    f.reap();
    let control = f.control().clone();
    let store = f.manager().store.clone();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (sample_tx, sample_rx) = mpsc::channel();
    let holder = std::thread::spawn(move || {
        let held = control.state.lock().unwrap();
        ready_tx.send(()).unwrap();
        sample_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let available = store.try_lock().is_ok();
        drop(held);
        available
    });
    ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    BEFORE_STATE
        .with(|slot| *slot.borrow_mut() = Some(Box::new(move || sample_tx.send(()).unwrap())));
    let result = f.query();
    let available = holder.join().unwrap();
    assert!(
        available,
        "WRKJOB held scheduler while waiting for Control.state"
    );
    Fixture::conservative(&result.unwrap());
}
#[test]
fn changed_catalog_identity_does_not_expose_an_old_scope() {
    let f = Fixture::new();
    f.reap();
    xattr::set(
        f.root.path().join("QSYS/QBATCH"),
        crate::object::L400_ID_ATTR,
        b"substituted-queue",
    )
    .unwrap();
    assert_eq!(
        Fixture::fact(&f.query().unwrap(), "OWNED_PRIMARY_WAIT"),
        "UNAVAILABLE"
    );
}

#[test]
fn closing_original_service_owner_withholds_the_live_diagnostic() {
    let mut f = Fixture::new();
    f.reap();
    f.service.take();
    assert!(f.query().is_err());
}

#[path = "tests/active_resource.rs"]
mod active_resource;
