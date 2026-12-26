use super::*;
fn contract(name: &str, symbol: &str) -> Export {
    Export {
        name: name.into(),
        native_symbol: symbol.into(),
        semantic_version: 1,
        context: imports::CONTEXT.into(),
        parameters: vec![
            Parameter {
                name: "DELTA".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "NOTE".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Character { length: 8 },
            },
            Parameter {
                name: "RECEIPT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "FLAG".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Indicator,
            },
            Parameter {
                name: "EXACT".into(),
                mode: Mode::Value,
                scalar: Scalar::Decimal {
                    precision: 31,
                    scale: 2,
                },
            },
        ],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
    }
}
fn root() -> Export {
    contract("ROOT", "borrowed_root_v1")
}
fn leaf() -> Export {
    contract("ADD", "borrowed_leaf_v1")
}
fn count() -> Export {
    Export {
        name: "COUNT".into(),
        native_symbol: "borrowed_count_v1".into(),
        semantic_version: 1,
        context: imports::CONTEXT.into(),
        parameters: vec![],
        result: Some(Scalar::Int16),
    }
}
fn import() -> Import {
    Import {
        alias: "ADD".into(),
        service: "APP/LEAF".into(),
        object_id: "c-leaf-id".into(),
        artifact_sha256: "0".repeat(64),
        export: leaf(),
    }
}
fn headers() -> [(String, String); 4] {
    [
        (
            "root.h".into(),
            root().c_borrowed_header("own_root").unwrap(),
        ),
        (
            "leaf.h".into(),
            leaf().c_borrowed_header("own_leaf").unwrap(),
        ),
        (
            "count.h".into(),
            count().c_borrowed_header("own_count").unwrap(),
        ),
        (
            "import.h".into(),
            import().c_borrowed_header("own_import").unwrap(),
        ),
    ]
}
#[test]
#[ignore = "Explicit own header generation, not qualification"]
fn emit_own_borrowed_c_fixture_headers() {
    let path = std::path::PathBuf::from(
        std::env::var_os("L400_BORROWED_C_HEADER_DIR")
            .expect("explicit temporary header destination"),
    );
    assert!(path.is_absolute() && path.is_dir());
    for (name, header) in headers() {
        std::fs::write(path.join(name), header).unwrap();
    }
}
#[test]
fn legacy_and_borrowed_c_headers_reject_each_others_profile() {
    assert!(leaf().c_header("x").is_err());
    let mut old = leaf();
    old.context = "none".into();
    assert!(old.c_borrowed_header("x").is_err());
    assert!(old.c_header("x").is_ok());
    assert!(leaf().c_borrowed_header("bad-prefix").is_err());
    let mut i = import();
    i.alias = "bad alias".into();
    assert!(i.c_borrowed_header("x").is_err());
    let mut i = import();
    i.export.semantic_version = 2;
    assert_ne!(
        i.c_borrowed_header("x").unwrap(),
        import().c_borrowed_header("x").unwrap()
    );
}
#[cfg(feature = "native-service-borrowed-c-tests")]
#[path = "native_tests.rs"]
mod native;
