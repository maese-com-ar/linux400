use l400_format_file::{Catalog, CompiledFile, FileName, Kind};
use l400_rpg_frontend::{
    record_build::{Binding, RecordBuild},
    response_build::ResponseBuild,
};
pub const SOURCE: &str = include_str!("../dds_response.rpgle");
pub const DISPLAY: &str =
    include_str!("../../../format_bindings/tests/response_native/display.dds");
pub const OUTPUT: &str = include_str!("../response_output.dds");
pub fn files(display: &str) -> Result<(CompiledFile, CompiledFile), Box<dyn std::error::Error>> {
    Ok((
        CompiledFile::compile(FileName::new("DEMO", "DISPLAY")?, Kind::Display, display)?,
        CompiledFile::compile(FileName::new("DEMO", "REPORT")?, Kind::Printer, OUTPUT)?,
    ))
}
pub fn build(
    source: &str,
    display: &str,
) -> Result<(ResponseBuild, Catalog), Box<dyn std::error::Error>> {
    let (d, p) = files(display)?;
    let input = Binding {
        structure: "Main".into(),
        reference: d.reference("FORM")?,
    };
    let output = Binding {
        structure: "Result".into(),
        reference: p.reference("RESULT")?,
    };
    let row = Binding {
        structure: "Line".into(),
        reference: d.reference("ROW")?,
    };
    let c = Catalog::new([d, p])?;
    let base = RecordBuild::compile(FileName::new("DEMO", "HANDLE")?, source, input, output, &c)?;
    Ok((
        ResponseBuild::compile(base, "Reply", Some((row, 4)), &c)?,
        c,
    ))
}
