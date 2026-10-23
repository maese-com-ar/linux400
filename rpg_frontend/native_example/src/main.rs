#[path = "../../examples/support/record_demo.rs"]
mod demo;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = l400_rpg_native_example::records::program()?;
    let result = demo::run_with(
        |name, binding| program.bind_record(name, binding),
        |records| program.execute_records(records),
    )?;
    println!(
        "Native RPG via generated Rust: {} screen pages, {} report pages; QTY={} NET={}",
        result.screen_pages, result.report_pages, result.qty, result.net
    );
    println!(
        "Negative quantity rejected={}; fixed CHAR(64) names={}",
        result.rejected,
        result.names.iter().all(|s| s.len() == 64)
    );
    // The ordinary in-process evaluator is an independent oracle for this fixture.
    let interpreted = demo::run()?;
    assert_eq!((result.qty, result.net), (interpreted.qty, interpreted.net));
    println!("Native/interpreted totals agree; no installed CALL, SQL, terminal or spool.");
    Ok(())
}
