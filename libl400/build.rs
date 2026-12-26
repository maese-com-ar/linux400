use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_COBOL_RECORD_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_COBOL_RECORD_TESTS").is_some() {
        let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let root = out.join(format!(
            "cobrec-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let mut build = cc::Build::new();
        for name in ["scanrec", "editrec", "scansql", "editsql"] {
            let source = PathBuf::from("../cob400_compiler/tests/record_programs")
                .join(format!("{name}.cob"));
            let config = source.with_extension("json");
            println!("cargo:rerun-if-changed={}", source.display());
            println!("cargo:rerun-if-changed={}", config.display());
            let config =
                l400_rpg_frontend::cobol_records::Config::decode(&std::fs::read(config).unwrap())
                    .unwrap();
            let module = l400_rpg_frontend::cobol_records::native::compile(
                l400_rpg_frontend::native_cobol::Options {
                    prefix: "COBREC1".into(),
                    source,
                    output: root.join(name),
                    cobc: std::env::var_os("COBC").expect("existing COBC"),
                    cc: "cc".into(),
                    ar: "ar".into(),
                    nm: "nm".into(),
                },
                config,
            )
            .expect("own reviewed native COBOL record fixture");
            if matches!(name, "scansql" | "editsql") {
                println!(
                    "cargo:rustc-env=L400_CONTEXT2_{}_MODULE={}",
                    name.to_ascii_uppercase(),
                    module.display()
                );
            }
            build.object(module);
        }
        build.compile("l400_cobrec_fixtures");
        println!(
            "cargo:rustc-link-search=native={}",
            std::env::var("L400_COBOL_LIBDIR").expect("existing libcob")
        );
        println!("cargo:rustc-link-lib=dylib=cob");
    }

    // Concrete own application producer: typed RPG source -> generated native
    // body, linked with the same frontend; no loader, installation or execution.
    const SOURCE: &str = "src/service/own_services/order_adjustment.rpgle";
    println!("cargo:rerun-if-changed={SOURCE}");
    let source = std::fs::read_to_string(SOURCE).expect("own order adjustment source");
    let program = l400_rpg_frontend::sql::SqlProgram::precompile_with_records(&source)
        .expect("typed own SQL/record source");
    std::fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("order_adjustment.rs"),
        program
            .emit_rust_module()
            .expect("native own SQL/record emission"),
    )
    .unwrap();

    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_RPG_RECORD_PROGRAM_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_RPG_RECORD_PROGRAM_TESTS").is_some() {
        for name in [
            "scan",
            "adjust",
            "cursor_total",
            "cursor_apply",
            "nullable_scan",
            "nullable_write",
            "prefix_scan",
            "prefix_adjust",
            "null_key_scan",
            "null_key_adjust",
        ] {
            let base = PathBuf::from("../source_tools/tests/record_programs");
            let source = base.join(format!("{name}.rpgle"));
            let config = base.join(format!("{name}.json"));
            println!("cargo:rerun-if-changed={}", source.display());
            println!("cargo:rerun-if-changed={}", config.display());
            let c =
                l400_rpg_frontend::record_program::Config::decode(&std::fs::read(config).unwrap())
                    .unwrap();
            let b = l400_rpg_frontend::record_program::Build::compile(
                &std::fs::read_to_string(source).unwrap(),
                &c,
            )
            .unwrap();
            std::fs::write(
                PathBuf::from(std::env::var_os("OUT_DIR").unwrap())
                    .join(format!("generic-{name}.rs")),
                b.module().unwrap(),
            )
            .unwrap();
        }
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_RESOURCE_COBOL_IMAGE_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_RESOURCE_COBOL_IMAGE_TESTS").is_some() {
        let lib = std::env::var_os("L400_COBOL_LIBDIR").expect("explicit existing libcob required");
        println!(
            "cargo:rustc-link-search=native={}",
            PathBuf::from(lib).display()
        );
        println!("cargo:rustc-link-lib=cob");
    }

    // Only the explicit managed-image fixture host exports this existing typed
    // COBOL frame callback. No installed worker/command endpoint is enabled.
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_MANAGED_IMAGE_TESTS").is_some() {
        println!("cargo:rustc-link-arg=-Wl,--export-dynamic-symbol=l400_service_cobol_call_v1");
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_MANAGED_IMAGE_TESTS");
    println!("cargo:rerun-if-changed=adapters/prtf_records_v1.c");
    println!("cargo:rerun-if-changed=include/l400_prtf_records_v1.h");
    // Existing bounded record ABI is part of the runtime archive, including the
    // default non-BerkeleyDB build. This does not install or activate anything.
    cc::Build::new()
        .file("adapters/prtf_records_v1.c")
        .include("include")
        .pic(true)
        .warnings(true)
        .extra_warnings(true)
        .warnings_into_errors(true)
        .flag_if_supported("-std=c11")
        .compile("l400_prtf_records");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_C_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_C_TESTS").is_some() {
        for file in [
            "include/l400_service_v1.h",
            "src/service/activation/binder/c/fixture.c",
            "src/service/activation/binder/c/fixture_post.h",
            "src/service/activation/binder/c/fixture_read.h",
            "src/service/activation/binder/c/fixture_echo.h",
            "src/service/activation/binder/rpg/consumer.c",
            "src/service/activation/binder/rpg/rpg_post.h",
        ] {
            println!("cargo:rerun-if-changed={file}");
        }
        let mut build = cc::Build::new();
        if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_PACKAGE_TESTS").is_some() {
            build.object(reviewed_object("L400_SERVICE_PACKAGE"));
        } else {
            build.file("src/service/activation/binder/c/fixture.c");
        }
        build
            .file("src/service/activation/binder/rpg/consumer.c")
            .include("src/service/activation/binder/rpg")
            .include("include")
            .include("src/service/activation/binder/c")
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_c_fixture");
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_BORROWED_C_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_BORROWED_C_TESTS").is_some() {
        for file in [
            "include/l400_service_borrowed_v1.h",
            "src/service/activation/binder/c/borrowed/fixture.c",
            "src/service/activation/binder/c/borrowed/root.h",
            "src/service/activation/binder/c/borrowed/leaf.h",
            "src/service/activation/binder/c/borrowed/count.h",
            "src/service/activation/binder/c/borrowed/import.h",
        ] {
            println!("cargo:rerun-if-changed={file}");
        }
        cc::Build::new()
            .file("src/service/activation/binder/c/borrowed/fixture.c")
            .include("include")
            .include("src/service/activation/binder/c/borrowed")
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_borrowed_c_fixture");
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_RESOURCE_C_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_RESOURCE_C_TESTS").is_some() {
        for file in [
            "include/l400_service_resources_v1.h",
            "src/service/activation/binder/c/resources/fixture.c",
            "src/service/activation/binder/c/resources/root.h",
            "src/service/activation/binder/c/resources/step.h",
        ] {
            println!("cargo:rerun-if-changed={file}");
        }
        cc::Build::new()
            .file("src/service/activation/binder/c/resources/fixture.c")
            .include("include")
            .include("src/service/activation/binder/c/resources")
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_resource_c_fixture");
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_COBOL_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_COBOL_TESTS").is_some() {
        let fixture = PathBuf::from("src/service/activation/binder/cobol/fixture");
        println!("cargo:rerun-if-changed={}", fixture.display());
        println!("cargo:rerun-if-changed=include/l400_service_cobol_v1.h");
        let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let cobc =
            std::env::var_os("COBC").expect("explicit existing COBC required for native fixture");
        let lib =
            std::env::var_os("L400_COBOL_LIBDIR").expect("existing libcob directory required");
        let mut build = cc::Build::new();
        let packaged =
            std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_LANGUAGE_PACKAGE_TESTS").is_some();
        if packaged {
            build.object(reviewed_object("L400_SERVICE_COBOL_PACKAGE"));
        }
        for name in if packaged {
            vec!["consumer"]
        } else {
            vec!["post", "read", "consumer"]
        } {
            let source = fixture.join(format!("{name}.cob"));
            let object = out.join(format!("cobol-{name}.o"));
            let result = std::process::Command::new(&cobc)
                .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC"])
                .arg("-I")
                .arg(&fixture)
                .arg(&source)
                .arg("-o")
                .arg(&object)
                .output()
                .expect("existing GnuCOBOL compiler");
            std::fs::write(out.join(format!("cobol-{name}.stdout")), &result.stdout).unwrap();
            std::fs::write(out.join(format!("cobol-{name}.stderr")), &result.stderr).unwrap();
            assert!(
                result.status.success(),
                "GnuCOBOL {name}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            if !result.stderr.is_empty() {
                eprintln!("{}", String::from_utf8_lossy(&result.stderr));
            }
            build.object(object);
        }
        if !packaged {
            build
                .file(fixture.join("cpst.shim.c"))
                .file(fixture.join("crd.shim.c"));
        }
        build
            .include("include")
            .include("../format_bindings/include")
            .include(&fixture)
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_cobol_fixture");
        println!(
            "cargo:rustc-link-search=native={}",
            PathBuf::from(lib).display()
        );
        println!("cargo:rustc-link-lib=cob");
        for variable in ["COBC", "L400_COBOL_LIBDIR", "COB_CONFIG_DIR", "COB_CFLAGS"] {
            println!("cargo:rerun-if-env-changed={variable}");
        }
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_BORROWED_COBOL_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_BORROWED_COBOL_TESTS").is_some() {
        let fixture = PathBuf::from("src/service/activation/binder/cobol/borrowed/fixture");
        println!("cargo:rerun-if-changed={}", fixture.display());
        println!("cargo:rerun-if-changed=include/l400_service_cobol_borrowed_v1.h");
        println!("cargo:rerun-if-changed=include/l400_service_borrowed_v1.h");
        let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let cobc = std::env::var_os("COBC").expect("existing explicitly configured GnuCOBOL");
        let mut build = cc::Build::new();
        for (name, prefix) in [("root", "brun"), ("post", "bpst"), ("read", "brd")] {
            let object = out.join(format!("borrowed-cobol-{name}.o"));
            let result = std::process::Command::new(&cobc)
                .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC"])
                .arg("-I")
                .arg(&fixture)
                .arg(fixture.join(format!("{name}.cob")))
                .arg("-o")
                .arg(&object)
                .output()
                .expect("existing own GnuCOBOL fixture build");
            std::fs::write(
                out.join(format!("borrowed-cobol-{name}.stdout")),
                &result.stdout,
            )
            .unwrap();
            std::fs::write(
                out.join(format!("borrowed-cobol-{name}.stderr")),
                &result.stderr,
            )
            .unwrap();
            assert!(
                result.status.success(),
                "GnuCOBOL borrowed {name}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            build
                .object(object)
                .file(fixture.join(format!("{prefix}.shim.c")));
        }
        build
            .include("include")
            .include("../format_bindings/include")
            .include(&fixture)
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_cobol_borrowed_fixture");
    }
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_SERVICE_MIXED_TESTS");
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_MIXED_TESTS").is_some() {
        let fixture = PathBuf::from("src/service/activation/binder/mixed/fixture");
        println!("cargo:rerun-if-changed={}", fixture.display());
        let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let cobc = std::env::var_os("COBC").expect("existing explicitly configured GnuCOBOL");
        let object = out.join("mixed-cobol.o");
        let result = std::process::Command::new(&cobc)
            .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-A", "-fPIC"])
            .arg("-I")
            .arg(&fixture)
            .arg(fixture.join("root.cob"))
            .arg("-o")
            .arg(&object)
            .output()
            .expect("own mixed COBOL fixture");
        std::fs::write(out.join("mixed-cobol.stdout"), &result.stdout).unwrap();
        std::fs::write(out.join("mixed-cobol.stderr"), &result.stderr).unwrap();
        assert!(
            result.status.success(),
            "GnuCOBOL mixed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        cc::Build::new()
            .object(object)
            .file(fixture.join("mcob.shim.c"))
            .file(fixture.join("leaf.c"))
            .include("include")
            .include("../format_bindings/include")
            .include(&fixture)
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_mixed_fixture");
    }
    if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_LANGUAGE_PACKAGE_TESTS").is_some() {
        let object = reviewed_object("L400_SERVICE_RPG_PACKAGE");
        cc::Build::new()
            .object(object)
            .compile("l400_service_rpg_package_fixture");
        println!("cargo:rerun-if-env-changed=L400_SERVICE_RPG_NATIVE_PREFIX");
        let prefix =
            std::env::var("L400_SERVICE_RPG_NATIVE_PREFIX").expect("reviewed RPG fixture prefix");
        assert!(
            prefix.starts_with("l400_rpg_")
                && prefix.len() == 49
                && prefix
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        );
        let generated = format!(
            r#"
use l400_rpg_frontend::{{Diagnostic, ExecutionLimits, native::service::{{ErasedService, NativeService, Signature, Transfer}}}};
unsafe extern "Rust" {{
    #[link_name = "{prefix}_create"] fn linked_create() -> Result<ErasedService, Diagnostic>;
    #[link_name = "{prefix}_signatures"] fn linked_signatures() -> Vec<Signature>;
}}
pub struct Linked(ErasedService);
impl NativeService for Linked {{
    fn create() -> Result<Self, Diagnostic> {{
        // SAFETY: exact own object statically linked using this same Rust frontend crate.
        unsafe {{ linked_create().map(Self) }}
    }}
    fn signatures() -> Vec<Signature> {{
        // SAFETY: exact reviewed fixture symbol, no runtime symbol resolution.
        unsafe {{ linked_signatures() }}
    }}
    fn invoke(&mut self, expected: &Signature, inputs: &[&str], limits: ExecutionLimits) -> Result<Transfer, Diagnostic> {{ self.0.invoke(expected, inputs, limits) }}
}}
"#
        );
        let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(out.join("service_rpg_package_fixture.rs"), generated).unwrap();
    }
    let has_berkeleydb = std::env::var_os("CARGO_FEATURE_BERKELEYDB").is_some();
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_BERKELEYDB");
    println!("cargo:rerun-if-changed=src/bdb_shim.c");

    if !has_berkeleydb {
        return;
    }

    // Keep the optional BDB ABI self-contained. Mixing the old headers and
    // a host library can change both the layout of DB and return codes.
    println!("cargo:rerun-if-env-changed=L400_BDB_ROOT");
    println!("cargo:rerun-if-changed=berkeleydb.version");
    let version = include_str!("berkeleydb.version").trim();
    let mut parts = version.split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        panic!("Expected the Berkeley DB major.minor.patch release");
    };
    assert!(
        [major, minor, patch]
            .iter()
            .all(|v| v.parse::<u32>().is_ok())
    );
    let root = std::env::var_os("L400_BDB_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join(format!("target/berkeleydb-{version}"))
        });
    assert!(root.is_absolute(), "Use an absolute L400_BDB_ROOT");
    let archive = format!("db-{major}.{minor}");
    let header = root.join("include/db.h");
    let library = root.join(format!("lib/lib{archive}.a"));
    for path in [&header, &library] {
        assert!(
            path.is_file() && !path.is_symlink(),
            "Expected Berkeley DB {version} at {}. Run scripts/build/berkeleydb_sdk.py and set L400_BDB_ROOT",
            path.display(),
        );
        println!("cargo:rerun-if-changed={}", path.display());
    }

    cc::Build::new()
        .file("src/bdb_shim.c")
        .include(root.join("include"))
        .define("L400_DB_MAJOR", major)
        .define("L400_DB_MINOR", minor)
        .define("L400_DB_PATCH", patch)
        .warnings_into_errors(true)
        .compile("l400_bdb_shim");
    println!(
        "cargo:rustc-link-search=native={}",
        root.join("lib").display()
    );
    println!("cargo:rustc-link-lib=static={archive}");
}

