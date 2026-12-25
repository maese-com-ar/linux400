use l400_format_file::{Catalog, CompiledFile, ErrorCode, FileName, Kind};

const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let display =
        CompiledFile::compile(FileName::new("ORDAPP", "ORDDSP")?, Kind::Display, DISPLAY)?;
    let printer =
        CompiledFile::compile(FileName::new("ORDAPP", "ORDPRT")?, Kind::Printer, PRINTER)?;
    let references = [
        display.reference("ITEM")?,
        printer.reference("DETAIL")?,
        printer.reference("TOTAL")?,
    ];
    let display_manifest = display.manifest();
    let printer_manifest = printer.manifest();
    let loaded_display = CompiledFile::from_manifest(&display_manifest)?;
    let loaded_printer = CompiledFile::from_manifest(&printer_manifest)?;
    let catalog = Catalog::new([loaded_display.clone(), loaded_printer])?;
    for (reference, resolved) in references.iter().zip(catalog.preflight(&references)?) {
        println!(
            "{}/{} {}: {} fields, {} record bytes",
            resolved.file.file(),
            reference.format(),
            resolved.file.attribute(),
            resolved.record.fields().len(),
            resolved.record.record_len()
        );
    }
    let incomplete = Catalog::new([loaded_display])?;
    let error = incomplete.preflight(&references).unwrap_err();
    assert_eq!(error.code, ErrorCode::MissingFile);
    assert_eq!(error.reference, Some(1));
    println!("Expected incomplete-catalog rejection: {error}");
    println!("PASS: 2 manifest roundtrips, 3 resolved references; no service connection");
    Ok(())
}
