#[path = "support/input_demo.rs"]
mod demo;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let source = if args.is_empty() {
        None
    } else if args == ["--mutate"] {
        Some(include_str!("record_mutations.rpgle"))
    } else {
        return Err("Usage: input_records [--mutate]".into());
    };
    let r = demo::run(source)?;
    println!(
        "In-process synthetic input: {} equal-key rows, subtotal {}, {} scanned rows, grand {}, {} PRTF page(s)",
        r.frame.text("Summary.ROWS")?,
        r.frame.text("Summary.SUBTOTAL")?,
        r.frame.text("Summary.ALLROWS")?,
        r.frame.text("Summary.GRAND")?,
        r.pages
    );
    println!("{}", r.text);
    Ok(())
}
