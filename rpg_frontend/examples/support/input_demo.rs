use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::{PageSize, ReportPlan, Values};
use l400_rpg_frontend::{
    io::{InputFile, IoProgram},
    sql::HostFrame,
};
use std::collections::BTreeMap;
pub const SOURCE: &str = include_str!("../record_input.rpgle");
pub const DDS: &str = include_str!("../record_input.dds");
pub fn layout() -> RecordBinding {
    RecordBinding::compile(Kind::Printer, DDS, "LINE").unwrap()
}
pub fn row(dept: &str, id: &str, amount: &str) -> Vec<u8> {
    layout()
        .encode(&Values::from([
            ("DEPT".into(), dept.into()),
            ("ID".into(), id.into()),
            ("AMOUNT".into(), amount.into()),
        ]))
        .unwrap()
}
pub fn data() -> Vec<Vec<u8>> {
    vec![
        row("A", "2", "1.25"),
        row("B", "1", "10.00"),
        row("A", "1", "2.50"),
        row("A", "2", "3.75"),
    ]
}
pub struct ResultData {
    pub frame: HostFrame,
    pub pages: usize,
    pub text: String,
}
pub fn run(source: Option<&str>) -> Result<ResultData, Box<dyn std::error::Error>> {
    let program = IoProgram::compile(source.unwrap_or(SOURCE))?;
    let file = program.bind_file("Orders", "Row", &layout(), &["DEPT", "ID"])?;
    let input = InputFile::from_records(&file, &data())?;
    let mut session = program.bind_inputs(vec![input])?;
    let mut frame = program.host_frame(&BTreeMap::new())?;
    session.execute(&mut frame)?;
    let binding = RecordBinding::compile(Kind::Printer, DDS, "SUMMARY")?;
    let adapter = program.bind_record("Summary", &binding)?;
    let output = binding.decode(&frame.encode_record(&adapter)?)?;
    let report = l400_prtf::render(
        &l400_prtf::parse(DDS)?,
        &ReportPlan {
            size: PageSize::new(4, 80)?,
            header: None,
            detail: "SUMMARY".into(),
            total: None,
            sums: vec![],
        },
        &Values::new(),
        &[output],
    )?;
    Ok(ResultData {
        frame,
        pages: report.pages.len(),
        text: report
            .pages
            .iter()
            .flat_map(|p| p.lines.iter())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n"),
    })
}
