use super::*;
use crate::{object, service::activation::tests::Fixture};
use std::{
    fs,
    sync::{
        RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};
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
                name: "COUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(Scalar::Int16),
        context: imports::CONTEXT.into(),
    }
}
fn profile(imports: Vec<imports::Import>) -> Profile {
    Profile {
        profile_version: 1,
        context: imports::CONTEXT.into(),
        imports,
    }
}
#[derive(Debug)]
struct Counter {
    count: i16,
}
fn add(
    s: &mut Counter,
    a: &mut Arguments<'_>,
    c: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    c.work(1)?;
    s.count += 1;
    let n: i16 = a.get(0)?.parse().map_err(|_| "Native input")?;
    a.set(1, s.count.to_string())?;
    Ok(Some(n.to_string()))
}
fn root(
    s: &mut Counter,
    a: &mut Arguments<'_>,
    c: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    c.work(1)?;
    s.count += 1;
    let input = a.get(0)?.to_owned();
    let mut reply = None;
    c.invoke("ADD", &[&input], |r| reply = Some(r))?;
    let r = reply.ok_or("Missing native response")?;
    for (i, t) in r.values {
        a.set(i as usize, t)?;
    }
    Ok(r.result)
}
fn registration(
    name: &str,
    p: Profile,
    entry: Invoke<Counter>,
    calls: &Arc<AtomicUsize>,
) -> Registry<State> {
    let calls = calls.clone();
    let e = contract(name);
    rust_registry(
        imports::descriptor(
            name.into(),
            "own-native-rust-mixed1".into(),
            vec![e.clone()],
        ),
        p,
        b"own-reviewed-linked-rust-package-fixture1".to_vec(),
        vec![RustExport { contract: e, entry }],
        move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Counter { count: 0 })
        },
    )
    .unwrap()
}
fn setup() -> (Vec<Registry<State>>, Package, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let leaf = registration("ADD", profile(vec![]), add, &calls);
    let i = imports::Import {
        alias: "ADD".into(),
        service: "APP/LEAF".into(),
        object_id: "leaf-id".into(),
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        export: leaf.descriptor().exports[0].clone(),
    };
    let root = registration("ROOT", profile(vec![i]), root, &calls);
    let package = Package::new(
        "APP/ROOT",
        &[
            Member {
                reference: "APP/ROOT",
                object_id: "root-id",
                registry: &root,
            },
            Member {
                reference: "APP/LEAF",
                object_id: "leaf-id",
                registry: &leaf,
            },
        ],
    )
    .unwrap();
    (vec![root, leaf], package, calls)
}
fn install(f: &Fixture, p: &Package) {
    for n in p.nodes() {
        let path = f.root.path().join(n.reference());
        let source = f.root.path().join("APP/COUNTER");
        fs::write(&path, n.artifact()).unwrap();
        for a in xattr::list(&source).unwrap() {
            xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
        }
        xattr::set(path, object::L400_ID_ATTR, n.object_id().as_bytes()).unwrap();
    }
}
#[test]
fn graph_package_roundtrip_matches_linked_registration_and_preserves_typed_retirement() {
    let (registries, p, calls) = setup();
    let bytes = p.bytes().unwrap();
    let p = Package::decode(&bytes).unwrap();
    assert_eq!(p.bytes().unwrap(), bytes);
    p.verify_registrations(&registries).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let f = Fixture::new();
    install(&f, &p);
    let b = Binder::new(1, 4, registries).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = p.link(&b, &o, &j, &lock).unwrap();
    let e = contract("ROOT");
    let mut out = [165; 512];
    let n = g
        .invoke(
            &e,
            &["7"],
            imports::Limits {
                work: 20,
                calls: 10,
                depth: 8,
            },
            &mut out,
        )
        .unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(reply.values, vec![(1, "1".into())]);
    assert_eq!(reply.result.as_deref(), Some("7"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    for state in b.close(&o, &j).unwrap() {
        assert_eq!(state.language(), Language::Rust);
        assert_eq!(state.source::<Counter>().unwrap().count, 1);
        let state = state
            .into_source::<String>()
            .expect_err("Wrong source type must retain state");
        assert_eq!(state.into_source::<Counter>().ok().unwrap().count, 1);
    }
}
#[test]
fn package_root_id_and_untrusted_registrations_reject_before_factories() {
    let (registries, p, calls) = setup();
    assert!(p.verify_registrations(&[]).is_err());
    let f = Fixture::new();
    install(&f, &p);
    xattr::set(
        f.root.path().join("APP/ROOT"),
        object::L400_ID_ATTR,
        b"replaced-root",
    )
    .unwrap();
    let b = Binder::new(1, 4, registries).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    assert!(p.link(&b, &o, &j, &RwLock::new(())).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(b.close(&o, &j).unwrap().is_empty());
}
#[test]
fn package_rejects_missing_extra_or_mismatched_closed_graph_members() {
    let (r, p, calls) = setup();
    assert!(
        Package::new(
            "APP/ROOT",
            &[Member {
                reference: "APP/ROOT",
                object_id: "root-id",
                registry: &r[0]
            }]
        )
        .is_err()
    );
    assert!(
        Package::new(
            "APP/ROOT",
            &[
                Member {
                    reference: "APP/ROOT",
                    object_id: "root-id",
                    registry: &r[0]
                },
                Member {
                    reference: "APP/LEAF",
                    object_id: "wrong-id",
                    registry: &r[1]
                }
            ]
        )
        .is_err()
    );
    assert!(
        Package::new(
            "APP/LEAF",
            &[
                Member {
                    reference: "APP/ROOT",
                    object_id: "root-id",
                    registry: &r[0]
                },
                Member {
                    reference: "APP/LEAF",
                    object_id: "leaf-id",
                    registry: &r[1]
                }
            ]
        )
        .is_err()
    );
    assert!(
        Package::new(
            "APP/ROOT",
            &[
                Member {
                    reference: "APP/ROOT",
                    object_id: "root-id",
                    registry: &r[0]
                },
                Member {
                    reference: "APP/LEAF",
                    object_id: "leaf-id",
                    registry: &r[1]
                },
                Member {
                    reference: "APP/EXTRA",
                    object_id: "extra-id",
                    registry: &r[1]
                }
            ]
        )
        .is_err()
    );
    assert!(Package::new("../ROOT", &[]).is_err());
    assert!(p.verify_registrations(&r[..1]).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
#[test]
fn graph_package_codec_fails_closed_on_integrity_bounds_schema_and_language() {
    let (_, p, _) = setup();
    let bytes = p.bytes().unwrap();
    for cut in [0, 4, 16, bytes.len() - 1] {
        assert!(Package::decode(&bytes[..cut]).is_err());
    }
    let mut b = bytes.clone();
    b.push(0);
    assert!(Package::decode(&b).is_err());
    let mut b = bytes.clone();
    *b.last_mut().unwrap() ^= 1;
    assert!(Package::decode(&b).is_err());
    let magic = b"L400MIXGRAPH1";
    let start = magic.len() + 4;
    let n = u32::from_le_bytes(bytes[magic.len()..start].try_into().unwrap()) as usize;
    for replacement in ["\"version\":2", "\"version\":1,\"unknown\":1"] {
        let header = std::str::from_utf8(&bytes[start..start + n])
            .unwrap()
            .replacen("\"version\":1", replacement, 1);
        let mut b = magic.to_vec();
        b.extend((header.len() as u32).to_le_bytes());
        b.extend(header.as_bytes());
        b.extend(&bytes[start + n..]);
        assert!(Package::decode(&b).is_err());
    }
}
#[path = "generation.rs"]
mod generation;
#[cfg(feature = "native-service-mixed-tests")]
#[path = "native_tests.rs"]
mod native;

#[test]
fn caught_rust_unwind_never_publishes_success_and_requires_explicit_retirement() {
    fn panics(
        s: &mut Counter,
        _: &mut Arguments<'_>,
        _: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String> {
        s.count += 1;
        panic!("own-controlled-rust-unwind");
    }
    fn catches(
        s: &mut Counter,
        a: &mut Arguments<'_>,
        c: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String> {
        s.count += 1;
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            c.invoke("ADD", &["1"], |_| {})
        }));
        a.set(1, "99".into())?;
        Ok(Some("7".into()))
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let leaf = registration("ADD", profile(vec![]), panics, &calls);
    let i = imports::Import {
        alias: "ADD".into(),
        service: "APP/LEAF".into(),
        object_id: "leaf-id".into(),
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        export: contract("ADD"),
    };
    let root = registration("ROOT", profile(vec![i]), catches, &calls);
    let p = Package::new(
        "APP/ROOT",
        &[
            Member {
                reference: "APP/ROOT",
                object_id: "root-id",
                registry: &root,
            },
            Member {
                reference: "APP/LEAF",
                object_id: "leaf-id",
                registry: &leaf,
            },
        ],
    )
    .unwrap();
    let f = Fixture::new();
    install(&f, &p);
    let b = Binder::new(1, 4, vec![root, leaf]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = p.link(&b, &o, &j, &lock).unwrap();
    let mut out = [165; 512];
    for _ in 0..2 {
        assert!(
            g.invoke(
                &contract("ROOT"),
                &["1"],
                imports::Limits {
                    work: 100,
                    calls: 10,
                    depth: 8
                },
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
    }
    let mut counts = b
        .close(&o, &j)
        .unwrap()
        .into_iter()
        .map(|s| s.into_source::<Counter>().ok().unwrap().count)
        .collect::<Vec<_>>();
    counts.sort();
    assert_eq!(counts, vec![1, 2]);
}

#[test]
fn constructor_unwind_is_a_guarded_error_without_poisoning_job_cleanup() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let export = contract("ROOT");
    let r = rust_registry::<Counter>(
        imports::descriptor(
            "ROOT".into(),
            "own-ctor-unwind-fixture1".into(),
            vec![export.clone()],
        ),
        profile(vec![]),
        b"own controlled constructor unwind".to_vec(),
        vec![RustExport {
            contract: export,
            entry: add,
        }],
        move || {
            c.fetch_add(1, Ordering::SeqCst);
            panic!("private-constructor-unwind");
        },
    )
    .unwrap();
    let p = Package::new(
        "APP/ROOT",
        &[Member {
            reference: "APP/ROOT",
            object_id: "root-id",
            registry: &r,
        }],
    )
    .unwrap();
    let f = Fixture::new();
    install(&f, &p);
    let b = Binder::new(1, 2, vec![r]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    assert!(p.link(&b, &o, &j, &RwLock::new(())).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(b.close(&o, &j).unwrap().is_empty());
}
