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
        ] {
            println!("cargo:rerun-if-changed={file}");
        }
        cc::Build::new()
            .file("src/service/activation/binder/c/fixture.c")
            .include("include")
            .include("src/service/activation/binder/c")
            .pic(true)
            .warnings(true)
            .extra_warnings(true)
            .warnings_into_errors(true)
            .flag_if_supported("-std=c11")
            .compile("l400_service_c_fixture");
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
