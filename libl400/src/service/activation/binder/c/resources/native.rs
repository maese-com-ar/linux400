use super::*;
use crate::service::activation::{
    binder::imports::{
        Graph, Limits,
        resources::{self as res, Display, DisplayLoan, Scope, tests as ed},
    },
    tests::Fixture,
};
use crate::{
    auth::{self, L400Authority},
    object,
};
use l400_dspf::Event;
use l400_format_bindings::response::exchange::Input as EventInput;
use l400_sql_session::{Session, Transaction, TransactionState};
use std::{fs, sync::RwLock};
type P = Provider<ed::State>;
unsafe extern "C" {
    fn own_c_resource_root_v1(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn own_c_resource_capacity(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn own_c_resource_wrong_abi(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn own_c_resource_wrong_signature(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn own_c_resource_caught(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
}
fn host_step(
    p: &mut P,
    a: &mut Arguments<'_>,
    c: &mut res::Context<'_, '_, P>,
) -> Result<Option<String>, String> {
    ed::leaf(p.state_mut(), a, c)
}
fn source() -> Vec<u8> {
    let mut bytes = vec![];
    for part in [
        include_bytes!("fixture.c").as_slice(),
        include_bytes!("native.rs").as_slice(),
        include_bytes!("root.h").as_slice(),
        include_bytes!("step.h").as_slice(),
        include_bytes!("../../../../../../include/l400_service_resources_v1.h").as_slice(),
        include_bytes!("../../imports/resources/tests.rs").as_slice(),
    ] {
        bytes.extend((part.len() as u32).to_le_bytes());
        bytes.extend(part);
    }
    bytes
}
fn install(f: &Fixture, name: &str, bytes: &[u8], id: &str) {
    let from = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, bytes).unwrap();
    for a in xattr::list(&from).unwrap() {
        xattr::set(&path, &a, &xattr::get(&from, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(
    f: &Fixture,
    requirements: res::Requirements,
    entry: NativeEntry,
) -> (Binder<P>, Descriptor) {
    let step = contract("STEP");
    let leaf = res::registry(
        res::descriptor(
            "STEP".into(),
            "own-reviewed-Rust-resource-provider".into(),
            vec![step.clone()],
        ),
        res::profile(vec![]),
        requirements,
        source(),
        vec![res::LinkedExport {
            contract: step,
            entry: host_step,
        }],
        || Ok(Provider::host_state(ed::state())),
    )
    .unwrap();
    let import = Import {
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        ..dependency()
    };
    let e = contract("ROOT");
    // SAFETY: own reviewed linked C fixture keeps Rust state opaque, uses only
    // generated ABI3 headers, synchronous scoped callbacks and valid own spans.
    let root = unsafe {
        registry(
            res::descriptor("CROOT".into(), "own-reviewed-C11".into(), vec![e.clone()]),
            res::profile(vec![import.clone()]),
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            source(),
            vec![Definition { contract: e, entry }],
            vec![borrowed::ImportDefinition {
                alias: import.alias,
                contract: import.export,
            }],
            || Ok(ed::state()),
        )
    }
    .unwrap();
    let d = root.descriptor().clone();
    install(f, "ROOT", &root.artifact().unwrap(), "own-c-root");
    install(f, "STEP", &leaf.artifact().unwrap(), "own-step");
    (Binder::new(2, 8, vec![root, leaf]).unwrap(), d)
}
fn limits() -> Limits {
    Limits {
        work: 40,
        calls: 8,
        depth: 8,
    }
}
fn denied(g: &Graph<'_, P>, s: &mut Scope<'_, ed::Synthetic>, e: &Export, mode: &str) {
    let mut out = [165; 256];
    assert!(
        g.invoke_with_resources(s, e, &[mode], limits(), &mut out)
            .is_err()
    );
    assert_eq!(out, [165; 256]);
}
fn call(g: &Graph<'_, P>, s: &mut Scope<'_, ed::Synthetic>, e: &Export, mode: &str) -> Reply {
    let mut out = [165; 256];
    let n = g
        .invoke_with_resources(s, e, &[mode], limits(), &mut out)
        .unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
#[test]
fn headers_are_exact_emission_and_old_abi2_headers_are_not_modified() {
    assert_eq!(
        contract("ROOT").c_resources_header("own_root").unwrap(),
        include_str!("root.h")
    );
    assert_eq!(
        dependency().c_resources_header("own_step").unwrap(),
        include_str!("step.h")
    );
    assert!(
        include_str!("../../../../../../include/l400_service_borrowed_v1.h")
            .contains("L400_SERVICE_BORROWED_ABI=2")
    );
}
#[test]
fn real_c_entry_calls_rust_sql_display_resources_and_returns_exact_cf_ca_cancel() {
    for (key, flag, amount) in [
        (Some(17), "1", "9007199254740992.03"),
        (Some(12), "1", "37.00"),
        (None, "3", "37.00"),
    ] {
        let f = Fixture::new();
        let mut cat = ed::catalog(&f, 0);
        let prepared = ed::prepared(&mut cat);
        let mut screen = ed::Screen {
            events: [
                EventInput::Event(Event::Replace("9007199254740992.03".into())),
                key.map_or(EventInput::Cancel, |k| {
                    EventInput::Event(Event::Function(k))
                }),
            ]
            .into(),
            ..Default::default()
        };
        {
            let mut loan =
                DisplayLoan::new("SCREEN".into(), prepared, &mut cat, &mut screen).unwrap();
            let (b, d) = setup(
                &f,
                res::Requirements {
                    cl: false,
                    sql: true,
                    display: Some(loan.contract().clone()),
                },
                own_c_resource_root_v1,
            );
            let o = f.owner(0);
            let j = b.open(&o).unwrap();
            let lock = RwLock::new(());
            let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
            let (driver, trace) = ed::Synthetic::new();
            let mut sql = Session::new(driver);
            sql.transaction(Transaction::Begin).unwrap();
            let mut scope = Scope::new(&b, &o, &j, &mut sql, Some(&mut loan)).unwrap();
            let reply = call(&g, &mut scope, &d.exports[0], "9");
            assert_eq!(reply.values, vec![(1, amount.into())]);
            assert_eq!(reply.result.as_deref(), Some(flag));
            assert_eq!(ed::event_count(&trace), 2);
            assert_eq!(
                scope.session().transaction_state(),
                TransactionState::Active
            );
            scope.session().transaction(Transaction::Commit).unwrap();
            assert_eq!(trace.borrow().events.last().unwrap(), "Commit");
        }
        assert_eq!(screen.reads, 2);
        assert_eq!(screen.frames.len(), 2);
        assert!(screen.frames[0].lines.join("\n").contains("37.00"));
    }
}
#[test]
fn native_error_paths_preserve_bytes_and_never_replay_or_undo_sql() {
    for (entry, sent) in [
        (own_c_resource_wrong_abi as NativeEntry, 0),
        (own_c_resource_wrong_signature, 0),
        (own_c_resource_capacity, 1),
    ] {
        let f = Fixture::new();
        let (b, d) = setup(
            &f,
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            entry,
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        sql.transaction(Transaction::Begin).unwrap();
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        denied(&g, &mut scope, &d.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 1 + sent);
        assert_eq!(
            scope.session().transaction_state(),
            TransactionState::Active
        );
    }
}
#[test]
fn native_cannot_capture_uncertain_sql_or_late_a3_and_publish_success() {
    for uncertain in [true, false] {
        let f = Fixture::new();
        let (b, d) = setup(
            &f,
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            own_c_resource_caught,
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
        let (mut driver, trace) = ed::Synthetic::new();
        driver.uncertain = uncertain;
        if !uncertain {
            let path = f.root.path().join("APP/STEP");
            let profile = o.identity.profile.clone();
            driver.hook = Some(Box::new(move || {
                auth::set_object_authorities(
                    &path,
                    &[
                        (profile.clone(), L400Authority::Exclude),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .unwrap()
            }));
        }
        let mut sql = Session::new(driver);
        sql.transaction(Transaction::Begin).unwrap();
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        denied(&g, &mut scope, &d.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 2);
        assert_eq!(scope.session().is_usable(), !uncertain);
        assert_eq!(
            scope.session().transaction_state(),
            if uncertain {
                TransactionState::Unknown
            } else {
                TransactionState::Active
            }
        );
        denied(&g, &mut scope, &d.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 2);
    }
}
#[test]
fn native_loan_is_job_bound_and_resource_budget_is_shared() {
    let f = Fixture::new();
    let (b, d) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        own_c_resource_caught,
    );
    let a = f.owner(0);
    let ja = b.open(&a).unwrap();
    let other = f.owner(1);
    let jb = b.open(&other).unwrap();
    let lock = RwLock::new(());
    let ga = Graph::link(&b, &a, &ja, &lock, "APP/ROOT", &d).unwrap();
    let gb = Graph::link(&b, &other, &jb, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    sql.transaction(Transaction::Begin).unwrap();
    let mut scope = Scope::new(&b, &a, &ja, &mut sql, None).unwrap();
    denied(&gb, &mut scope, &d.exports[0], "0");
    assert_eq!(ed::event_count(&trace), 1);
    let mut out = [165; 256];
    let bounded = Limits {
        work: 3,
        ..limits()
    };
    assert!(
        ga.invoke_with_resources(&mut scope, &d.exports[0], &["0"], bounded, &mut out)
            .is_err()
    );
    assert_eq!(out, [165; 256]);
    assert_eq!(ed::event_count(&trace), 1);
    assert_eq!(
        scope.session().transaction_state(),
        TransactionState::Active
    );
}

#[test]
fn native_roundtrips_retain_provider_residence_and_isolate_two_jobs() {
    let f = Fixture::new();
    let (b, d) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        own_c_resource_root_v1,
    );
    let a = f.owner(0);
    let ja = b.open(&a).unwrap();
    let other = f.owner(1);
    let jb = b.open(&other).unwrap();
    let lock = RwLock::new(());
    let ga = Graph::link(&b, &a, &ja, &lock, "APP/ROOT", &d).unwrap();
    let gb = Graph::link(&b, &other, &jb, &lock, "APP/ROOT", &d).unwrap();
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    let mut sa = Scope::new(&b, &a, &ja, &mut sql, None).unwrap();
    for expected in ["1", "2"] {
        let r = call(&ga, &mut sa, &d.exports[0], "0");
        assert_eq!(r.result.as_deref(), Some(expected));
        assert_eq!(r.values, vec![(1, "37.00".into())]);
    }
    let (driver, second_trace) = ed::Synthetic::new();
    let mut other_sql = Session::new(driver);
    let mut sb = Scope::new(&b, &other, &jb, &mut other_sql, None).unwrap();
    assert_eq!(
        call(&gb, &mut sb, &d.exports[0], "0").result.as_deref(),
        Some("1")
    );
    assert_eq!(ed::event_count(&trace), 2);
    assert_eq!(ed::event_count(&second_trace), 1);
    // Explicit control may be requested by the callee too, using the very same
    // Session as the caller. Native return neither commits nor rolls back.
    sa.session().transaction(Transaction::Begin).unwrap();
    call(&ga, &mut sa, &d.exports[0], "1");
    assert_eq!(sa.session().transaction_state(), TransactionState::Idle);
    sa.session().transaction(Transaction::Begin).unwrap();
    call(&ga, &mut sa, &d.exports[0], "2");
    assert_eq!(sa.session().transaction_state(), TransactionState::Idle);
    assert_eq!(trace.borrow().events.last().unwrap(), "Rollback");
}
