use l400_format_bindings::RecordBinding;
use l400_format_file::{CompiledFile, FileName, Kind};
use l400_prtf::{PageSize, ReportPlan, SumBinding, Values};
use l400_rpg_frontend::Program;
use l400_rpg_frontend::{Diagnostic, Execution, RecordAdapter};

pub const SOURCE: &str = include_str!("../line_amount.rpgle");
pub fn files() -> Result<(CompiledFile, CompiledFile), Box<dyn std::error::Error>> {
    Ok((
        CompiledFile::compile(
            FileName::new("ORDAPP", "ORDDSP")?,
            Kind::Display,
            include_str!("../../../examples/order_entry_memory/display.dds"),
        )?,
        CompiledFile::compile(
            FileName::new("ORDAPP", "ORDPRT")?,
            Kind::Printer,
            include_str!("../../../examples/order_entry_memory/report.dds"),
        )?,
    ))
}
pub fn row(id: &str, price: &str, qty: &str) -> Values {
    Values::from([
        ("ID".into(), id.into()),
        ("NAME".into(), "Same  ".into()),
        ("PRICE".into(), price.into()),
        ("QTY".into(), qty.into()),
        ("ACTIVE".into(), "Y".into()),
    ])
}
pub struct Summary {
    pub qty: String,
    pub net: String,
    pub screen_pages: usize,
    pub report_pages: usize,
    pub rejected: bool,
    pub names: Vec<String>,
}
pub fn run() -> Result<Summary, Box<dyn std::error::Error>> {
    let program = Program::compile(SOURCE)?;
    run_with(
        |name, binding| program.bind_record(name, binding),
        |records| program.execute_records(records),
    )
}
pub fn run_with(
    bind: impl Fn(&str, &RecordBinding) -> Result<RecordAdapter, Diagnostic>,
    execute: impl Fn(&[(&RecordAdapter, &[u8])]) -> Result<Execution, Diagnostic>,
) -> Result<Summary, Box<dyn std::error::Error>> {
    let (display, printer) = files()?;
    let item = bind("Item", &display.records()["ITEM"])?;
    let detail = bind("Detail", &printer.records()["DETAIL"])?;
    let bad = item.binding().encode(&row("BAD", "0.10", "-1"))?;
    let rejected = execute(&[(&item, &bad)])?.indicator("Rejected")?;
    let mut rows = vec![];
    let mut details = vec![];
    let mut names = vec![];
    for (id, price, qty) in [("A1", "0.10", "1"), ("A2", "999999.99", "9999999998")] {
        let bytes = item.binding().encode(&row(id, price, qty))?;
        let result = execute(&[(&item, &bytes)])?;
        let changed = item.binding().decode(&result.encode_record(&item)?)?;
        let output = detail.binding().decode(&result.encode_record(&detail)?)?;
        names.push(output["NAME"].clone());
        rows.push(l400_dspf::Record {
            id: id.into(),
            values: changed,
        });
        details.push(output);
    }
    let mut session = l400_dspf::Session::new(
        display.display().unwrap(),
        l400_dspf::DisplayPlan {
            size: l400_dspf::ScreenSize::new(27, 132)?,
            format: "BROWSE".into(),
            subfile: Some(l400_dspf::SubfilePlan {
                format: "ITEM".into(),
                first_line: 6,
                page_size: 1,
                capacity: 2,
            }),
        },
        Values::from([
            ("NAME".into(), "Same".into()),
            ("COUNT".into(), "2 RPG records".into()),
        ]),
        rows,
    )?;
    session.event(l400_dspf::Event::PageDown)?;
    let screen_pages = session.render().pages;
    let plan = ReportPlan {
        size: PageSize::new(4, 132)?,
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
            SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
        ],
    };
    let report = l400_prtf::render(
        printer.printer().unwrap(),
        &plan,
        &Values::from([("QUERY".into(), "Same".into())]),
        &details,
    )?;
    Ok(Summary {
        qty: report.totals["QTYSUM"].clone(),
        net: report.totals["NETSUM"].clone(),
        screen_pages,
        report_pages: report.pages.len(),
        rejected,
        names,
    })
}
