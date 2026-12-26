use super::*;
fn field(name: &str, width: u32, scale: u32, row: usize) -> String {
    let mut b = vec![b' '; 44];
    b[5] = b'A';
    b[18..18 + name.len()].copy_from_slice(name.as_bytes());
    b[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
    b[34] = b'S';
    b[35..37].copy_from_slice(format!("{scale:>2}").as_bytes());
    b[37] = b'O';
    b[38..41].copy_from_slice(format!("{row:>3}").as_bytes());
    b[41..44].copy_from_slice(b"  1");
    String::from_utf8(b).unwrap() + "\n"
}
fn state() -> StateLayout {
    StateLayout::from_printer_record(
        &("     A          R STATE\n".to_owned()
            + &field("COUNT", 5, 0, 1)
            + &field("TOTAL", 31, 2, 2)),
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
        native_symbol: "borrowed_cob_post_v1".into(),
        semantic_version: 1,
        context: imports::CONTEXT.into(),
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
    }
}
fn root() -> Export {
    Export {
        name: "RUN".into(),
        native_symbol: "borrowed_cob_root_v1".into(),
        ..post()
    }
}
fn read() -> Export {
    Export {
        name: "READ".into(),
        native_symbol: "borrowed_cob_read_v1".into(),
        parameters: vec![],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
        ..post()
    }
}
fn import() -> Import {
    Import {
        alias: "POST".into(),
        service: "APP/LEAF".into(),
        object_id: "cob-leaf-id".into(),
        artifact_sha256: "0".repeat(64),
        export: post(),
    }
}
fn generated() -> std::collections::BTreeMap<String, String> {
    let state = state();
    let mut files = std::collections::BTreeMap::new();
    let copies = state.copybooks("SSTATE").unwrap();
    files.insert("state.record.cpy".into(), copies.record);
    files.insert("state.storage.cpy".into(), copies.storage);
    files.insert("state.procedures.cpy".into(), copies.procedures);
    for (e, prefix, module) in [
        (root(), "BRUN", "BORROWROOT"),
        (post(), "BPST", "BORROWPOST"),
        (read(), "BRD", "BORROWREAD"),
    ] {
        let s = FrameLayout::new(e)
            .unwrap()
            .borrowed_sources(prefix, module, &state)
            .unwrap();
        let p = prefix.to_ascii_lowercase();
        for (n, data) in [
            ("record.cpy", s.record),
            ("storage.cpy", s.storage),
            ("procedures.cpy", s.procedures),
            ("args.h", s.args_header),
            ("service.h", s.service_header),
            ("shim.c", s.shim),
        ] {
            files.insert(format!("{p}.{n}"), data);
        }
    }
    let c = import().cobol_borrowed_copybooks("IPST").unwrap();
    for (n, data) in [
        ("record.cpy", c.record),
        ("storage.cpy", c.storage),
        ("procedures.cpy", c.procedures),
    ] {
        files.insert(format!("ipst.{n}"), data);
    }
    files
}
#[test]
#[ignore = "Explicit own borrowed copybook/shim generation, not qualification"]
fn generate_own_borrowed_cobol_sources() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("L400_BORROWED_COBOL_GENERATE")
            .expect("explicit own temporary destination"),
    );
    assert!(dir.is_absolute() && dir.is_dir());
    for (n, data) in generated() {
        std::fs::write(dir.join(n), data).unwrap();
    }
}
#[test]
fn cobol_borrowed_frame_and_source_profiles_reject_legacy_contracts() {
    let e = post();
    let f = FrameLayout::new(e.clone()).unwrap();
    assert!(f.sources("X", "MOD", &state()).is_err());
    let mut e = e;
    e.context = "none".into();
    let legacy = FrameLayout::new(e).unwrap();
    assert!(legacy.borrowed_sources("X", "MOD", &state()).is_err());
    assert!(f.decode(&legacy.initialize()).is_err());
    let mut i = import();
    i.alias = "bad alias".into();
    assert!(i.cobol_borrowed_copybooks("X").is_err());
    assert!(import().cobol_borrowed_copybooks("bad_prefix").is_err());
    let source = f.borrowed_sources("BPST", "BORROWPOST", &state()).unwrap();
    assert!(source.record.contains("BPST-HOST USAGE POINTER"));
    assert!(!source.storage.contains("BPST-HOST USAGE POINTER"));
    assert!(source.shim.contains("host->enter"));
    assert!(!source.shim.contains("cob_init"));
}
#[cfg(feature = "native-service-borrowed-cobol-tests")]
#[path = "native_tests.rs"]
mod native;
