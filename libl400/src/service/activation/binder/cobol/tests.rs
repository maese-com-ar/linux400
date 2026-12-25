use super::*;
fn field(name: &str, width: u32, kind: u8, scale: u32, row: usize) -> String {
    let mut line = vec![b' '; 44];
    line[5] = b'A';
    line[18..18 + name.len()].copy_from_slice(name.as_bytes());
    line[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
    line[34] = kind;
    if kind == b'S' {
        line[35..37].copy_from_slice(format!("{scale:>2}").as_bytes());
    }
    line[37] = b'O';
    line[38..41].copy_from_slice(format!("{row:>3}").as_bytes());
    line[41..44].copy_from_slice(b"  1");
    String::from_utf8(line).unwrap() + "\n"
}
fn state() -> StateLayout {
    let source = "     A          R STATE\n".to_string()
        + &field("COUNT", 5, b'S', 0, 1)
        + &field("TOTAL", 31, b'S', 2, 2);
    StateLayout::from_printer_record(
        &source,
        "STATE",
        &[
            ("COUNT".into(), "0".into()),
            ("TOTAL".into(), "9007199254740992.03".into()),
        ]
        .into(),
    )
    .unwrap()
}
fn post() -> Export {
    Export {
        name: "POST".into(),
        native_symbol: "cob_post_v1".into(),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "DELTA".into(),
                mode: Mode::Value,
                scalar: Scalar::Decimal {
                    precision: 31,
                    scale: 2,
                },
            },
            Parameter {
                name: "NOTE".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Character { length: 8 },
            },
            Parameter {
                name: "COUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "LOCAL".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
        context: "none".into(),
    }
}
fn read() -> Export {
    Export {
        name: "READ".into(),
        native_symbol: "cob_read_v1".into(),
        semantic_version: 1,
        parameters: vec![],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
        context: "none".into(),
    }
}
fn generated() -> std::collections::BTreeMap<String, String> {
    let state = state();
    let mut files = std::collections::BTreeMap::new();
    let copies = state.copybooks("SSTATE").unwrap();
    files.insert("svcstate.record.cpy".into(), copies.record);
    files.insert("svcstate.storage.cpy".into(), copies.storage);
    files.insert("svcstate.procedures.cpy".into(), copies.procedures);
    for (e, prefix, module) in [(post(), "CPST", "COBE2POST"), (read(), "CRD", "COBE2READ")] {
        let s = FrameLayout::new(e)
            .unwrap()
            .sources(prefix, module, &state)
            .unwrap();
        let p = prefix.to_ascii_lowercase();
        for (name, data) in [
            ("record.cpy", s.record),
            ("storage.cpy", s.storage),
            ("procedures.cpy", s.procedures),
            ("args.h", s.args_header),
            ("service.h", s.service_header),
            ("shim.c", s.shim),
        ] {
            files.insert(format!("{p}.{name}"), data);
        }
    }
    files
}
#[test]
#[ignore = "Explicit generated fixture setup, not product qualification"]
fn generate_cobol_fixture_bindings() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("L400_SERVICE_COBOL_GENERATE").expect("explicit private output dir"),
    );
    assert!(dir.is_absolute() && dir.is_dir());
    for (name, data) in generated() {
        std::fs::write(dir.join(name), data).unwrap();
    }
}
#[test]
fn full_frame_contract_and_types_are_not_replaced_by_equal_record_shape() {
    let a = FrameLayout::new(post()).unwrap();
    let mut b = post();
    b.semantic_version = 2;
    let b = FrameLayout::new(b).unwrap();
    assert!(a.decode(&b.initialize()).is_err());
    let mut e = post();
    e.parameters[1].scalar = Scalar::Character { length: 256 };
    assert!(FrameLayout::new(e).is_err());
    let mut e = post();
    e.context = "sql".into();
    assert!(FrameLayout::new(e).is_err());
    assert!(a.sources("bad_prefix", "COBE2POST", &state()).is_err());
    assert!(a.sources("CPST", "lower_module", &state()).is_err());
}
#[test]
fn state_layout_reuses_typed_record_validation_and_frame_is_bounded() {
    let s = state();
    assert_eq!(
        s.decode(s.initial()).unwrap()["TOTAL"],
        "9007199254740992.03"
    );
    let f = FrameLayout::new(post()).unwrap();
    assert!(f.len() < 65536);
    let mut b = f.initialize();
    b[0] ^= 1;
    assert!(f.decode(&b).is_err());
}
#[cfg(feature = "native-service-cobol-tests")]
#[path = "native_tests.rs"]
mod native;

