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
    println!("cargo:rustc-link-arg={}", output.display());
}
