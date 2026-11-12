//! Opt-in real SQL in the owned no-network container, never a configurable user DB.
use super::*;
use ::postgres::{Client, NoTls};
use std::os::unix::fs::OpenOptionsExt;

struct Fixture {
    _outer: tempfile::TempDir,
    root: PathBuf,
    name: String,
    oid: i64,
    control: Client,
    observer: Option<Client>,
    service: Option<Service>,
    session: Option<Session>,
    job: Option<Box<dyn crate::data::JobSession>>,
}
impl Fixture {
    fn new() -> Self {
        Self::new_with_transport(None)
    }
    fn new_with_transport(proxy: Option<&Path>) -> Self {
        Self::new_options(proxy, false)
    }
    fn new_lifecycle(proxy: Option<&Path>) -> Self {
        Self::new_options(proxy, true)
    }
    fn new_options(proxy: Option<&Path>, bootstrap: bool) -> Self {
        assert_eq!(
            std::env::var("L400_PRIVATE_PG_FIXTURE").as_deref(),
            Ok("original-20261112")
        );
        let source =
            fs::read_to_string("/fixture/admin.conf").expect("private container config required");
        let mut config: ::postgres::Config = source.parse().unwrap();
        assert_eq!(config.get_user(), Some("l4_fixture_admin"));
        assert_eq!(config.get_dbname(), Some("postgres"));
        assert!(
            matches!(config.get_hosts(), [::postgres::config::Host::Unix(p)] if p == Path::new("/fixture/socket"))
        );
        config.connect_timeout(Duration::from_secs(5));
        config.options("-c statement_timeout=5000 -c lock_timeout=2000");
        let mut control = config.connect(NoTls).unwrap();
        assert_eq!(
            control
                .query_one("SHOW listen_addresses", &[])
                .unwrap()
                .get::<_, String>(0),
            ""
        );
        let mut random = [0u8; 12];
        File::open("/dev/urandom")
            .unwrap()
            .read_exact(&mut random)
            .unwrap();
        let name = format!(
            "l4_original_{}",
            random
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        control
            .batch_execute(&format!("CREATE DATABASE \"{name}\""))
            .unwrap();
        let oid: i64 = control
            .query_one(
                "SELECT oid::bigint FROM pg_database WHERE datname=$1",
                &[&name],
            )
            .unwrap()
            .get(0);
        config.dbname(&name);
        let mut observer = config.connect(NoTls).unwrap();
        observer.batch_execute("CREATE TABLE public.fixture_markers(value text); GRANT SELECT,INSERT ON public.fixture_markers TO PUBLIC").unwrap();
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("root");
        private_directory(&root).unwrap();
        if bootstrap {
            crate::bootstrap_l400_root(&root).unwrap();
        }
        let path = outer.path().join("database.conf");
        let mut out = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        use std::io::Write;
        let mut product_config = source.replace("dbname=postgres", &format!("dbname={name}"));
        if let Some(proxy) = proxy {
            product_config = product_config
                .replace("host=/fixture/socket", &format!("host={}", proxy.display()));
            product_config.push_str(" sslmode=disable");
        }
        out.write_all(product_config.as_bytes()).unwrap();
        drop(out);
        let service = Service::bind(&root, &outer.path().join("service.sock"))
            .unwrap()
            .with_database(&path)
            .unwrap();
        let (channel, _peer) = UnixStream::pair().unwrap();
        let mut session = Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            service.database.clone(),
            service.lifetime_owner.lease().unwrap(),
        )
        .unwrap();
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                for name in ["QSYS", "QGPL"] {
                    if !root.join(name).exists() {
                        crate::object::create_library(&root, name).unwrap();
                    }
                }
            })
        })
        .unwrap();
        let job = session.database.take().unwrap();
        Self {
            _outer: outer,
            root,
            name,
            oid,
            control,
            observer: Some(observer),
            service: Some(service),
            session: Some(session),
            job: Some(job),
        }
    }
    fn sql(&mut self, sql: &str) -> crate::data::Result<CommandOutput> {
        self.job
            .as_mut()
            .unwrap()
            .execute_command("STRSQL", sql, "QGPL")
    }
    fn command(&mut self, command: &str, raw: &str) -> crate::data::Result<CommandOutput> {
        let session = self.session.as_ref().unwrap();
        crate::storage::with_runtime_lifetime(&session.lifetime, || {
            crate::context::with_context(&session.context, || {
                self.job
                    .as_mut()
                    .unwrap()
                    .execute_command(command, raw, "QGPL")
            })
        })
        .map_err(crate::data::Error::from)?
    }
    fn pid(&mut self) -> i32 {
        self.sql("SELECT pg_backend_pid()").unwrap().tables[0].rows[0][0]
            .as_ref()
            .unwrap()
            .parse()
            .unwrap()
    }
    fn assert_backend_gone(&mut self, pid: i32) {
        let until = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let count: i64 = self
                .observer
                .as_mut()
                .unwrap()
                .query_one(
                    "SELECT count(*) FROM pg_stat_activity WHERE pid=$1 AND datname=$2",
                    &[&pid, &self.name],
                )
                .unwrap()
                .get(0);
            if count == 0 {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "owned backend still active"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn stop_owner(&mut self) {
        self.session.take();
        self.service.take();
    }
    fn marker_count(&mut self) -> i64 {
        self.observer
            .as_mut()
            .unwrap()
            .query_one("SELECT count(*) FROM public.fixture_markers", &[])
            .unwrap()
            .get(0)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.job.take();
        self.session.take();
        self.service.take();
        crate::storage::close_sled_under(&self.root).unwrap();
        // Cleanup is confined to this new unique fixture database/role prefix.
        // This forced fixture disposal is NEVER evidence of product close success.
        self.observer.take();
        self.control
            .batch_execute(&format!("DROP DATABASE \"{}\" WITH (FORCE)", self.name))
            .unwrap();
        let prefix = format!("l400_{}_", self.oid);
        let roles = self
            .control
            .query(
                "SELECT rolname FROM pg_roles WHERE starts_with(rolname,$1)",
                &[&prefix],
            )
            .unwrap();
        for row in roles {
            let role: String = row.get(0);
            assert!(role.starts_with(&prefix));
            self.control
                .batch_execute(&format!("DROP ROLE \"{role}\""))
                .unwrap();
        }
    }
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_job_executes_with_live_original() {
    let mut f = Fixture::new();
    f.sql("INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    assert_eq!(f.marker_count(), 1);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn escaped_job_rejects_sql_after_original_owner_closes() {
    let mut f = Fixture::new();
    f.stop_owner();
    assert!(
        f.sql("INSERT INTO public.fixture_markers VALUES ('late')")
            .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_database_arc_retains_original_after_all_other_owners_drop() {
    let mut f = Fixture::new();
    let retained = f.service.as_ref().unwrap().database.clone().unwrap();
    f.job.take();
    f.stop_owner();
    let held = lock_catalog_root(&f.root).is_err();
    drop(retained);
    assert!(held);
    assert!(lock_catalog_root(&f.root).is_ok());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_job_retains_original_until_its_connection_and_database_are_destroyed() {
    let mut f = Fixture::new();
    f.stop_owner();
    let held = lock_catalog_root(&f.root).is_err();
    f.job.take();
    assert!(held);
    assert!(lock_catalog_root(&f.root).is_ok());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn foreign_scope_cannot_use_real_job() {
    let mut f = Fixture::new();
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("foreign");
    private_directory(&root).unwrap();
    let foreign = Service::bind(&root, &outer.path().join("s")).unwrap();
    let lease = foreign.lifetime_owner.lease().unwrap();
    assert!(
        crate::storage::with_runtime_lifetime(&lease, || f
            .sql("INSERT INTO public.fixture_markers VALUES ('foreign')"))
        .unwrap()
        .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn cancelled_scope_cannot_use_actual_admin_catalog() {
    let f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    });
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn cancellation_of_job_query_also_closes_administration_admission() {
    let mut f = Fixture::new();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.sql("SELECT 1").is_err())
    });
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn lock_substitution_rejects_actual_existing_job() {
    let mut f = Fixture::new();
    let lock = f.root.join(".runtime.lock");
    fs::rename(&lock, f.root.join("original.lock")).unwrap();
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(lock)
        .unwrap();
    assert!(
        f.sql("INSERT INTO public.fixture_markers VALUES ('changed')")
            .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn active_transaction_drop_observation_is_not_an_explicit_close_receipt() {
    let mut f = Fixture::new();
    f.sql("INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('uncommitted')")
        .unwrap();
    assert_eq!(f.marker_count(), 1);
    f.job.take();
    // PostgreSQL itself aborts uncommitted work on disconnect; no client repair.
    assert_eq!(f.marker_count(), 1);
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn explicit_idle_close_is_cached_and_backend_exit_is_observed_separately() {
    let mut f = Fixture::new();
    let pid = f.pid();
    f.sql("INSERT INTO public.fixture_markers VALUES ('kept')")
        .unwrap();
    f.job.as_mut().unwrap().close().unwrap();
    f.job.as_mut().unwrap().close().unwrap();
    f.assert_backend_gone(pid);
    assert!(f.sql("SELECT 1").is_err());
    assert_eq!(f.marker_count(), 1);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn explicit_close_of_active_transaction_does_not_commit_or_repair() {
    let mut f = Fixture::new();
    let pid = f.pid();
    f.sql("INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('pending')")
        .unwrap();
    f.job.as_mut().unwrap().close().unwrap();
    f.assert_backend_gone(pid);
    assert_eq!(f.marker_count(), 1);
    // Server disconnect semantics observed; client close is not a TX receipt.
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn closed_original_allows_only_owned_teardown_and_keeps_lease_until_drop() {
    let mut f = Fixture::new();
    let pid = f.pid();
    f.stop_owner();
    f.job.as_mut().unwrap().close().unwrap();
    f.assert_backend_gone(pid);
    assert!(lock_catalog_root(&f.root).is_err());
    f.job.take();
    assert!(lock_catalog_root(&f.root).is_ok());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn terminated_owned_backend_keeps_error_and_does_not_poison_other_jobs() {
    let mut f = Fixture::new();
    let pid = f.pid();
    let killed: bool = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE pid=$1 AND datname=$2",
            &[&pid, &f.name],
        )
        .unwrap()
        .get(0);
    assert!(killed);
    f.assert_backend_gone(pid);
    assert!(f.sql("SELECT 1").is_err());
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    let first = f.job.as_mut().unwrap().close().unwrap_err();
    let second = f.job.as_mut().unwrap().close().unwrap_err();
    assert_eq!(first.detail(), second.detail());
    let crate::data::Error::Database(failure) = first else {
        panic!("missing native driver cause");
    };
    assert_eq!(failure.diagnostic().unwrap().sqlstate, "57P01");
    let session = f.session.as_mut().unwrap();
    session.database = f.job.take();
    let error = session.close_database().unwrap_err();
    let Some(crate::data::Error::Database(cause)) = error
        .get_ref()
        .and_then(|e| e.downcast_ref::<crate::data::Error>())
    else {
        panic!("Session must retain native close cause");
    };
    assert_eq!(cause.diagnostic().unwrap().sqlstate, "57P01");
    assert!(session.database.is_some());
    assert!(session.close_database().is_err());
    f.job = session.database.take();
    let (channel, _peer) = UnixStream::pair().unwrap();
    let service = f.service.as_ref().unwrap();
    let mut other = Session::create_with_lifetime(
        &f.root,
        peer_credentials(&channel).unwrap(),
        service.database.clone(),
        service.lifetime_owner.lease().unwrap(),
    )
    .unwrap();
    other
        .database
        .as_mut()
        .unwrap()
        .execute_command("STRSQL", "SELECT 1", "QGPL")
        .unwrap();
    other.close_database().unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn known_administrative_unique_violation_does_not_poison_live_job() {
    let mut f = Fixture::new();
    f.command("CRTPF", "FILE(QGPL/ROWS)").unwrap();
    assert!(
        f.command("ADDPFM", "FILE(QGPL/ROWS) MBR(PF_MEMBER)")
            .is_err()
    );
    f.sql("SELECT 1").unwrap();
    f.job.as_ref().unwrap().catalog_rows("QGPL", "").unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_admin_effect_followed_by_revocation_is_reported_uncertain_without_replay() {
    let mut f = Fixture::new();
    f.command("CRTPF", "FILE(QGPL/ROWS)").unwrap();
    let mut owner = f.service.take();
    let result = crate::postgres::test_observers::with_observer(
        move |stage, sql| {
            if stage == "admin-after-sql" && sql.contains("INSERT INTO l400_catalog.members") {
                owner.take();
            }
        },
        || f.command("ADDPFM", "FILE(QGPL/ROWS) MBR(SECOND)"),
    );
    assert!(result.is_err());
    let n: i64 = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT count(*) FROM l400_catalog.members WHERE name='SECOND'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(n, 1);
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn commit_acknowledged_internally_but_revoked_before_return_is_not_caller_success() {
    let mut f = Fixture::new();
    f.sql("BEGIN; INSERT INTO public.fixture_markers VALUES ('committed')")
        .unwrap();
    let mut owner = f.service.take();
    let result = crate::postgres::test_observers::with_observer(
        move |stage, sql| {
            if stage == "job-after-result" && sql.trim() == "COMMIT" {
                owner.take();
            }
        },
        || f.sql("COMMIT"),
    );
    assert!(result.is_err());
    assert_eq!(f.marker_count(), 1);
    assert!(f.sql("COMMIT").is_err()); // no replay, no success inferred from the row
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn bound_database_rejects_standalone_and_foreign_original_admission() {
    let f = Fixture::new();
    let engine = f.service.as_ref().unwrap().database.clone().unwrap();
    let standalone =
        crate::service::DataAuthority::standalone(unsafe { libc::geteuid() }, "unbound").unwrap();
    assert!(engine.clone().open_session(standalone).is_err());
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("foreign");
    private_directory(&root).unwrap();
    let service = Service::bind(&root, &outer.path().join("sock")).unwrap();
    let (channel, _peer) = UnixStream::pair().unwrap();
    assert!(
        Session::create_with_lifetime(
            &root,
            peer_credentials(&channel).unwrap(),
            Some(engine),
            service.lifetime_owner.lease().unwrap()
        )
        .is_err()
    );
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn original_is_revalidated_after_waiting_for_actual_admin_lock() {
    let mut f = Fixture::new();
    let engine = f.service.as_ref().unwrap().database.clone().unwrap();
    let owner = f.service.take().unwrap();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (go_tx, go_rx) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        engine
            .postgres_fixture_database()
            .unwrap()
            .with_fixture_admin_lock(|| {
                ready_tx.send(()).unwrap();
                go_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                drop(owner);
            })
    });
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut go = Some(go_tx);
    let result = crate::postgres::test_observers::with_observer(
        move |stage, _| {
            if stage == "admin-before-lock"
                && let Some(tx) = go.take()
            {
                tx.send(()).unwrap();
            }
        },
        || f.job.as_ref().unwrap().catalog_rows("QGPL", ""),
    );
    holder.join().unwrap();
    assert!(result.is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn actual_job_thread_transfer_and_unwind_release_resources_before_original_lock() {
    let mut f = Fixture::new();
    let job = f.job.take().unwrap();
    f.stop_owner();
    assert!(lock_catalog_root(&f.root).is_err());
    let result = std::thread::spawn(move || {
        let _job = job;
        panic!("owned fixture unwind")
    })
    .join();
    assert!(result.is_err());
    assert!(lock_catalog_root(&f.root).is_ok());
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn real_running_query_cancellation_closes_only_its_job_without_replay() {
    let mut f = Fixture::new();
    let pid = f.pid();
    let mut job = f.job.take().unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let worker_flag = cancelled.clone();
    let worker = std::thread::spawn(move || {
        crate::cancellation::scope(worker_flag, || {
            let result = job.execute_command("STRSQL", "SELECT pg_sleep(10)", "QGPL");
            (result, job)
        })
    });
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let active:bool=f.observer.as_mut().unwrap().query_one("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE pid=$1 AND datname=$2 AND state='active' AND query LIKE '%pg_sleep%')",&[&pid,&f.name]).unwrap().get(0);
        if active {
            break;
        }
        if std::time::Instant::now() > until {
            cancelled.store(true, Ordering::Release);
            let _ = worker.join();
            panic!("owned query did not reach active boundary");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    cancelled.store(true, Ordering::Release);
    let (result, job) = worker.join().unwrap();
    assert!(result.is_err());
    f.job = Some(job);
    f.assert_backend_gone(pid);
    assert!(f.sql("SELECT 1").is_err());
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn closed_database_constructor_rejects_before_reading_configuration() {
    let mut f = Fixture::new();
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    let missing = f._outer.path().join("never-created.conf");
    f.stop_owner();
    let error = crate::postgres::Database::from_config_file_with_lifetime(&missing, lease)
        .err()
        .unwrap();
    assert!(!format!("{error}").contains("No such file"));
    assert!(!missing.exists());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn administrative_transaction_rollback_on_drop_is_observed_but_not_a_job_receipt() {
    let mut f = Fixture::new();
    let admin_pid:i32=f.observer.as_mut().unwrap().query_one("SELECT pid FROM pg_stat_activity WHERE datname=$1 AND usename=current_user AND pid<>pg_backend_pid()",&[&f.name]).unwrap().get(0);
    let mut owner = f.service.take();
    let result = crate::postgres::test_observers::with_observer(
        move |stage, sql| {
            if stage == "admin-after-sql" && sql.contains("INSERT INTO l400_catalog.objects") {
                owner.take();
            }
        },
        || f.command("CRTPF", "FILE(QGPL/ROLLBACK)"),
    );
    assert!(result.is_err());
    let n: i64 = f
        .observer
        .as_mut()
        .unwrap()
        .query_one(
            "SELECT count(*) FROM l400_catalog.objects WHERE name='ROLLBACK'",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(n, 0);
    let status=f.observer.as_mut().unwrap().query_one("SELECT state,xact_start IS NULL,query FROM pg_stat_activity WHERE pid=$1 AND datname=$2",&[&admin_pid,&f.name]).unwrap();
    assert_eq!(status.get::<_, String>(0), "idle");
    assert!(status.get::<_, bool>(1));
    assert_eq!(status.get::<_, String>(2), "ROLLBACK");
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn partial_job_constructor_retains_real_created_role_without_retry_or_adoption() {
    let mut f = Fixture::new();
    let engine = f.service.as_ref().unwrap().database.clone();
    let lease = f.session.as_ref().unwrap().lifetime.clone();
    let mut owner = f.service.take();
    let prefix = format!("l400_{}_j_", f.oid);
    let before: i64 = f
        .control
        .query_one(
            "SELECT count(*) FROM pg_roles WHERE starts_with(rolname,$1)",
            &[&prefix],
        )
        .unwrap()
        .get(0);
    let (channel, _peer) = UnixStream::pair().unwrap();
    let result = crate::postgres::test_observers::with_observer(
        move |stage, sql| {
            if stage == "admin-after-sql"
                && sql.starts_with("CREATE ROLE ")
                && sql.contains(" LOGIN ")
            {
                owner.take();
            }
        },
        || {
            Session::create_with_lifetime(
                &f.root,
                peer_credentials(&channel).unwrap(),
                engine,
                lease,
            )
        },
    );
    assert!(result.is_err());
    let after: i64 = f
        .control
        .query_one(
            "SELECT count(*) FROM pg_roles WHERE starts_with(rolname,$1)",
            &[&prefix],
        )
        .unwrap()
        .get(0);
    assert_eq!(after, before + 1);
    assert!(lock_catalog_root(&f.root).is_err());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn original_root_replacement_rejects_new_sql_and_preserves_old_directory() {
    let mut f = Fixture::new();
    let retained = f._outer.path().join("original-root");
    fs::rename(&f.root, &retained).unwrap();
    private_directory(&f.root).unwrap();
    assert!(
        f.sql("INSERT INTO public.fixture_markers VALUES ('wrong-root')")
            .is_err()
    );
    assert_eq!(f.marker_count(), 0);
    assert!(retained.join(".runtime.lock").exists());
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn foreign_context_without_runtime_scope_cannot_borrow_authenticated_job() {
    let mut f = Fixture::new();
    let mut context = f.session.as_ref().unwrap().context.clone();
    context.qtemp = f._outer.path().join("foreign-qtemp");
    assert!(
        crate::context::with_context(&context, || f
            .sql("INSERT INTO public.fixture_markers VALUES ('foreign-context')"))
        .is_err()
    );
    assert_eq!(f.marker_count(), 0);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn caught_unwind_after_real_sql_result_cannot_reuse_job_or_invent_close_success() {
    let mut f = Fixture::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::postgres::test_observers::with_observer(
            |stage, sql| {
                if stage == "job-after-result"
                    && sql.starts_with("INSERT INTO public.fixture_markers")
                {
                    panic!("owned SQL result unwind");
                }
            },
            || f.sql("INSERT INTO public.fixture_markers VALUES ('committed')"),
        )
    }));
    assert!(result.is_err());
    assert_eq!(f.marker_count(), 1);
    assert!(f.sql("SELECT 1").is_err());
    assert!(f.job.as_ref().unwrap().catalog_rows("QGPL", "").is_err());
    f.job.as_mut().unwrap().close().unwrap();
}

#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn terminal_sql_job_cannot_fall_through_to_mutate_homonymous_legacy_file() {
    let mut f = Fixture::new();
    f.command("CRTPF", "FILE(QGPL/ROWS)").unwrap();
    let path = f.root.join("QGPL/ROWS");
    let session = f.session.as_ref().unwrap();
    crate::storage::with_runtime_lifetime(&session.lifetime, || {
        crate::context::with_context(&session.context, || {
            fs::write(&path, b"legacy content").unwrap();
            crate::object::catalog_object(&path, "*FILE", Some("PF"), Some("fixture")).unwrap();
            super::catalog::filesystem_authority(
                "GRTOBJAUT",
                "OBJ(QGPL/ROWS) OBJTYPE(*FILE) USER(*PUBLIC) AUT(*USE)",
            )
            .unwrap();
        })
    })
    .unwrap();
    let before = crate::auth::get_object_authorities(&path).unwrap();
    crate::cancellation::scope(Arc::new(AtomicBool::new(true)), || {
        assert!(f.sql("SELECT 1").is_err())
    });
    let session = f.session.as_mut().unwrap();
    session.database = f.job.take();
    let response = session.execute(Request {
        version: PROTOCOL_VERSION,
        command: "GRTOBJAUT".into(),
        arguments: "OBJ(QGPL/ROWS) OBJTYPE(*FILE) USER(*PUBLIC) AUT(*ALL)"
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        structured: false,
    });
    assert!(!response.succeeded());
    assert!(
        response.message.contains("session")
            || response.message.contains("cancelled")
            || response.message.contains("closed")
    );
    assert_eq!(crate::auth::get_object_authorities(&path).unwrap(), before);
    assert_eq!(fs::read(&path).unwrap(), b"legacy content");
    f.job = session.database.take();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn healthy_known_catalog_absence_preserves_legacy_authority_fallback() {
    let mut f = Fixture::new();
    let path = f.root.join("QGPL/LEGACY");
    let session = f.session.as_ref().unwrap();
    crate::storage::with_runtime_lifetime(&session.lifetime, || {
        crate::context::with_context(&session.context, || {
            fs::write(&path, b"own legacy").unwrap();
            crate::object::catalog_object(&path, "*FILE", Some("PF"), Some("fixture")).unwrap();
        })
    })
    .unwrap();
    let session = f.session.as_mut().unwrap();
    session.database = f.job.take();
    let response = session.execute(Request {
        version: PROTOCOL_VERSION,
        command: "DSPOBJAUT".into(),
        arguments: "OBJ(QGPL/LEGACY) OBJTYPE(*FILE)"
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        structured: true,
    });
    assert!(response.succeeded(), "{}", response.message);
    assert!(!response.tables.is_empty());
    f.job = session.database.take();
}

mod wire_faults;
