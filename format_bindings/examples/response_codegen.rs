//! Prepare generated bindings in a new private native-test directory. No runtime.
#[path = "../tests/response_native/model.rs"]
mod model;
use std::path::PathBuf;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 1 {
        return Err("Usage: response_codegen NEW_FIXTURE_DIRECTORY".into());
    }
    let path = PathBuf::from(&args[0]);
    std::fs::create_dir(&path)?;
    let b = model::binding();
    std::fs::write(path.join("response.h"), b.c_header("demo_response")?)?;
    for (name, copy) in [
        ("response", b.cobol_bindings("RESP")?),
        ("main", b.main().cobol_bindings("MAIN")?),
        ("row", b.row().unwrap().cobol_bindings("ROW")?),
    ] {
        for (part, text) in [
            ("record", copy.record),
            ("storage", copy.storage),
            ("procedures", copy.procedures),
        ] {
            std::fs::write(path.join(format!("{name}_{part}.cpy")), text)?;
        }
    }
    // Used by test producer and codec tests; not another response implementation.
    assert_eq!(
        b.decode(&b.encode(&model::reply(0).unwrap())?)?,
        model::reply(0).unwrap()
    );
    println!(
        "generated C/COBOL response bindings: capacity={}, main={}, row={}",
        b.max_bytes(),
        b.main().record_len(),
        b.row().unwrap().record_len()
    );
    Ok(())
}
