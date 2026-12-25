//! Actual administrative BEGIN failures. Only own private PG connections are
//! terminated/cut; no error/client/health replacement and no synthetic return.
use super::*;
use std::error::Error as _;
fn actual_begin_failure(builder: bool, transport: bool) {
    let mut relay = Relay::new();
    let mut f = Fixture::new_with_transport(Some(relay.path()));
    let health = f.job.as_ref().unwrap().resource_health().unwrap();
    assert!(health.usable());
    let admin_pid = f
        .service
        .as_ref()
        .unwrap()
        .database
        .as_ref()
        .unwrap()
        .postgres_fixture_database()
        .unwrap()
        .fixture_administration_pid()
        .unwrap();
    let observer = Arc::new(Mutex::new(f.observer.take().unwrap()));
    let target = observer
        .lock()
        .unwrap()
        .query_one(
            "SELECT datname,usename,pid<>pg_backend_pid() FROM pg_stat_activity WHERE pid=$1",
            &[&admin_pid],
        )
        .unwrap();
    assert_eq!(target.get::<_, String>(0), f.name);
    assert_eq!(target.get::<_, String>(1), "l4_fixture_admin");
    assert!(target.get::<_, bool>(2));
    let visits = Arc::new(AtomicUsize::new(0));
    let count = visits.clone();
    let control = observer.clone();
    if transport {
        relay.arm(CUT_ADMIN_BEGIN);
    }
    let result = crate::postgres::test_observers::with_observer(
        move |stage, branch| {
            if stage == "admin-before-begin" && branch == if builder { "builder" } else { "borrow" }
            {
                count.fetch_add(1, Ordering::SeqCst);
                if !transport {
                    let killed: bool = control
                        .lock()
                        .unwrap()
                        .query_one("SELECT pg_terminate_backend($1)", &[&admin_pid])
                        .unwrap()
                        .get(0);
                    assert!(
                        killed,
                        "only the exact owned admin backend may be terminated"
                    );
                }
            }
        },
        || {
            if builder {
                f.job
                    .as_mut()
                    .unwrap()
                    .check_integrity("QGPL", "ABSENT", None)
                    .map(|_| ())
            } else {
                f.command("CRTPF", "FILE(QGPL/BEGINFAIL)").map(|_| ())
            }
        },
    );
    assert_eq!(
        visits.load(Ordering::SeqCst),
        1,
        "must reach actual selected BEGIN constructor"
    );
    let error = result.unwrap_err();
    let crate::data::Error::Database(ref failure) = error else {
        panic!("native administrative SQL cause required");
    };
    assert_eq!(failure.backend(), "PostgreSQL");
    let native = failure
        .source()
        .unwrap()
        .downcast_ref::<::postgres::Error>()
        .expect("original driver error, not flattened text");
    if transport {
        assert!(native.as_db_error().is_none());
    } else {
        // The sync caller may see the native closed-connection error if the
        // real FATAL arrives before BEGIN is queued; the relay independently
        // observes the unmodified server ErrorResponse code, never invents it.
        assert!(
            native
                .as_db_error()
                .is_none_or(|e| e.code().code() == "57P01")
        );
        assert_eq!(relay.shared.snapshot().admin_fatal_replies, 1);
    }
    let usable = health.usable();
    let reuse = f.sql("INSERT INTO public.fixture_markers VALUES ('forbidden-after-begin')");
    let markers: i64 = observer
        .lock()
        .unwrap()
        .query_one("SELECT count(*) FROM public.fixture_markers", &[])
        .unwrap()
        .get(0);
    if transport {
        assert_eq!(relay.shared.snapshot().admin_begin_cuts, 1);
    }
    println!(
        "ACTUAL BEGIN builder={builder} transport={transport} native_preserved=true sqlstate={:?} health_usable={usable} reuse_ok={} observed_markers={markers}",
        failure.diagnostic().map(|d| &d.sqlstate),
        reuse.is_ok()
    );
    // Assert after independent observations so the red attempt proves reuse.
    assert!(
        !usable,
        "fatal BEGIN must immediately poison this Job health"
    );
    assert!(
        reuse.is_err(),
        "same Job must reject later effects without replay"
    );
    assert_eq!(markers, 0);
    f.observer = Some(
        Arc::try_unwrap(observer)
            .ok()
            .expect("hook released independent observer")
            .into_inner()
            .unwrap(),
    );
    relay.close().unwrap();
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn fatal_admin_borrow_begin_poison_is_immediate_and_native() {
    actual_begin_failure(false, false);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn fatal_admin_builder_begin_poison_is_immediate_and_native() {
    actual_begin_failure(true, false);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn transport_admin_borrow_begin_poison_is_immediate_and_native() {
    actual_begin_failure(false, true);
}
#[test]
#[ignore = "explicit owned PostgreSQL container only"]
fn transport_admin_builder_begin_poison_is_immediate_and_native() {
    actual_begin_failure(true, true);
}
