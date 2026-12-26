use super::*;
pub(super) fn flow(name: &str, symbol: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: symbol.into(),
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
                mode: Mode::CopyInOut,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "LOCAL".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
    }
}
pub(super) fn apply() -> Export {
    flow("APPLY", "mixed_c_apply_v1")
}
pub(super) fn c_count() -> Export {
    Export {
        name: "COUNTER".into(),
        native_symbol: "mixed_c_counter_v1".into(),
        parameters: vec![],
        result: Some(Scalar::Int16),
        ..apply()
    }
}
pub(super) fn cobol_state() -> cobol::StateLayout {
    let mut field = vec![b' '; 44];
    field[5] = b'A';
    field[18..23].copy_from_slice(b"COUNT");
    field[29..34].copy_from_slice(b"    5");
    field[34] = b'S';
    field[35..37].copy_from_slice(b" 0");
    field[37] = b'O';
    field[38..41].copy_from_slice(b"  1");
    field[41..44].copy_from_slice(b"  1");
    cobol::StateLayout::from_printer_record(
        &("     A          R STATE\n".to_owned() + &String::from_utf8(field).unwrap() + "\n"),
        "STATE",
        &[("COUNT".into(), "0".into())].into(),
    )
    .unwrap()
}
pub(super) fn c_import() -> imports::Import {
    imports::Import {
        alias: "APPLY".into(),
        service: "APP/CLEAF".into(),
        object_id: "mixed-c-id".into(),
        artifact_sha256: "0".repeat(64),
        export: apply(),
    }
}
pub(super) fn generated() -> std::collections::BTreeMap<String, String> {
    let mut files = std::collections::BTreeMap::new();
    files.insert(
        "apply.h".into(),
        apply().c_borrowed_header("mixed_apply").unwrap(),
    );
    files.insert(
        "counter.h".into(),
        c_count().c_borrowed_header("mixed_counter").unwrap(),
    );
    let state = cobol_state();
    let c = state.copybooks("MSTATE").unwrap();
    for (n, s) in [
        ("record.cpy", c.record),
        ("storage.cpy", c.storage),
        ("procedures.cpy", c.procedures),
    ] {
        files.insert(format!("state.{n}"), s);
    }
    let c = cobol::FrameLayout::new(flow("RUN", "mixed_cobol_run_v1"))
        .unwrap()
        .borrowed_sources("MCOB", "MIXCOBRUN", &state)
        .unwrap();
    for (n, s) in [
        ("record.cpy", c.record),
        ("storage.cpy", c.storage),
        ("procedures.cpy", c.procedures),
        ("args.h", c.args_header),
        ("service.h", c.service_header),
        ("shim.c", c.shim),
    ] {
        files.insert(format!("mcob.{n}"), s);
    }
    let c = c_import().cobol_borrowed_copybooks("IMAP").unwrap();
    for (n, s) in [
        ("record.cpy", c.record),
        ("storage.cpy", c.storage),
        ("procedures.cpy", c.procedures),
    ] {
        files.insert(format!("imap.{n}"), s);
    }
    files
}
#[test]
#[ignore = "Explicit own mixed fixture generation, not qualification"]
fn generate_mixed_fixture_sources() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("L400_MIXED_GENERATE").expect("explicit private destination"),
    );
    assert!(dir.is_absolute() && dir.is_dir());
    for (n, s) in generated() {
        std::fs::write(dir.join(n), s).unwrap();
    }
}
