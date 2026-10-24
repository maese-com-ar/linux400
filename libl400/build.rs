use std::path::PathBuf;

fn main() {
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
        cc::Build::new()
            .file("src/service/activation/binder/c/fixture.c")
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
        for name in ["post", "read", "consumer"] {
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
        build
            .file(fixture.join("cpst.shim.c"))
            .file(fixture.join("crd.shim.c"))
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
    let has_berkeleydb = std::env::var_os("CARGO_FEATURE_BERKELEYDB").is_some();
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_BERKELEYDB");
    println!("cargo:rerun-if-changed=src/bdb_shim.c");

    if !has_berkeleydb {
        return;
    }

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let local_db_include = manifest_dir
        .parent()
        .unwrap()
        .join("scratch/libdb/extracted53/usr/include");

    let mut build = cc::Build::new();
    build.file("src/bdb_shim.c");
    if local_db_include.exists() {
        build.include(local_db_include);
    } else {
        build.include("/usr/include");
    }
    build.compile("l400_bdb_shim");

    println!("cargo:rustc-link-lib=db-5.3");
}
