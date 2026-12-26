#[path = "support/record_demo.rs"]
mod demo;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let result = demo::run()?;
    println!(
        "RPG-FREE1: negative quantity rejected={}, {} fixed CHAR(64) names",
        result.rejected,
        result.names.len()
    );
    println!(
        "Actual DSPF/PRTF: {} screen pages, {} report pages; QTY={} NET={}",
        result.screen_pages, result.report_pages, result.qty, result.net
    );
    println!(
        "Source compiled and evaluated in process; no native RPG/installed CALL or SQL execution"
    );
    Ok(())
}