// Test build only: explicitly supplied own compiler output, never catalog code.
fn reviewed_object(prefix: &str) -> PathBuf {
    use std::{io::Read, os::unix::fs::MetadataExt};
    println!("cargo:rerun-if-env-changed={prefix}_OBJECT");
    println!("cargo:rerun-if-env-changed={prefix}_MODULE_SHA256");
    let object = PathBuf::from(
        std::env::var_os(format!("{prefix}_OBJECT"))
            .expect("prepare the explicit project fixture first"),
    );
    let expected =
        std::env::var(format!("{prefix}_MODULE_SHA256")).expect("reviewed module digest required");
    let m = object.symlink_metadata().unwrap();
    assert!(
        object.is_absolute()
            && m.is_file()
            && m.nlink() == 1
            && m.mode() & 0o6000 == 0
            && m.len() <= 16 * 1024 * 1024
    );
    let mut header = [0u8; 64];
    std::fs::File::open(&object)
        .unwrap()
        .read_exact(&mut header)
        .unwrap();
    assert_eq!(&header[..7], b"\x7fELF\x02\x01\x01");
    assert_eq!(u16::from_le_bytes([header[16], header[17]]), 1);
    let actual = std::process::Command::new("sha256sum")
        .arg("--")
        .arg(&object)
        .output()
        .unwrap();
    assert!(actual.status.success());
    let sum = String::from_utf8(actual.stdout).unwrap();
    assert_eq!(sum.split_whitespace().next(), Some(expected.as_str()));
    assert!(expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()));
    println!("cargo:rerun-if-changed={}", object.display());
    println!("cargo:rustc-env={prefix}_LINKED_SHA256={expected}");
    object
}
