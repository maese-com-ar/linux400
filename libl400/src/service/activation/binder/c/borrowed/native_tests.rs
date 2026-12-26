use super::*;
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use imports::{Graph, Limits};
use std::{fs, sync::RwLock};
#[repr(C)]
#[derive(Debug)]
struct State {
    total: i16,
    entries: i16,
}
unsafe extern "C" {
    fn borrowed_root_alias_buffer(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_wrong_signature(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_wrong_abi(s: *mut c_void, c: *const Call, h: *const Host) -> u32;

    fn borrowed_root_v1(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_leaf_v1(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_count_v1(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_leaf_error(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_capacity(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_overlap(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_bad_metadata(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_bad_return(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_caught_work(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_caught_scope(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_caught_alias(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
    fn borrowed_root_leaked_scope(s: *mut c_void, c: *const Call, h: *const Host) -> u32;
}
fn profile(imports: Vec<Import>) -> Profile {
    Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
fn descriptor(name: &str, export: Export) -> Descriptor {
    imports::descriptor(
        name.into(),
        "own-c11-borrowed-v1".into(),
        vec![export, count()],
    )
}
fn payload() -> Vec<u8> {
    let mut out = Vec::new();
    for bytes in [
        include_bytes!("fixture.c").as_slice(),
        include_bytes!("root.h").as_slice(),
        include_bytes!("leaf.h").as_slice(),
        include_bytes!("count.h").as_slice(),
        include_bytes!("import.h").as_slice(),
        include_bytes!("../../../../../../include/l400_service_borrowed_v1.h").as_slice(),
        include_bytes!("../../../../../../include/l400_service_v1.h").as_slice(),
    ] {
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(bytes);
    }
    out
}
fn registration(
    d: Descriptor,
    p: Profile,
    entry: NativeEntry,
) -> Result<Registry<Provider<State>>, Error> {
    let declarations = p
        .imports
        .iter()
        .map(|i| ImportDefinition {
            alias: i.alias.clone(),
            contract: i.export.clone(),
        })
        .collect();
    let defs = vec![
        Definition {
            contract: d.exports[0].clone(),
            entry,
        },
        Definition {
            contract: count(),
            entry: borrowed_count_v1,
        },
    ];
    // SAFETY: own linked reviewed C11 fixture uses repr(C) State and bounded spans;
    // negative variants alter only valid memory and are rejected before copy-out.
    unsafe {
        registry(d, p, payload(), defs, declarations, || {
            Ok(State {
                total: 0,
                entries: 0,
            })
        })
    }
}
fn install(f: &Fixture, name: &str, r: &Registry<Provider<State>>, id: &str) {
    let path = f.root.path().join("APP").join(name);
    let source = f.root.path().join("APP/COUNTER");
    fs::write(&path, r.artifact().unwrap()).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(
    root_entry: NativeEntry,
    leaf_entry: NativeEntry,
    edit: impl FnOnce(&mut Profile),
) -> (Fixture, Binder<Provider<State>>, Descriptor, Descriptor) {
    let f = Fixture::new();
    let leaf = registration(descriptor("CLEAF", leaf()), profile(vec![]), leaf_entry).unwrap();
    let mut p = profile(vec![Import {
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        ..import()
    }]);
    edit(&mut p);
    let root = registration(descriptor("CROOT", root()), p, root_entry).unwrap();
    install(&f, "ROOT", &root, "c-root-id");
    install(&f, "LEAF", &leaf, "c-leaf-id");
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
fn input() -> [&'static str; 4] {
    ["12", "before  ", "*OFF", "9007199254740992.03"]
}
fn call(g: &Graph<'_, Provider<State>>, export: &Export, input: &[&str]) -> Reply {
    let mut bytes = [165; 2048];
    let n = g.invoke(export, input, limits(), &mut bytes).unwrap();
    assert!(bytes[n..].iter().all(|v| *v == 165));
    serde_json::from_slice(&bytes[..n]).unwrap()
}
#[test]
fn own_compiled_c_borrowed_headers_are_reproducible_and_do_not_reuse_legacy_host() {
    for ((_, actual), expected) in headers().into_iter().zip([
        include_str!("root.h"),
        include_str!("leaf.h"),
        include_str!("count.h"),
        include_str!("import.h"),
    ]) {
        assert_eq!(actual, expected);
    }
    assert_eq!(std::mem::size_of::<State>(), 4);
    assert_ne!(ABI, 1);
}
#[test]
fn real_c_producer_calls_real_c_consumer_with_exact_values_and_private_job_state() {
    let (f, b, rd, _) = setup(borrowed_root_v1, borrowed_leaf_v1, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    for expected in ["24", "48"] {
        let r = call(&g, &rd.exports[0], &input());
        assert_eq!(r.result.as_deref(), Some("9007199254740992.03"));
        assert_eq!(
            r.values,
            vec![
                (1, "POSTED  ".into()),
                (2, expected.into()),
                (3, "*OFF".into())
            ]
        );
    }
    assert_eq!(call(&g, &rd.exports[1], &[]).result.as_deref(), Some("2"));
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    let og = Graph::link(&b, &other, &oj, &lock, "APP/ROOT", &rd).unwrap();
    assert_eq!(call(&og, &rd.exports[0], &input()).values[1].1, "24");
    let states = b
        .close(&o, &j)
        .unwrap()
        .into_iter()
        .map(Provider::into_inner)
        .collect::<Vec<_>>();
    assert_eq!(states.iter().map(|s| s.entries).sum::<i16>(), 6);
    b.close(&other, &oj).unwrap();
    assert!(
        g.invoke(&rd.exports[0], &input(), limits(), &mut [165; 2048])
            .is_err()
    );
}
#[test]
fn native_c_shared_work_call_and_depth_limits_never_reset_per_import() {
    for (l, effects) in [
        (
            Limits {
                work: 6,
                calls: 20,
                depth: 8,
            },
            "1",
        ),
        (
            Limits {
                work: 100,
                calls: 2,
                depth: 8,
            },
            "1",
        ),
        (
            Limits {
                work: 100,
                calls: 20,
                depth: 4,
            },
            "0",
        ),
    ] {
        let (f, b, rd, ld) = setup(borrowed_root_v1, borrowed_leaf_v1, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut bytes = [165; 2048];
        assert!(g.invoke(&rd.exports[0], &input(), l, &mut bytes).is_err());
        assert!(bytes.iter().all(|v| *v == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some(effects)
        );
        assert!(
            g.invoke(&rd.exports[0], &input(), limits(), &mut bytes)
                .is_ok()
        );
        b.close(&o, &j).unwrap();
    }
    let (f, b, rd, _) = setup(borrowed_root_v1, borrowed_leaf_v1, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    assert!(
        g.invoke(
            &rd.exports[0],
            &input(),
            Limits {
                work: 10,
                calls: 3,
                depth: 5
            },
            &mut [165; 2048]
        )
        .is_ok()
    );
    b.close(&o, &j).unwrap();
}
#[test]
fn native_c_capacity_overlap_error_and_bad_provider_metadata_never_partially_accept() {
    for (root, leaf, capacity, effects) in [
        (
            borrowed_root_capacity as NativeEntry,
            borrowed_leaf_v1 as NativeEntry,
            2048,
            "1",
        ),
        (borrowed_root_overlap, borrowed_leaf_v1, 2048, "1"),
        (borrowed_root_v1, borrowed_leaf_error, 2048, "1"),
        (borrowed_root_bad_metadata, borrowed_leaf_v1, 2048, "2"),
        (borrowed_root_bad_return, borrowed_leaf_v1, 2048, "2"),
        (borrowed_root_v1, borrowed_leaf_v1, 1, "2"),
    ] {
        let (f, b, rd, ld) = setup(root, leaf, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = vec![165; capacity];
        let error = g
            .invoke(&rd.exports[0], &input(), limits(), &mut out)
            .unwrap_err();
        assert!(
            !error.to_string().contains("status 8"),
            "C fixture saw a partial callback copy"
        );
        assert!(out.iter().all(|b| *b == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some(effects)
        );
        b.close(&o, &j).unwrap();
    }
}
#[test]
fn native_c_caught_rejections_and_leaked_scope_cannot_publish_success() {
    for entry in [
        borrowed_root_caught_work as NativeEntry,
        borrowed_root_caught_scope,
        borrowed_root_caught_alias,
        borrowed_root_leaked_scope,
    ] {
        let (f, b, rd, _) = setup(entry, borrowed_leaf_v1, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = [165; 2048];
        assert!(
            g.invoke(&rd.exports[0], &input(), limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        b.close(&o, &j).unwrap();
    }
}
#[test]
fn c_borrowed_registration_requires_exact_import_declarations_and_full_graph_pins() {
    let p = profile(vec![import()]);
    let d = descriptor("ROOT", root());
    // SAFETY: registration rejects before any factory/entry; all pointers refer
    // to the same reviewed own C fixture and repr(C) State.
    assert!(
        unsafe {
            registry(
                d,
                p,
                vec![],
                vec![
                    Definition {
                        contract: root(),
                        entry: borrowed_root_v1,
                    },
                    Definition {
                        contract: count(),
                        entry: borrowed_count_v1,
                    },
                ],
                vec![],
                || {
                    Ok(State {
                        total: 0,
                        entries: 0,
                    })
                },
            )
        }
        .is_err()
    );
    let (f, b, rd, _) = setup(borrowed_root_v1, borrowed_leaf_v1, |p| {
        p.imports[0].artifact_sha256 = "0".repeat(64)
    });
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    assert!(Graph::link(&b, &o, &j, &RwLock::new(()), "APP/ROOT", &rd).is_err());
    assert!(b.close(&o, &j).unwrap().is_empty());
}
#[test]
fn native_c_graph_rechecks_authorities_replacements_and_invalid_inputs() {
    for case in 0..2 {
        let (f, b, rd, _) = setup(borrowed_root_v1, borrowed_leaf_v1, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        call(&g, &rd.exports[0], &input());
        let mut out = [165; 2048];
        for incoming in [
            ["+1", "before  ", "*OFF", "9007199254740992.03"],
            ["12", "before  ", "YES", "9007199254740992.03"],
        ] {
            assert!(
                g.invoke(&rd.exports[0], &incoming, limits(), &mut out)
                    .is_err()
            );
            assert!(out.iter().all(|b| *b == 165));
        }
        if case == 0 {
            f.rights("APP/LEAF", L400Authority::Exclude);
        } else {
            xattr::set(
                f.root.path().join("APP/LEAF"),
                object::L400_ID_ATTR,
                b"replacement-id",
            )
            .unwrap();
        }
        assert!(
            g.invoke(&rd.exports[0], &input(), limits(), &mut out)
                .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        if case == 0 {
            f.rights("APP/LEAF", L400Authority::Use);
            assert!(
                g.invoke(&rd.exports[0], &input(), limits(), &mut out)
                    .is_ok()
            );
        }
        b.close(&o, &j).unwrap();
    }
}

#[test]
fn native_c_callbacks_reject_legacy_abi_or_wrong_signature_before_child_entry() {
    for entry in [
        borrowed_root_wrong_signature as NativeEntry,
        borrowed_root_wrong_abi,
    ] {
        let (f, b, rd, ld) = setup(entry, borrowed_leaf_v1, |_| {});
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
        let mut out = [165; 2048];
        let e = g
            .invoke(&rd.exports[0], &input(), limits(), &mut out)
            .unwrap_err();
        assert!(e.to_string().contains("status 2"), "{e}");
        assert!(out.iter().all(|b| *b == 165));
        let leaf = Graph::link(&b, &o, &j, &lock, "APP/LEAF", &ld).unwrap();
        assert_eq!(
            call(&leaf, &ld.exports[1], &[]).result.as_deref(),
            Some("0")
        );
        b.close(&o, &j).unwrap();
    }
}

#[test]
fn native_c_alias_is_snapshotted_before_shared_output_buffer_is_written() {
    let (f, b, rd, _) = setup(borrowed_root_alias_buffer, borrowed_leaf_v1, |_| {});
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &rd).unwrap();
    let r = call(&g, &rd.exports[0], &input());
    assert_eq!(
        r.values,
        vec![(1, "POSTED  ".into()), (2, "24".into()), (3, "*OFF".into())]
    );
    assert_eq!(r.result.as_deref(), Some("9007199254740992.03"));
    b.close(&o, &j).unwrap();
}
