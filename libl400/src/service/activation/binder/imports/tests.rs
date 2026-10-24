use super::*;
use crate::{
    auth::{self, L400Authority},
    object,
    service::activation::tests::Fixture,
};
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};
#[path = "native_producers.rs"]
mod native_producers;
use native_producers::*;
const SOURCE: &[u8] = include_bytes!("native_producers.rs");
fn contract(name: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: format!("own_{}_v1", name.to_ascii_lowercase()),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "AMOUNT".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "RECEIPT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(Scalar::Int16),
        context: CONTEXT.into(),
    }
}
fn profile(imports: Vec<Import>) -> Profile {
    Profile {
        profile_version: 1,
        context: CONTEXT.into(),
        imports,
    }
}
fn registration(
    role: &'static str,
    export: Export,
    profile: Profile,
    entry: Entry<Counter>,
    count: &Arc<AtomicUsize>,
    hook: Option<Hook>,
    fail: bool,
) -> Registry<Counter> {
    let count = count.clone();
    registry(
        descriptor(
            role.into(),
            "own-reviewed-rust-native-1".into(),
            vec![export.clone()],
        ),
        profile,
        SOURCE.into(),
        vec![LinkedExport {
            contract: export,
            entry,
        }],
        move || {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Counter {
                role,
                entries: 0,
                total: 0,
                hook: hook.clone(),
                fail,
            })
        },
    )
    .unwrap()
}
fn install(f: &Fixture, name: &str, bytes: &[u8], id: &str) {
    let source = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, bytes).unwrap();
    for attr in xattr::list(source.clone()).unwrap() {
        xattr::set(&path, &attr, &xattr::get(&source, &attr).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn import(alias: &str, name: &str, id: &str, r: &Registry<Counter>) -> Import {
    Import {
        alias: alias.into(),
        service: format!("APP/{name}"),
        object_id: id.into(),
        artifact_sha256: crate::spool::digest(&r.artifact().unwrap()),
        export: r.descriptor().exports[0].clone(),
    }
}
struct Setup {
    fixture: Fixture,
    binder: Binder<Counter>,
    descriptor: Descriptor,
    factories: Arc<AtomicUsize>,
}
fn setup(edit: impl FnOnce(&mut Profile), hook: Option<Hook>, fail: bool) -> Setup {
    let f = Fixture::new();
    build(f, edit, hook, fail)
}
fn build(f: Fixture, edit: impl FnOnce(&mut Profile), hook: Option<Hook>, fail: bool) -> Setup {
    let count = Arc::new(AtomicUsize::new(0));
    let l = registration(
        "LEAF",
        contract("ADD"),
        profile(vec![]),
        leaf,
        &count,
        hook,
        fail,
    );
    let m = registration(
        "MIDDLE",
        contract("MIDDLE"),
        profile(vec![import("ADD", "LEAF", "leaf-id", &l)]),
        middle,
        &count,
        None,
        false,
    );
    let mut p = profile(vec![
        import("MIDDLE", "MIDDLE", "middle-id", &m),
        import("DIRECT", "LEAF", "leaf-id", &l),
    ]);
    edit(&mut p);
    let r = registration("ROOT", contract("ROOT"), p, root, &count, None, false);
    let d = r.descriptor().clone();
    for (name, id, reg) in [
        ("LEAF", "leaf-id", &l),
        ("MIDDLE", "middle-id", &m),
        ("ROOT", "root-id", &r),
    ] {
        install(&f, name, &reg.artifact().unwrap(), id);
    }
    Setup {
        fixture: f,
        binder: Binder::new(2, 8, vec![r, m, l]).unwrap(),
        descriptor: d,
        factories: count,
    }
}
fn limits() -> Limits {
    Limits {
        work: 100,
        calls: 20,
        depth: 8,
    }
}
fn invoke(g: &Graph<'_, Counter>, export: &Export) -> Reply {
    let mut out = [165; 256];
    let n = g.invoke(export, &["1"], limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}

#[test]
fn actual_native_producers_call_diamond_graph_with_private_residence_and_exact_acceptance() {
    let s = setup(|_| {}, None, false);
    let o = s.fixture.owner(0);
    let j = s.binder.open(&o).unwrap();
    let lock = RwLock::new(());
    let graph = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
    assert_eq!(s.factories.load(Ordering::SeqCst), 3);
    assert!(s.binder.bind(&o, &j, "APP/ROOT", &s.descriptor).is_err());
    let procedure = graph.nodes[0]
        .service
        .resolve(&s.descriptor.exports[0])
        .unwrap();
    assert!(
        s.binder
            .invoke(&o, &j, &procedure, &["1"], &mut [165; 256])
            .is_err()
    );
    for expected in ["3", "6"] {
        let r = invoke(&graph, &s.descriptor.exports[0]);
        assert_eq!(r.result.as_deref(), Some(expected));
        assert_eq!(r.values, vec![(1, expected.into())]);
    }
    let other = s.fixture.owner(1);
    let other_job = s.binder.open(&other).unwrap();
    let separate = Graph::link(
        &s.binder,
        &other,
        &other_job,
        &lock,
        "APP/ROOT",
        &s.descriptor,
    )
    .unwrap();
    assert_eq!(
        invoke(&separate, &s.descriptor.exports[0])
            .result
            .as_deref(),
        Some("3")
    );
    assert_eq!(s.factories.load(Ordering::SeqCst), 6);
    let state = s.binder.close(&o, &j).unwrap();
    assert_eq!(state.iter().find(|p| p.role == "LEAF").unwrap().entries, 6);
    assert_eq!(state.iter().find(|p| p.role == "ROOT").unwrap().entries, 2);
    assert!(
        graph
            .invoke(&s.descriptor.exports[0], &["1"], limits(), &mut [165; 256])
            .is_err()
    );
    assert_eq!(s.binder.close(&other, &other_job).unwrap().len(), 3);
}

#[test]
fn bad_pins_exports_cycles_and_missing_registrations_reject_before_factories() {
    for case in 0..4 {
        let s = setup(
            |p| match case {
                0 => p.imports[0].object_id = "stale-id".into(),
                1 => p.imports[0].artifact_sha256 = "0".repeat(64),
                2 => p.imports[0].export.semantic_version = 2,
                3 => {
                    p.imports[0].service = "APP/ROOT".into();
                    p.imports[0].object_id = "root-id".into();
                }
                _ => unreachable!(),
            },
            None,
            false,
        );
        let o = s.fixture.owner(0);
        let j = s.binder.open(&o).unwrap();
        let lock = RwLock::new(());
        assert!(Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).is_err());
        assert_eq!(s.factories.load(Ordering::SeqCst), 0);
        assert!(s.binder.close(&o, &j).unwrap().is_empty());
    }
    let mut s = setup(|_| {}, None, false);
    s.binder.registries.pop();
    let o = s.fixture.owner(0);
    let j = s.binder.open(&o).unwrap();
    assert!(
        Graph::link(
            &s.binder,
            &o,
            &j,
            &RwLock::new(()),
            "APP/ROOT",
            &s.descriptor
        )
        .is_err()
    );
    assert_eq!(s.factories.load(Ordering::SeqCst), 0);
}

#[test]
fn shared_call_work_and_depth_budget_never_reset_and_failure_retains_prior_effects() {
    for (l, leaf_count) in [
        (
            Limits {
                work: 100,
                calls: 3,
                depth: 8,
            },
            1,
        ),
        (
            Limits {
                work: 8,
                calls: 20,
                depth: 8,
            },
            1,
        ),
        (
            Limits {
                work: 100,
                calls: 20,
                depth: 2,
            },
            0,
        ),
    ] {
        let s = setup(|_| {}, None, false);
        let o = s.fixture.owner(0);
        let j = s.binder.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
        let mut out = [165; 256];
        assert!(
            g.invoke(&s.descriptor.exports[0], &["1"], l, &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        let states = s.binder.close(&o, &j).unwrap();
        assert_eq!(
            states.iter().find(|s| s.role == "LEAF").unwrap().entries,
            leaf_count
        );
        assert_eq!(states.iter().find(|s| s.role == "ROOT").unwrap().entries, 1);
    }
}

#[test]
fn caught_undeclared_import_cannot_turn_rejected_invocation_into_success() {
    caught_rejection(catches_invalid_import);
    caught_rejection(catches_budget_failure);
}
fn caught_rejection(entry: Entry<Counter>) {
    let f = Fixture::new();
    let count = Arc::new(AtomicUsize::new(0));
    let r = registration(
        "CATCHER",
        contract("ROOT"),
        profile(vec![]),
        entry,
        &count,
        None,
        false,
    );
    let d = r.descriptor().clone();
    install(&f, "ROOT", &r.artifact().unwrap(), "root-id");
    let b = Binder::new(1, 1, vec![r]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d).unwrap();
    let mut out = [165; 256];
    assert!(g.invoke(&d.exports[0], &["1"], limits(), &mut out).is_err());
    assert!(out.iter().all(|b| *b == 165));
    assert_eq!(b.close(&o, &j).unwrap()[0].entries, 1);
}

#[test]
fn exact_shared_budget_allows_complete_native_body_without_per_node_reset() {
    let s = setup(|_| {}, None, false);
    let o = s.fixture.owner(0);
    let j = s.binder.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
    let mut out = [165; 256];
    let n = g
        .invoke(
            &s.descriptor.exports[0],
            &["1"],
            Limits {
                work: 13,
                calls: 5,
                depth: 3,
            },
            &mut out,
        )
        .unwrap();
    let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(reply.result.as_deref(), Some("3"));
    let states = s.binder.close(&o, &j).unwrap();
    assert_eq!(states.iter().find(|s| s.role == "LEAF").unwrap().entries, 3);
}

#[test]
fn late_dependency_revocation_withholds_success_and_private_error_without_undoing_effect() {
    for fail in [false, true] {
        let f = Fixture::new();
        let o = f.owner(0);
        let path = f.root.path().join("APP/LEAF");
        let profile_name = o.identity.profile.clone();
        let hook: Hook = Arc::new(move || {
            auth::set_object_authorities(
                &path,
                &[
                    (profile_name.clone(), L400Authority::Exclude),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap()
        });
        let s = build(f, |_| {}, Some(hook), fail);
        let j = s.binder.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
        let mut out = [165; 256];
        let error = g
            .invoke(&s.descriptor.exports[0], &["1"], limits(), &mut out)
            .unwrap_err();
        assert!(!error.to_string().contains("private-native-error-marker"));
        assert!(out.iter().all(|b| *b == 165));
        s.fixture.rights("APP/LEAF", L400Authority::Use);
        let states = s.binder.close(&o, &j).unwrap();
        assert_eq!(states.iter().find(|s| s.role == "LEAF").unwrap().total, 1);
    }
}

#[test]
fn construction_revalidates_all_dependencies_before_disclosing_failure_or_handle() {
    for fail in [true, false] {
        let f = Fixture::new();
        let count = Arc::new(AtomicUsize::new(0));
        let leaf = registration(
            "LEAF",
            contract("ADD"),
            profile(vec![]),
            native_producers::leaf,
            &count,
            None,
            false,
        );
        install(&f, "LEAF", &leaf.artifact().unwrap(), "leaf-id");
        let plan = profile(vec![import("DIRECT", "LEAF", "leaf-id", &leaf)]);
        let o = f.owner(0);
        let path = f.root.path().join("APP/LEAF");
        let profile_name = o.identity.profile.clone();
        let constructors = count.clone();
        let export = contract("ROOT");
        let d = descriptor(
            "ROOT".into(),
            "own-reviewed-rust-native-1".into(),
            vec![export.clone()],
        );
        let root = registry(
            d.clone(),
            plan,
            SOURCE.into(),
            vec![LinkedExport {
                contract: export,
                entry: native_producers::leaf,
            }],
            move || {
                constructors.fetch_add(1, Ordering::SeqCst);
                auth::set_object_authorities(
                    &path,
                    &[
                        (profile_name.clone(), L400Authority::Exclude),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .unwrap();
                if fail {
                    return Err("private-constructor-marker".into());
                }
                Ok(Counter {
                    role: "ROOT",
                    entries: 0,
                    total: 77,
                    hook: None,
                    fail: false,
                })
            },
        )
        .unwrap();
        install(&f, "ROOT", &root.artifact().unwrap(), "root-id");
        let b = Binder::new(1, 2, vec![root, leaf]).unwrap();
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let error = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &d)
            .err()
            .unwrap();
        assert!(
            !error.to_string().contains("private-constructor-marker"),
            "{error}"
        );
        assert!(matches!(error, Error::Denied));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        f.rights("APP/LEAF", L400Authority::Use);
        let retained = b.close(&o, &j).unwrap();
        assert_eq!(retained.len(), usize::from(!fail));
        if !fail {
            assert_eq!(retained[0].total, 77);
        }
    }
}

#[test]
fn observed_replacement_never_revives_graph_after_restoring_bytes_and_id() {
    let f = Fixture::new();
    let path = f.root.path().join("APP/LEAF");
    let hook: Hook =
        Arc::new(move || xattr::set(&path, object::L400_ID_ATTR, b"replacement-id").unwrap());
    let s = build(f, |_| {}, Some(hook), false);
    let o = s.fixture.owner(0);
    let j = s.binder.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
    let mut out = [165; 256];
    assert!(
        g.invoke(&s.descriptor.exports[0], &["1"], limits(), &mut out)
            .is_err()
    );
    xattr::set(
        s.fixture.root.path().join("APP/LEAF"),
        object::L400_ID_ATTR,
        b"leaf-id",
    )
    .unwrap();
    assert!(matches!(
        g.invoke(&s.descriptor.exports[0], &["1"], limits(), &mut out),
        Err(Error::VersionChanged)
    ));
    assert!(out.iter().all(|b| *b == 165));
    let states = s.binder.close(&o, &j).unwrap();
    assert_eq!(states.iter().find(|s| s.role == "LEAF").unwrap().entries, 1);
}

#[test]
fn typed_profile_versions_formals_locks_and_output_capacity_fail_explicitly() {
    let mut p = profile(vec![]);
    p.profile_version = 2;
    assert!(p.bytes().is_err());
    p.profile_version = 1;
    p.context = "none".into();
    assert!(p.bytes().is_err());
    assert!(Profile::decode(b"{}").is_err());
    assert!(Profile::decode(&vec![0; MAX_PLAN + 1]).is_err());
    let old = Descriptor::local("OLD".into(), "own-native".into(), vec![contract("ROOT")]);
    assert!(old.validate().is_err());
    let mut incompatible = descriptor("NEW".into(), "own-native".into(), vec![contract("ROOT")]);
    incompatible.exports[0].context = "none".into();
    assert!(incompatible.validate().is_err());
    let s = setup(|_| {}, None, false);
    let o = s.fixture.owner(0);
    let j = s.binder.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&s.binder, &o, &j, &lock, "APP/ROOT", &s.descriptor).unwrap();
    let mut out = [165; 256];
    let guard = lock.write().unwrap();
    assert!(matches!(
        g.invoke(&s.descriptor.exports[0], &["1"], limits(), &mut out),
        Err(Error::Busy)
    ));
    drop(guard);
    for input in ["+1", "32768", ""] {
        assert!(
            g.invoke(&s.descriptor.exports[0], &[input], limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
    }
    assert!(
        g.invoke(
            &s.descriptor.exports[0],
            &["1"],
            Limits {
                work: 0,
                ..limits()
            },
            &mut out
        )
        .is_err()
    );
    assert!(
        g.invoke(&s.descriptor.exports[0], &["1"], limits(), &mut [165; 1])
            .is_err()
    );
    let states = s.binder.close(&o, &j).unwrap();
    assert_eq!(states.iter().find(|s| s.role == "LEAF").unwrap().entries, 3);
}

#[test]
fn local_frames_cannot_refund_ancestors_or_escape_normal_entry() {
    fn leak(
        state: &mut Counter,
        args: &mut Arguments<'_>,
        context: &mut Context<'_, '_, Counter>,
    ) -> Result<Option<String>, String> {
        state.entries += 1;
        context.enter_local()?;
        args.set(1, "99".into())?;
        Ok(Some("99".into()))
    }
    fn underflow(
        state: &mut Counter,
        args: &mut Arguments<'_>,
        context: &mut Context<'_, '_, Counter>,
    ) -> Result<Option<String>, String> {
        state.entries += 1;
        context.leave_local();
        args.set(1, "99".into())?;
        Ok(Some("99".into()))
    }
    caught_rejection(leak);
    caught_rejection(underflow);
}
