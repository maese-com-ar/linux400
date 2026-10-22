fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run = l400_ordapp_memory::demonstrate()?;
    println!(
        "Busqueda: pagina {}/{}; {}",
        run.search.page,
        run.search.pages,
        run.search.lines[3].trim()
    );
    println!(
        "Validacion: {}; formulario abierto={}",
        run.rejected.errors[0].message, !run.rejected.closed
    );
    println!(
        "Edicion: pagina {}/{}; seleccionado {}",
        run.edited.page,
        run.edited.pages,
        run.edited.selected_id.as_deref().unwrap_or("-")
    );
    for line in &run.edited.lines {
        println!("{line}");
    }
    print!("{}", run.selection.report.text());
    println!(
        "Resultado: {} lineas; cantidad {}; neto {}; {} paginas PRTF",
        run.selection.lines.len(),
        run.selection.report.totals["QTYSUM"],
        run.selection.report.totals["NETSUM"],
        run.selection.report.pages.len()
    );
    Ok(())
}
