// Statically compiled procedure fixture. This exact source is the associated
// payload; it is not RPG/COBOL/ELF, nor a digest attestation of arbitrary code.
#[derive(Debug)]
struct Counter {
    count: i16,
    total: i128,
}
fn create() -> Result<Counter, String> {
    Ok(Counter {
        count: 0,
        total: 900719925474099203,
    })
}
fn post(state: &mut Counter, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    let decimal = l400_prtf::DecimalType::new(31, 2).map_err(|e| e.to_string())?;
    let delta = decimal.decode(args.get(0)?).map_err(|e| e.to_string())?;
    let note = args.get(1)?.to_ascii_uppercase();
    let total = state
        .total
        .checked_add(delta)
        .ok_or("Provider decimal overflow")?;
    let count = state
        .count
        .checked_add(1)
        .ok_or("Provider count overflow")?;
    let result = decimal.encode(total).map_err(|e| e.to_string())?;
    state.total = total;
    state.count = count;
    args.set(1, note)?;
    args.set(2, count.to_string())?;
    Ok(Some(result))
}
fn read(state: &mut Counter, _: &mut Arguments<'_>) -> Result<Option<String>, String> {
    l400_prtf::DecimalType::new(31, 2)
        .and_then(|d| d.encode(state.total))
        .map(Some)
        .map_err(|e| e.to_string())
}
