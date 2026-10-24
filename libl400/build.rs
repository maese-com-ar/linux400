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
        let mut build = cc::Build::new();
        if std::env::var_os("CARGO_FEATURE_NATIVE_SERVICE_PACKAGE_TESTS").is_some() {
            use std::{io::Read, os::unix::fs::MetadataExt};
            println!("cargo:rerun-if-env-changed=L400_SERVICE_PACKAGE_OBJECT");
            println!("cargo:rerun-if-env-changed=L400_SERVICE_PACKAGE_MODULE_SHA256");
            let object = PathBuf::from(
                std::env::var_os("L400_SERVICE_PACKAGE_OBJECT")
                    .expect("prepare the explicit c400c project fixture first"),
            );
            let expected = std::env::var("L400_SERVICE_PACKAGE_MODULE_SHA256")
                .expect("reviewed c400c module digest required");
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
            println!("cargo:rustc-env=L400_SERVICE_PACKAGE_LINKED_SHA256={expected}");
            build.object(object);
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