static LIFECYCLE_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
static MODEL_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
unsafe extern "C" fn model_initialized() -> i32 {
    i32::from(MODEL_ACTIVE.load(std::sync::atomic::Ordering::SeqCst))
}
unsafe extern "C" fn model_init(_: i32, _: *mut *mut std::ffi::c_char) {
    MODEL_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
}
unsafe extern "C" fn model_tidy() -> i32 {
    MODEL_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    0
}
fn model_ops() -> RuntimeOps {
    RuntimeOps {
        initialized: model_initialized,
        init: model_init,
        tidy: model_tidy,
    }
}
#[test]
fn lifecycle_model_drains_instances_nested_modules_and_refuses_wrong_thread_or_old_generation() {
    let _serial = LIFECYCLE_TEST.lock().unwrap();
    // SAFETY: synthetic model ops only, coordinated by this test mutex.
    let mut runtime = unsafe { Runtime::initialize(model_ops()) }.unwrap();
    assert!(matches!(
        unsafe { Runtime::initialize(model_ops()) },
        Err(Error::Busy)
    ));
    runtime
        .run("OUTER", || {
            assert!(matches!(runtime.run("OUTER", || ()), Err(Error::Busy)));
            runtime.run("INNER", || ()).unwrap();
        })
        .unwrap();
    let core = runtime.core.clone();
    assert!(
        std::thread::spawn(move || matches!(core.enter("OTHER"), Err(Error::OwnerChanged)))
            .join()
            .unwrap()
    );
    let lease = runtime.core.instance().unwrap();
    assert!(matches!(runtime.close(), Err(Error::Busy)));
    assert!(matches!(runtime.run("OUTER", || ()), Err(Error::Closing)));
    drop(lease);
    runtime.close().unwrap();
    assert!(matches!(runtime.close(), Err(Error::Closed)));
    let mut next = unsafe { Runtime::initialize(model_ops()) }.unwrap();
    assert!(matches!(runtime.core.enter("OLD"), Err(Error::Closed)));
    next.close().unwrap();
}
#[test]
fn lifecycle_model_never_adopts_or_tidies_external_runtime() {
    let _serial = LIFECYCLE_TEST.lock().unwrap();
    MODEL_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    // SAFETY: synthetic model tests no native runtime; no operations on the host.
    assert!(matches!(
        unsafe { Runtime::initialize(model_ops()) },
        Err(Error::Invalid(_))
    ));
    assert!(MODEL_ACTIVE.load(std::sync::atomic::Ordering::SeqCst));
    MODEL_ACTIVE.store(false, std::sync::atomic::Ordering::SeqCst);
    let mut runtime = unsafe { Runtime::initialize(model_ops()) }.unwrap();
    runtime.close().unwrap();
}

#[test]
fn generated_copybooks_shims_and_headers_match_the_compiled_fixture() {
    let expected = [
        (
            "svcstate.record.cpy",
            include_str!("fixture/svcstate.record.cpy"),
        ),
        (
            "svcstate.storage.cpy",
            include_str!("fixture/svcstate.storage.cpy"),
        ),
        (
            "svcstate.procedures.cpy",
            include_str!("fixture/svcstate.procedures.cpy"),
        ),
        ("cpst.record.cpy", include_str!("fixture/cpst.record.cpy")),
        ("cpst.storage.cpy", include_str!("fixture/cpst.storage.cpy")),
        (
            "cpst.procedures.cpy",
            include_str!("fixture/cpst.procedures.cpy"),
        ),
        ("cpst.args.h", include_str!("fixture/cpst.args.h")),
        ("cpst.service.h", include_str!("fixture/cpst.service.h")),
        ("cpst.shim.c", include_str!("fixture/cpst.shim.c")),
        ("crd.record.cpy", include_str!("fixture/crd.record.cpy")),
        ("crd.storage.cpy", include_str!("fixture/crd.storage.cpy")),
        (
            "crd.procedures.cpy",
            include_str!("fixture/crd.procedures.cpy"),
        ),
        ("crd.args.h", include_str!("fixture/crd.args.h")),
        ("crd.service.h", include_str!("fixture/crd.service.h")),
        ("crd.shim.c", include_str!("fixture/crd.shim.c")),
    ];
    let generated = generated();
    assert_eq!(expected.len(), generated.len());
    for (name, text) in expected {
        assert_eq!(generated[name], text, "{name}");
    }
}
