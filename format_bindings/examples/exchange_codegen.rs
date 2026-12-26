//! Emit the existing SDK header for the new exchange consumer fixture.
use l400_format_bindings::ResponseBinding;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 1 {
        return Err("Usage: exchange_codegen NEW_DIRECTORY".into());
    }
    let dir = std::path::Path::new(&args[0]);
    std::fs::create_dir(dir)?;
    let b = ResponseBinding::compile(
        include_str!("../tests/response_native/display.dds"),
        "FORM",
        None,
    )?;
    std::fs::write(dir.join("exchange.h"), b.c_header("ex")?)?;
    println!(
        "existing SDK header; record={} response_capacity={}",
        b.main().record_len(),
        b.max_bytes()
    );
    Ok(())
}
