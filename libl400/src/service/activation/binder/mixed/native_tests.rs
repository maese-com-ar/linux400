use super::generation::*;
use super::*;
use crate::{
    auth::{self, L400Authority},
    object,
    service::activation::tests::Fixture,
};
use l400_rpg_frontend::native::service::BorrowedService;
use std::{
    ffi::c_void,
    fs,
    sync::{
        RwLock,
        atomic::{AtomicUsize, Ordering},
    },
};
mod compiled_rpg {
    include!("fixture/rpg_native.inc");
}
#[repr(C)]
#[derive(Debug)]
struct CState {
    count: i16,
}
unsafe extern "C" {
    fn mixed_c_apply_v1(s: *mut c_void, c: *const c::Call, h: *const c::borrowed::Host) -> u32;
    fn mixed_c_counter_v1(s: *mut c_void, c: *const c::Call, h: *const c::borrowed::Host) -> u32;
    fn mixed_cobol_run_v1(
        s: *mut c_void,
        c: *const c::Call,
        h: *const cobol::borrowed::Host,
    ) -> u32;
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn runtime() -> cobol::Runtime {
    // SAFETY: own synchronous fixtures exclusively coordinate linked libcob on
    // this test thread, close all states explicitly, use --test-threads=1.
    unsafe {
        cobol::Runtime::initialize(cobol::RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
fn descriptor(provider: &str, exports: Vec<Export>) -> Descriptor {
    imports::descriptor(
        provider.into(),
        "own-mixed-static-producers1".into(),
        exports,
    )
}
fn source_payload() -> Vec<u8> {
    let mut bytes = Vec::new();
    for (n, s) in generated() {
        bytes.extend((n.len() as u32).to_le_bytes());
        bytes.extend(n.as_bytes());
        bytes.extend((s.len() as u32).to_le_bytes());
        bytes.extend(s.as_bytes());
    }
    for b in [
        include_bytes!("fixture/leaf.c").as_slice(),
        include_bytes!("fixture/root.cob").as_slice(),
        include_bytes!("fixture/root.rpgle").as_slice(),
        include_bytes!("fixture/rpg_native.inc").as_slice(),
        include_bytes!("native_tests.rs").as_slice(),
        include_bytes!("../../../../../include/l400_service_borrowed_v1.h").as_slice(),
        include_bytes!("../../../../../include/l400_service_cobol_borrowed_v1.h").as_slice(),
        include_bytes!("../../../../../include/l400_service_v1.h").as_slice(),
    ] {
        bytes.extend((b.len() as u32).to_le_bytes());
        bytes.extend(b);
    }
    bytes
}
fn import_for(
    alias: &str,
    reference: &str,
    id: &str,
    registry: &Registry<State>,
    index: usize,
) -> imports::Import {
    imports::Import {
        alias: alias.into(),
        service: reference.into(),
        object_id: id.into(),
        artifact_sha256: crate::spool::digest(&registry.artifact().unwrap()),
        export: registry.descriptor().exports[index].clone(),
    }
}
struct RustRoot {
    count: u16,
    action: u8,
    done: bool,
    path: std::path::PathBuf,
    profile: String,
}
fn rust_root(
    state: &mut RustRoot,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    context.work(1)?;
    state.count += 1;
    let mut returned = None;
    for (alias, step) in [("RPGRUN", 0), ("COBRUN", 1), ("DIRECT", 2)] {
        context.work(1)?;
        let input = (0..4)
            .map(|i| args.get(i).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        let input = input.iter().map(String::as_str).collect::<Vec<_>>();
        let mut reply = None;
        if context.invoke(alias, &input, |r| reply = Some(r)).is_err() {
            return Err("private-mixed-native-failure".into());
        }
        let reply = reply.ok_or("Missing mixed native response")?;
        for (i, t) in reply.values {
            args.set(i as usize, t)?;
        }
        returned = reply.result;
        if step == 0 && !state.done {
            state.done = true;
            if state.action == 1 {
                auth::set_object_authorities(
                    &state.path,
                    &[
                        (state.profile.clone(), L400Authority::Exclude),
                        ("*PUBLIC".into(), L400Authority::Exclude),
                    ]
                    .into(),
                )
                .map_err(|_| "Own fixture revoke")?;
            }
            if state.action == 2 {
                xattr::set(&state.path, object::L400_ID_ATTR, b"replacement-id")
                    .map_err(|_| "Own fixture replace")?;
            }
        }
    }
    Ok(returned)
}
struct Setup {
    fixture: Fixture,
    registries: Vec<Registry<State>>,
    package: Package,
    constructors: Arc<AtomicUsize>,
}
fn setup(rt: &cobol::Runtime, action: u8) -> Setup {
    let fixture = Fixture::new();
    let constructors = Arc::new(AtomicUsize::new(0));
    let calls = constructors.clone();
    // SAFETY: exact reviewed own statically linked C11 bodies understand repr(C)
    // CState and bounded borrowed ABI2 spans, charge work and retain no pointers.
    let c = unsafe {
        c_registry(
            descriptor("MIXC", vec![apply(), c_count()]),
            profile(vec![]),
            source_payload(),
            vec![
                c::borrowed::Definition {
                    contract: apply(),
                    entry: mixed_c_apply_v1,
                },
                c::borrowed::Definition {
                    contract: c_count(),
                    entry: mixed_c_counter_v1,
                },
            ],
            vec![],
            move || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(CState { count: 0 })
            },
        )
    }
    .unwrap();
    let ci = import_for("APPLY", "APP/CLEAF", "mixed-c-id", &c, 0);
    let rgpcounter = Export {
        name: "COUNTER".into(),
        native_symbol: "mixed_rpg_counter_v1".into(),
        parameters: vec![],
        result: Some(Scalar::Int16),
        ..flow("RUN", "mixed_rpg_run_v1")
    };
    let rpg = rpg_registry::<compiled_rpg::Service>(
        descriptor("MIXRPG", vec![flow("RUN", "mixed_rpg_run_v1"), rgpcounter]),
        profile(vec![ci.clone()]),
        source_payload(),
    )
    .unwrap();
    // SAFETY: generated own IS INITIAL module/shim, explicit text-state layout
    // and same-thread existing owned Runtime/Lease, no arbitrary binary/lookup.
    let cobol = unsafe {
        cobol_registry(
            rt,
            descriptor("MIXCOBOL", vec![flow("RUN", "mixed_cobol_run_v1")]),
            profile(vec![ci.clone()]),
            source_payload(),
            cobol_state(),
            vec![cobol::borrowed::Definition {
                contract: flow("RUN", "mixed_cobol_run_v1"),
                module: "MIXCOBRUN".into(),
                entry: mixed_cobol_run_v1,
            }],
            vec![cobol::borrowed::ImportDefinition {
                alias: ci.alias.clone(),
                frame: cobol::FrameLayout::new(ci.export.clone()).unwrap(),
            }],
        )
    }
    .unwrap();
    let rp = import_for("RPGRUN", "APP/RPG", "mixed-rpg-id", &rpg, 0);
    let cp = import_for("COBRUN", "APP/COBOL", "mixed-cobol-id", &cobol, 0);
    let direct = imports::Import {
        alias: "DIRECT".into(),
        ..ci
    };
    let path = fixture.root.path().join("APP/CLEAF");
    let user = fixture.owner(0).identity.profile.clone();
    let calls = constructors.clone();
    let mut payload = source_payload();
    payload.push(action);
    if action != 0 {
        payload.extend(path.as_os_str().as_encoded_bytes());
        payload.extend(user.as_bytes());
    }
    let root = rust_registry(
        descriptor("MIXRUST", vec![flow("ROOT", "mixed_rust_root_v1")]),
        profile(vec![rp, cp, direct]),
        payload,
        vec![RustExport {
            contract: flow("ROOT", "mixed_rust_root_v1"),
            entry: rust_root,
        }],
        move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(RustRoot {
                count: 0,
                action,
                done: false,
                path: path.clone(),
                profile: user.clone(),
            })
        },
    )
    .unwrap();
    let package = Package::new(
        "APP/ROOT",
        &[
            Member {
                reference: "APP/ROOT",
                object_id: "mixed-root-id",
                registry: &root,
            },
            Member {
                reference: "APP/RPG",
                object_id: "mixed-rpg-id",
                registry: &rpg,
            },
            Member {
                reference: "APP/COBOL",
                object_id: "mixed-cobol-id",
                registry: &cobol,
            },
            Member {
                reference: "APP/CLEAF",
                object_id: "mixed-c-id",
                registry: &c,
            },
        ],
    )
    .unwrap();
    Setup {
        fixture,
        registries: vec![root, rpg, cobol, c],
        package,
        constructors,
    }
}
fn limits() -> imports::Limits {
    imports::Limits {
        work: 500,
        calls: 30,
        depth: 8,
    }
}
fn inputs(note: &str) -> [&str; 4] {
    ["9007199254740992.03", note, "0", "0"]
}
fn call(g: &imports::Graph<'_, State>, export: &Export, input: &[&str]) -> Reply {
    let mut out = [165; 2048];
    let n = g.invoke(export, input, limits(), &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
fn retired(states: Vec<State>) -> (u16, i16, String) {
    let mut root = None;
    let mut c = None;
    let mut cobol = None;
    for s in states {
        match s.language() {
            Language::Rust => root = Some(s.into_source::<RustRoot>().ok().unwrap().count),
            Language::C => {
                c = Some(
                    s.into_source::<c::borrowed::Provider<CState>>()
                        .ok()
                        .unwrap()
                        .into_inner()
                        .count,
                )
            }
            Language::Cobol => {
                cobol = Some(
                    s.source::<cobol::borrowed::Instance>()
                        .unwrap()
                        .state()
                        .unwrap()["COUNT"]
                        .clone(),
                )
            }
            Language::Rpg => {
                assert!(s.source::<rpg::borrowed::Provider>().is_some());
            }
        }
    }
    (root.unwrap(), c.unwrap(), cobol.unwrap())
}
#[test]
fn mixed_fixture_emission_is_reproducible_and_uses_native_modules() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/service/activation/binder/mixed/fixture");
    for (n, s) in generated() {
        assert_eq!(fs::read_to_string(dir.join(n)).unwrap(), s);
    }
    assert_eq!(
        l400_rpg_frontend::service_producer::BorrowedProgram::compile(include_str!(
            "fixture/root.rpgle"
        ))
        .unwrap()
        .emit_rust_module(&["RUN", "COUNTER"])
        .unwrap(),
        include_str!("fixture/rpg_native.inc")
    );
    assert_eq!(compiled_rpg::Service::imports().len(), 1);
}
#[test]
fn package_roundtrip_executes_rust_rpg_cobol_and_one_shared_c_leaf() {
    let mut rt = runtime();
    let s = setup(&rt, 0);
    assert_eq!(s.constructors.load(Ordering::SeqCst), 0);
    let bytes = s.package.bytes().unwrap();
    let p = Package::decode(&bytes).unwrap();
    p.verify_registrations(&s.registries).unwrap();
    assert_eq!(p.nodes().len(), 4);
    for lang in [Language::Rust, Language::Rpg, Language::Cobol, Language::C] {
        assert_eq!(p.nodes().iter().filter(|n| n.language() == lang).count(), 1);
    }
    install(&s.fixture, &p);
    let b = Binder::new(2, 8, s.registries).unwrap();
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = p.link(&b, &o, &j, &lock).unwrap();
    let export = flow("ROOT", "mixed_rust_root_v1");
    for count in ["3", "6"] {
        let r = call(&g, &export, &inputs("before  "));
        assert_eq!(r.result.as_deref(), Some("9007199254740992.03"));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, count.into()), (3, "1".into())]
        );
    }
    let rpg = p
        .nodes()
        .iter()
        .find(|n| n.language() == Language::Rpg)
        .unwrap();
    let rg = imports::Graph::link(&b, &o, &j, &lock, rpg.reference(), rpg.descriptor()).unwrap();
    assert_eq!(
        call(&rg, &rpg.descriptor().exports[1], &[])
            .result
            .as_deref(),
        Some("2")
    );
    let other = s.fixture.owner(1);
    let oj = b.open(&other).unwrap();
    let separate = p.link(&b, &other, &oj, &lock).unwrap();
    assert_eq!(
        call(&separate, &export, &inputs("before  ")).values[1].1,
        "3"
    );
    assert_eq!(s.constructors.load(Ordering::SeqCst), 4);
    let states = b.close(&o, &j).unwrap();
    assert_eq!(states.len(), 4);
    assert_eq!(retired(states), (2, 6, "2".into()));
    let states = b.close(&other, &oj).unwrap();
    assert!(matches!(rt.close(), Err(Error::Busy)));
    assert_eq!(retired(states), (1, 3, "1".into()));
    rt.close().unwrap();
    assert!(
        g.invoke(&export, &inputs("before  "), limits(), &mut [165; 2048])
            .is_err()
    );
}
#[test]
fn mixed_budget_never_resets_between_language_branches_and_keeps_prior_effects() {
    for (l, effects) in [
        (
            imports::Limits {
                work: 500,
                calls: 3,
                depth: 8,
            },
            1,
        ),
        (
            imports::Limits {
                work: 10,
                calls: 30,
                depth: 8,
            },
            1,
        ),
        (
            imports::Limits {
                work: 500,
                calls: 30,
                depth: 5,
            },
            0,
        ),
    ] {
        let mut rt = runtime();
        let s = setup(&rt, 0);
        install(&s.fixture, &s.package);
        let b = Binder::new(1, 8, s.registries).unwrap();
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = [165; 2048];
        assert!(
            g.invoke(
                &flow("ROOT", "mixed_rust_root_v1"),
                &inputs("before  "),
                l,
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        assert_eq!(retired(b.close(&o, &j).unwrap()), (1, effects, "0".into()));
        rt.close().unwrap();
    }
    let mut rt = runtime();
    let s = setup(&rt, 0);
    install(&s.fixture, &s.package);
    let b = Binder::new(1, 8, s.registries).unwrap();
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = s.package.link(&b, &o, &j, &lock).unwrap();
    assert!(
        g.invoke(
            &flow("ROOT", "mixed_rust_root_v1"),
            &inputs("before  "),
            imports::Limits {
                work: 20,
                calls: 6,
                depth: 6
            },
            &mut [165; 2048]
        )
        .is_ok()
    );
    assert_eq!(retired(b.close(&o, &j).unwrap()), (1, 3, "1".into()));
    rt.close().unwrap();
}
#[test]
fn mixed_native_error_and_root_capacity_do_not_publish_partial_copies() {
    for (note, capacity, effects, cob_count) in
        [("FAIL    ", 2048, 1, "0"), ("before  ", 1, 3, "1")]
    {
        let mut rt = runtime();
        let s = setup(&rt, 0);
        install(&s.fixture, &s.package);
        let b = Binder::new(1, 8, s.registries).unwrap();
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = vec![165; capacity];
        assert!(
            g.invoke(
                &flow("ROOT", "mixed_rust_root_v1"),
                &inputs(note),
                limits(),
                &mut out
            )
            .is_err()
        );
        assert!(out.iter().all(|b| *b == 165));
        assert_eq!(
            retired(b.close(&o, &j).unwrap()),
            (1, effects, cob_count.into())
        );
        rt.close().unwrap();
    }
    // Exercise COBOL's complete-frame error acceptance with the C callee too.
    let mut rt = runtime();
    let s = setup(&rt, 0);
    install(&s.fixture, &s.package);
    let node = s
        .package
        .nodes()
        .iter()
        .find(|n| n.language() == Language::Cobol)
        .unwrap();
    let b = Binder::new(1, 8, s.registries).unwrap();
    let o = s.fixture.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let g = imports::Graph::link(&b, &o, &j, &lock, node.reference(), node.descriptor()).unwrap();
    let mut out = [165; 2048];
    let e = g
        .invoke(
            &node.descriptor().exports[0],
            &inputs("FAIL    "),
            limits(),
            &mut out,
        )
        .unwrap_err();
    assert!(
        !e.to_string().contains("status 8"),
        "COBOL frame was partly copied"
    );
    assert!(out.iter().all(|b| *b == 165));
    drop(b.close(&o, &j).unwrap());
    rt.close().unwrap();
}
#[test]
fn late_authority_or_id_change_in_mixed_graph_withholds_private_results_and_errors() {
    for action in [1, 2] {
        let mut rt = runtime();
        let s = setup(&rt, action);
        install(&s.fixture, &s.package);
        let b = Binder::new(1, 8, s.registries).unwrap();
        let o = s.fixture.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        let g = s.package.link(&b, &o, &j, &lock).unwrap();
        let mut out = [165; 2048];
        let e = g
            .invoke(
                &flow("ROOT", "mixed_rust_root_v1"),
                &inputs("before  "),
                limits(),
                &mut out,
            )
            .unwrap_err();
        assert!(!e.to_string().contains("private-mixed-native-failure"));
        assert!(out.iter().all(|b| *b == 165));
        assert_eq!(retired(b.close(&o, &j).unwrap()), (1, 1, "0".into()));
        rt.close().unwrap();
    }
}
#[test]
fn mixed_package_data_never_reconstructs_or_loads_native_code() {
    let mut rt = runtime();
    let s = setup(&rt, 0);
    let p = Package::decode(&s.package.bytes().unwrap()).unwrap();
    assert!(p.verify_registrations(&[]).is_err());
    assert!(crate::compiler::service::Package::decode(&p.bytes().unwrap()).is_err());
    assert_eq!(s.constructors.load(Ordering::SeqCst), 0);
    rt.close().unwrap();
}

#[test]
fn cobol_callback_contains_rust_unwind_and_releases_module_and_state_leases() {
    struct Counter(u16);
    fn leaf(
        state: &mut Counter,
        _: &mut Arguments<'_>,
        context: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String> {
        context.work(1)?;
        state.0 += 1;
        panic!("own-controlled-callback-unwind");
    }
    let mut rt = runtime();
    let leaf = rust_registry(
        descriptor("MIXUNWIND", vec![apply()]),
        profile(vec![]),
        b"own reviewed in-process Rust callback unwind fixture".to_vec(),
        vec![RustExport {
            contract: apply(),
            entry: leaf,
        }],
        || Ok(Counter(0)),
    )
    .unwrap();
    let import = import_for("APPLY", "APP/LEAF", "unwind-leaf-id", &leaf, 0);
    // SAFETY: the same reviewed, statically linked IS INITIAL fixture and
    // generated ABI2 shim as above; only the linked target registration differs.
    let root = unsafe {
        cobol_registry(
            &rt,
            descriptor("MIXUNWINDCOB", vec![flow("RUN", "mixed_cobol_run_v1")]),
            profile(vec![import.clone()]),
            source_payload(),
            cobol_state(),
            vec![cobol::borrowed::Definition {
                contract: flow("RUN", "mixed_cobol_run_v1"),
                module: "MIXCOBRUN".into(),
                entry: mixed_cobol_run_v1,
            }],
            vec![cobol::borrowed::ImportDefinition {
                alias: import.alias,
                frame: cobol::FrameLayout::new(import.export).unwrap(),
            }],
        )
    }
    .unwrap();
    let package = Package::new(
        "APP/ROOT",
        &[
            Member {
                reference: "APP/ROOT",
                object_id: "unwind-root-id",
                registry: &root,
            },
            Member {
                reference: "APP/LEAF",
                object_id: "unwind-leaf-id",
                registry: &leaf,
            },
        ],
    )
    .unwrap();
    let fixture = Fixture::new();
    install(&fixture, &package);
    let b = Binder::new(1, 4, vec![root, leaf]).unwrap();
    let owner = fixture.owner(0);
    let job = b.open(&owner).unwrap();
    let lock = RwLock::new(());
    let graph = package.link(&b, &owner, &job, &lock).unwrap();
    for _ in 0..2 {
        let mut out = [165; 2048];
        let error = graph
            .invoke(
                &flow("RUN", "mixed_cobol_run_v1"),
                &inputs("before  "),
                limits(),
                &mut out,
            )
            .unwrap_err();
        assert!(!error.to_string().contains("status 8"));
        assert!(out.iter().all(|byte| *byte == 165));
        // The foreign callback returned normally: no stuck module guard.
        rt.run("MIXCOBRUN", || ()).unwrap();
    }
    let states = b.close(&owner, &job).unwrap();
    assert!(matches!(rt.close(), Err(Error::Busy)));
    for state in &states {
        match state.language() {
            Language::Rust => assert_eq!(state.source::<Counter>().unwrap().0, 1),
            Language::Cobol => assert_eq!(
                state
                    .source::<cobol::borrowed::Instance>()
                    .unwrap()
                    .state()
                    .unwrap()["COUNT"],
                "2"
            ),
            _ => panic!("Unexpected fixture language"),
        }
    }
    drop(states);
    rt.close().unwrap();
}
