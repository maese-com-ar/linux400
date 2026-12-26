use super::*;
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use imports::{Graph, Limits};
use std::{fs, sync::RwLock};
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
    fn borrowed_cob_root_v1(s: *mut c_void, c: *const c::Call, h: *const Host) -> u32;
    fn borrowed_cob_post_v1(s: *mut c_void, c: *const c::Call, h: *const Host) -> u32;
    fn borrowed_cob_read_v1(s: *mut c_void, c: *const c::Call, h: *const Host) -> u32;
}
fn runtime() -> Runtime {
    // SAFETY: isolated tests coordinate all linked libcob usage on their owning
    // thread, explicitly close every instance/runtime, and use test-threads=1.
    unsafe {
        Runtime::initialize(RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
fn payload() -> Vec<u8> {
    let mut data = Vec::new();
    for (n, s) in generated() {
        data.extend((n.len() as u32).to_le_bytes());
        data.extend(n.as_bytes());
        data.extend((s.len() as u32).to_le_bytes());
        data.extend(s.as_bytes());
    }
    for b in [
        include_bytes!("fixture/root.cob").as_slice(),
        include_bytes!("fixture/post.cob").as_slice(),
        include_bytes!("fixture/read.cob").as_slice(),
        include_bytes!("../../../../../../include/l400_service_cobol_borrowed_v1.h").as_slice(),
        include_bytes!("../../../../../../include/l400_service_borrowed_v1.h").as_slice(),
        include_bytes!("../../../../../../include/l400_service_v1.h").as_slice(),
        include_bytes!("../../../../../../../format_bindings/include/l400_format_v1.h").as_slice(),
    ] {
        data.extend((b.len() as u32).to_le_bytes());
        data.extend(b);
    }
    data
}
fn profile(imports: Vec<Import>) -> Profile {
    Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn descriptor(name: &str, first: Export) -> Descriptor {
    imports::descriptor(
        name.into(),
        "own-gnucobol-borrowed1".into(),
        vec![first, read()],
    )
}
fn definition(root_node: bool) -> Vec<Definition> {
    vec![
        if root_node {
            Definition {
                contract: root(),
                module: "BORROWROOT".into(),
                entry: borrowed_cob_root_v1,
            }
        } else {
            Definition {
                contract: post(),
                module: "BORROWPOST".into(),
                entry: borrowed_cob_post_v1,
            }
        },
        Definition {
            contract: read(),
            module: "BORROWREAD".into(),
            entry: borrowed_cob_read_v1,
        },
    ]
}
fn registration(rt: &Runtime, root_node: bool, p: Profile) -> Registry<Instance> {
    let declarations = p
        .imports
        .iter()
        .map(|i| ImportDefinition {
            alias: i.alias.clone(),
            frame: FrameLayout::new(i.export.clone()).unwrap(),
        })
        .collect();
    let d = descriptor(
        if root_node { "COBROOT" } else { "COBLEAF" },
        if root_node { root() } else { post() },
    );
    // SAFETY: exact own generated ABI2 shims and IS INITIAL programs, explicit
    // text state records, imports and existing same-thread owned Runtime/Lease.
    unsafe {
        registry(
            rt,
            d,
            p,
            payload(),
            state(),
            definition(root_node),
            declarations,
        )
    }
    .unwrap()
}
fn install(f: &Fixture, name: &str, r: &Registry<Instance>, id: &str) {
    let path = f.root.path().join("APP").join(name);
    let source = f.root.path().join("APP/COUNTER");
    fs::write(&path, r.artifact().unwrap()).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(
    rt: &Runtime,
    edit: impl FnOnce(&mut Profile),
) -> (Fixture, Binder<Instance>, Descriptor, Descriptor) {
    let f = Fixture::new();
    let leaf = registration(rt, false, profile(vec![]));
    let mut p = profile(vec![Import {
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        ..import()
    }]);
    edit(&mut p);
    let root = registration(rt, true, p);
    install(&f, "LEAF", &leaf, "cob-leaf-id");
    install(&f, "ROOT", &root, "cob-root-id");
    let rd = root.descriptor().clone();
    let ld = leaf.descriptor().clone();
    (f, Binder::new(2, 4, vec![root, leaf]).unwrap(), rd, ld)
}
fn limits() -> Limits {
    Limits {
        work: 100,
        calls: 20,
        depth: 8,
    }
}
fn call(g: &Graph<'_, Instance>, e: &Export, input: &[&str]) -> Reply {
    let mut out = [165; 2048];
    let n = g.invoke(e, input, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
fn counts(instances: &[Instance]) -> Vec<String> {
    let mut c = instances
        .iter()
        .map(|s| s.state().unwrap()["COUNT"].clone())
        .collect::<Vec<_>>();
    c.sort();
    c
}
#[test]
fn actual_generated_cobol_shims_and_copybooks_are_reproducible() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/service/activation/binder/cobol/borrowed/fixture");
    for (n, s) in generated() {
        assert_eq!(fs::read_to_string(dir.join(n)).unwrap(), s);
    }
    let header = FrameLayout::new(post())
        .unwrap()
        .borrowed_sources("BPST", "BORROWPOST", &state())
        .unwrap()
        .service_header;
    assert_ne!(
        header.lines().nth(1),
        post().c_borrowed_header("bpst_svc").unwrap().lines().nth(1)
    );
    assert!(!header.contains("static inline uint32_t bpst_svc_invoke"));
}
#[test]
fn actual_cobol_producer_consumer_imports_are_exact_private_and_reinitialize_locals() {
    let mut rt = runtime();
    let (f, b, rd, _) = setup(&rt, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    for (total, count) in [("9007199254740992.05", "2"), ("9007199254740992.07", "4")] {
        let r = call(&g, &rd.exports[0], &["0.01", "first   "]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "FIRST   ".into()), (2, count.into()), (3, "1".into())]
        );
    }
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    let og = Graph::link(&b, &other, &oj, &lock, "APP/ROOT", &rd).unwrap();
    assert_eq!(
        call(&og, &rd.exports[0], &["0.01", "second  "])
            .result
            .as_deref(),
        Some("9007199254740992.05")
    );
    let states = b.close(&o, &j).unwrap();
    assert_eq!(counts(&states), vec!["2", "4"]);
    drop(states);
    assert!(
        g.invoke(
            &rd.exports[0],
            &["0.01", "first   "],
            limits(),
            &mut [165; 2048]
        )
        .is_err()
    );
    drop(b.close(&other, &oj).unwrap());
    rt.close().unwrap();
}
#[test]
fn actual_cobol_work_calls_and_depth_are_shared_across_nested_imports() {
    for (l, total, counts_expected) in [
        (
            Limits {
                work: 7,
                calls: 20,
                depth: 8,
            },
            "9007199254740992.04",
            vec!["1", "1"],
        ),
        (
            Limits {
                work: 100,
                calls: 2,
                depth: 8,
            },
            "9007199254740992.04",
            vec!["1", "1"],
        ),
        (
            Limits {
                work: 100,
                calls: 20,
                depth: 4,
            },
            "9007199254740992.03",
            vec!["0", "1"],
        ),
    ] {
        let mut rt = runtime();
        let (f, b, rd, ld) = setup(&rt, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = [165; 2048];
        assert!(
            g.invoke(&rd.exports[0], &["0.01", "first   "], l, &mut out)
                .is_err()
        );
        assert!(out.iter().all(|v| *v == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some(total)
        );
        let states = b.close(&o, &j).unwrap();
        assert_eq!(counts(&states), counts_expected);
        drop(states);
        rt.close().unwrap();
    }
    let mut rt = runtime();
    let (f, b, rd, _) = setup(&rt, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    assert!(
        g.invoke(
            &rd.exports[0],
            &["0.01", "first   "],
            Limits {
                work: 11,
                calls: 3,
                depth: 5
            },
            &mut [165; 2048]
        )
        .is_ok()
    );
    drop(b.close(&o, &j).unwrap());
    rt.close().unwrap();
}
#[test]
fn native_error_full_frame_mismatch_and_capacity_leave_all_caller_bytes_intact() {
    for (note, capacity, total) in [
        ("fail    ", 2048, "9007199254740992.04"),
        ("badval  ", 2048, "9007199254740992.04"),
        ("badframe", 2048, "9007199254740992.03"),
        ("first   ", 1, "9007199254740992.05"),
    ] {
        let mut rt = runtime();
        let (f, b, rd, ld) = setup(&rt, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = vec![165; capacity];
        let e = g
            .invoke(&rd.exports[0], &["0.01", note], limits(), &mut out)
            .unwrap_err();
        assert!(
            !e.to_string().contains("status 8"),
            "COBOL consumer detected partial frame mutation"
        );
        assert!(out.iter().all(|v| *v == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some(total)
        );
        drop(b.close(&o, &j).unwrap());
        rt.close().unwrap();
    }
}
#[test]
fn actual_cobol_caught_work_or_undeclared_import_cannot_publish_success() {
    for note in ["catchwrk", "catch   "] {
        let mut rt = runtime();
        let (f, b, rd, ld) = setup(&rt, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = [165; 2048];
        assert!(
            g.invoke(&rd.exports[0], &["0.01", note], limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|v| *v == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some("9007199254740992.03")
        );
        let states = b.close(&o, &j).unwrap();
        assert_eq!(counts(&states), vec!["0", "1"]);
        drop(states);
        rt.close().unwrap();
    }
}
#[test]
fn invalid_cobol_state_stays_unusable_and_a_new_job_has_fresh_explicit_state() {
    let mut rt = runtime();
    let (f, b, rd, ld) = setup(&rt, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    let mut out = [165; 2048];
    assert!(
        g.invoke(&rd.exports[0], &["0.01", "corrupt "], limits(), &mut out)
            .is_err()
    );
    assert!(out.iter().all(|v| *v == 165));
    let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
    let e = leaf
        .invoke(&ld.exports[1], &[], limits(), &mut out)
        .unwrap_err();
    assert!(e.to_string().contains("unusable"));
    assert!(out.iter().all(|v| *v == 165));
    let states = b.close(&o, &j).unwrap();
    assert_eq!(states.iter().filter(|s| s.state().is_err()).count(), 1);
    drop(states);
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    let fresh = Graph::link(&b, &other, &oj, &lock, "APP/ROOT", &rd).unwrap();
    assert_eq!(
        call(&fresh, &rd.exports[0], &["0.01", "first   "])
            .result
            .as_deref(),
        Some("9007199254740992.05")
    );
    drop(b.close(&other, &oj).unwrap());
    rt.close().unwrap();
}
#[test]
fn actual_runtime_guards_modules_drains_leases_and_closes_only_explicitly() {
    let mut rt = runtime();
    let (f, b, rd, _) = setup(&rt, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    let mut out = [165; 2048];
    assert!(
        rt.run("BORROWROOT", || g.invoke(
            &rd.exports[0],
            &["0.01", "first   "],
            limits(),
            &mut out
        ))
        .unwrap()
        .is_err()
    );
    assert!(out.iter().all(|v| *v == 165));
    assert!(matches!(rt.close(), Err(Error::Busy)));
    assert!(
        g.invoke(&rd.exports[0], &["0.01", "first   "], limits(), &mut out)
            .is_err()
    );
    let states = b.close(&o, &j).unwrap();
    assert_eq!(counts(&states), vec!["0", "0"]);
    assert!(matches!(rt.close(), Err(Error::Busy)));
    drop(states);
    rt.close().unwrap();
    assert!(matches!(rt.close(), Err(Error::Closed)));
    // SAFETY: owned runtime was explicitly closed on this same thread.
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn borrowed_cobol_registration_rejects_incomplete_declarations_and_stale_pins() {
    let mut rt = runtime();
    let p = profile(vec![import()]);
    // SAFETY: validation rejects before construction/entry; definitions point
    // only at these own reviewed linked shims and explicit state layout.
    assert!(
        unsafe {
            registry(
                &rt,
                descriptor("ROOT", root()),
                p,
                payload(),
                state(),
                definition(true),
                vec![],
            )
        }
        .is_err()
    );
    let (f, b, rd, _) = setup(&rt, |p| p.imports[0].artifact_sha256 = "0".repeat(64));
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    assert!(Graph::link(&b, &o, &j, &RwLock::new(()), "APP/ROOT", &rd).is_err());
    assert!(b.close(&o, &j).unwrap().is_empty());
    rt.close().unwrap();
}
#[test]
fn actual_cobol_graph_reauthorizes_pins_inputs_and_observed_replacement() {
    for case in 0..2 {
        let mut rt = runtime();
        let (f, b, rd, _) = setup(&rt, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        call(&g, &rd.exports[0], &["0.01", "first   "]);
        let mut out = [165; 2048];
        assert!(
            g.invoke(&rd.exports[0], &["+0.01", "first   "], limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|v| *v == 165));
        let path = f.root.path().join("APP/LEAF");
        if case == 0 {
            f.rights("APP/LEAF", L400Authority::Exclude);
        } else {
            xattr::set(&path, object::L400_ID_ATTR, b"replacement-id").unwrap();
        }
        assert!(
            g.invoke(&rd.exports[0], &["0.01", "first   "], limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|v| *v == 165));
        if case == 0 {
            f.rights("APP/LEAF", L400Authority::Use);
            assert_eq!(
                call(&g, &rd.exports[0], &["0.01", "first   "])
                    .result
                    .as_deref(),
                Some("9007199254740992.07")
            );
        } else {
            xattr::set(&path, object::L400_ID_ATTR, b"cob-leaf-id").unwrap();
            assert!(
                g.invoke(&rd.exports[0], &["0.01", "first   "], limits(), &mut out)
                    .is_err()
            );
        }
        drop(b.close(&o, &j).unwrap());
        rt.close().unwrap();
    }
}
