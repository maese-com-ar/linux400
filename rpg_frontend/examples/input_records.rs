#[path = "support/input_demo.rs"]
mod demo;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let r = demo::run()?;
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
