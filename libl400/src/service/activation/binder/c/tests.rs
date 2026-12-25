use super::*;
fn post() -> Export {
    Export {
        name: "POST".into(),
        native_symbol: "fixture_post_v1".into(),
        semantic_version: 1,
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
        ],
        result: Some(Scalar::Int16),
        context: "none".into(),
    }
}
fn read() -> Export {
    Export {
        name: "READ".into(),
        native_symbol: "fixture_read_v1".into(),
        semantic_version: 1,
        parameters: vec![],
        result: Some(Scalar::Int16),
        context: "none".into(),
    }
}
fn echo() -> Export {
    Export {
        name: "ECHO".into(),
        native_symbol: "fixture_echo_v1".into(),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "EXACT".into(),
                mode: Mode::Value,
                scalar: Scalar::Decimal {
                    precision: 31,
                    scale: 2,
                },
            },
            Parameter {
                name: "FLAG".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Indicator,
            },
            Parameter {
                name: "NOTE".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Character { length: 3 },
            },
        ],
        result: Some(Scalar::Decimal {
            precision: 31,
            scale: 2,
        }),
        context: "none".into(),
    }
}
#[test]
#[ignore = "Explicit fixture header generation, not product qualification"]
fn emit_native_fixture_headers_from_real_export_contract() {
    let headers = [
        ("fixture_post.h", post().c_header("fixture_post").unwrap()),
        ("fixture_read.h", read().c_header("fixture_read").unwrap()),
        ("fixture_echo.h", echo().c_header("fixture_echo").unwrap()),
    ];
    if let Ok(dir) = std::env::var("L400_SERVICE_C_HEADER_DIR") {
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.is_absolute() && dir.is_dir());
        for (name, data) in headers {
            std::fs::write(dir.join(name), data).unwrap();
        }
    }
}
#[test]
fn generated_signatures_are_exact_and_reject_bad_prefix_or_unsupported_context() {
    assert_eq!(
        post().c_header("fixture_post").unwrap(),
        include_str!("fixture_post.h")
    );
    assert_eq!(
        read().c_header("fixture_read").unwrap(),
        include_str!("fixture_read.h")
    );
    assert_eq!(
        echo().c_header("fixture_echo").unwrap(),
        include_str!("fixture_echo.h")
    );
    assert!(post().c_header("bad-prefix").is_err());
    let mut e = post();
    e.context = "sql".into();
    assert!(e.c_header("x").is_err());
}
#[cfg(feature = "native-service-c-tests")]
#[path = "native_tests.rs"]
mod native;
