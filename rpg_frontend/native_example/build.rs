use l400_rpg_frontend::Program;
use std::{env, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("Missing manifest directory")?);
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or("Missing output directory")?);
    for (name, source) in [
        ("records", root.join("../examples/line_amount.rpgle")),
        ("arithmetic", root.join("fixtures/arithmetic.rpgle")),
        ("conditions", root.join("fixtures/conditions.rpgle")),
        ("overflow", root.join("fixtures/overflow.rpgle")),
        (
            "precision_error",
            root.join("fixtures/precision_error.rpgle"),
        ),
        (
            "arithmetic_error",
            root.join("fixtures/arithmetic_error.rpgle"),
        ),
        ("text_error", root.join("fixtures/text_error.rpgle")),
        ("empty", root.join("fixtures/empty.rpgle")),
    ] {
        println!("cargo:rerun-if-changed={}", source.display());
        let program = Program::compile(&fs::read_to_string(source)?)?;
        fs::write(
            output.join(format!("{name}.rs")),
            program.emit_rust_module()?,
        )?;
    }
    Ok(())
}
