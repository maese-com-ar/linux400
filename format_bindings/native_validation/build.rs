use l400_format_bindings::{RecordBinding, ResponseBinding, ValidationBinding};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
fn copy(
    out: &Path,
    prefix: &str,
    binding: &RecordBinding,
) -> Result<(), Box<dyn std::error::Error>> {
    let c = binding.cobol_bindings(prefix)?;
    for (suffix, source) in [
        ("record", c.record),
        ("storage", c.storage),
        ("procedures", c.procedures),
    ] {
        fs::write(
            out.join(format!("{}_{}.cpy", prefix.to_ascii_lowercase(), suffix)),
            source,
        )?;
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("manifest")?);
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("out")?);
    for file in [
        "../tests/response_native/display.dds",
        "../src/response/validation.dds",
        "../include/l400_dspf_validation_v1.h",
        "../../rpg_frontend/examples/dds_validation.rpgle",
        "fixtures/validator.c",
        "fixtures/validator.cob",
    ] {
        println!("cargo:rerun-if-changed={}", root.join(file).display());
    }
    let source = fs::read_to_string(root.join("../tests/response_native/display.dds"))?;
    let response = ResponseBinding::compile(&source, "FORM", Some(("ROW", 4)))?;
    let validation = ValidationBinding::new(&response);
    fs::write(out.join("response.h"), response.c_header("input")?)?;
    fs::write(
        out.join("verdict.h"),
        validation.verdict().c_header("verdict")?,
    )?;
    copy(&out, "VERD", validation.verdict())?;
    copy(&out, "MAIN", response.main())?;
    copy(&out, "ROW", response.row().ok_or("row")?)?;
    let c = response.cobol_bindings("RESP")?;
    for (suffix, source) in [
        ("record", c.record),
        ("storage", c.storage),
        ("procedures", c.procedures),
    ] {
        fs::write(out.join(format!("response_{suffix}.cpy")), source)?;
    }
    let program = l400_rpg_frontend::Program::compile(&fs::read_to_string(
        root.join("../../rpg_frontend/examples/dds_validation.rpgle"),
    )?)?;
    fs::write(out.join("validation.rs"), program.emit_rust_module()?)?;
    let validation_source =
        fs::read_to_string(root.join("../../rpg_frontend/examples/dds_validation.rpgle"))?;
    for (name, source) in [
        (
            "bad_target",
            validation_source
                .replace("Verdict.FIELD='QTY';", "Verdict.FIELD='CODE';")
                .replace("Verdict.FIELDLEN=3;", "Verdict.FIELDLEN=4;"),
        ),
        (
            "program_error",
            validation_source
                + "\nif Reply.ROWINDEX=2; Main.AMOUNT=9999999999999999.99+1; endif;\n",
        ),
    ] {
        fs::write(
            out.join(format!("{name}.rs")),
            l400_rpg_frontend::Program::compile(&source)?.emit_rust_module()?,
        )?;
    }
    for key in [
        "CC",
        "AR",
        "L400_COBOL_COMPILER",
        "L400_COBOL_LIBDIR",
        "COB_CFLAGS",
        "COB_CONFIG_DIR",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let c = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-c"])
        .arg(root.join("fixtures/validator.c"))
        .arg("-I")
        .arg(&out)
        .arg("-I")
        .arg(root.join("../include"))
        .arg("-o")
        .arg(out.join("validator-c.o"))
        .status()?;
    if !c.success() {
        return Err("C validator compilation failed".into());
    }
    let cob = Command::new(env::var_os("L400_COBOL_COMPILER").unwrap_or_else(|| "cobc".into()))
        .args(["-free", "-Wall", "-Wextra", "-Werror", "-c", "-I"])
        .arg(&out)
        .arg(root.join("fixtures/validator.cob"))
        .arg("-o")
        .arg(out.join("validator-cob.o"))
        .status()?;
    if !cob.success() {
        return Err("GnuCOBOL validator compilation failed".into());
    }
    let ar = Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()))
        .arg("crs")
        .arg(out.join("libvalidation_fixture.a"))
        .arg(out.join("validator-c.o"))
        .arg(out.join("validator-cob.o"))
        .status()?;
    if !ar.success() {
        return Err("fixture archive failed".into());
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=validation_fixture");
    if let Some(dir) = env::var_os("L400_COBOL_LIBDIR") {
        println!(
            "cargo:rustc-link-search=native={}",
            PathBuf::from(dir).display()
        );
    }
    println!("cargo:rustc-link-lib=cob");
    Ok(())
}
