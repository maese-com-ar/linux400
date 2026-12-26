use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/access.c");
    println!("cargo:rerun-if-env-changed=L400_BPF_CLANG");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("bpf") {
        return;
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR")).join("access.bc");
    let compiler = env::var_os("L400_BPF_CLANG").unwrap_or_else(|| "clang-23".into());
    let status = Command::new(compiler)
        .args([
            "-target",
            "bpfel",
            "-mcpu=v3",
            "-O2",
            "-g",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-emit-llvm",
            "-c",
            "src/access.c",
            "-o",
        ])
        .arg(&output)
        .status()
        .expect("Clang with the BPF target is required; set L400_BPF_CLANG");
    assert!(status.success(), "CO-RE accessor compilation failed");
    // Cargo concatenates rustflags from all ancestor checkouts, including
    // the host project of a frozen media build. Emit singleton link options
    // here, only for this program, and recognize an older enclosing checkout.
    let inherited = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    for option in [
        "--btf",
        "--export=bpf_get_file_xattr",
        "--export=bpf_get_dentry_xattr",
    ] {
        let flag = format!("link-arg={option}");
        if !inherited
            .split('\x1f')
            .any(|arg| arg.strip_prefix("-C").unwrap_or(arg) == flag)
        {
            println!("cargo:rustc-link-arg={option}");
        }
    }
    println!("cargo:rustc-link-arg={}", output.display());
}
