//! Independent native COBOL -> generated C record adapter -> native RPG fixture.
use l400_format_bindings::{Kind, RecordBinding};
use l400_format_file::{Catalog, CompiledFile, FileName};
use l400_prtf::{PageSize, ReportPlan, SumBinding, Values};
use l400_rpg_frontend::{
    Program,
    record_build::{Binding, RecordBuild},
};
use std::{fs, path::Path};
const SOURCE: &str = include_str!("../../examples/line_amount.rpgle");
const DISPLAY: &str = include_str!("../../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../../examples/order_entry_memory/report.dds");
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn bindings() -> Result<(RecordBinding, RecordBinding)> {
    Ok((
        RecordBinding::compile(Kind::Display, DISPLAY, "ITEM")?,
        RecordBinding::compile(Kind::Printer, PRINTER, "DETAIL")?,
    ))
}
fn prepare(dir: &Path) -> Result<()> {
    let (i, o) = bindings()?;
    let display =
        CompiledFile::compile(FileName::new("ORDAPP", "ORDDSP")?, Kind::Display, DISPLAY)?;
    let printer =
        CompiledFile::compile(FileName::new("ORDAPP", "ORDPRT")?, Kind::Printer, PRINTER)?;
    let input = Binding {
        structure: "Item".into(),
        reference: display.reference("ITEM")?,
    };
    let output = Binding {
        structure: "Detail".into(),
        reference: printer.reference("DETAIL")?,
    };
    let display_bytes = display.manifest();
    let printer_bytes = printer.manifest();
    let catalog = Catalog::new([display, printer])?;
    let captured = RecordBuild::compile(
        FileName::new("ORDAPP", "ORDLINE")?,
        SOURCE,
        input,
        output,
        &catalog,
    )?
    .manifest();
    let loaded = RecordBuild::from_manifest(&captured, &catalog)?;
    fs::create_dir(dir)?; // A previous fixture is never overwritten.
    fs::write(dir.join("ordline.rpg-record-build"), captured)?;
    fs::write(dir.join("orddsp.format-file"), display_bytes)?;
    fs::write(dir.join("ordprt.format-file"), printer_bytes)?;
    fs::write(dir.join("ordline_records.h"), loaded.header("ordline")?)?;
    for (stem, prefix, binding) in [("item", "ORD-ITEM", &i), ("detail", "ORD-DETAIL", &o)] {
        let copy = binding.cobol_bindings(prefix)?;
        for (part, source) in [
            ("record", copy.record),
            ("storage", copy.storage),
            ("procedures", copy.procedures),
        ] {
            fs::write(dir.join(format!("{stem}_{part}.cpy")), source)?;
        }
    }
    for (n, price, qty) in [(1, "0.10", "1"), (2, "999999.99", "9999999998")] {
        let row = Values::from([
            ("ID".into(), format!("A{n}")),
            ("NAME".into(), "Same  ".into()),
            ("PRICE".into(), price.into()),
            ("QTY".into(), qty.into()),
            ("ACTIVE".into(), "Y".into()),
        ]);
        fs::write(dir.join(format!("input{n}.bin")), i.encode(&row)?)?;
    }
    println!("PASS prepared generated record adapter, COBOL COPY and two typed records");
    Ok(())
}
fn check(dir: &Path) -> Result<()> {
    let p = Program::compile(SOURCE)?;
    let (i, o) = bindings()?;
    let ai = p.bind_record("Item", &i)?;
    let ao = p.bind_record("Detail", &o)?;
    let mut details = vec![];
    let mut rows = vec![];
    for n in 1..=2 {
        let input = fs::read(dir.join(format!("input{n}.bin")))?;
        let output = fs::read(dir.join(format!("output{n}.bin")))?;
        let expected = p.execute_records(&[(&ai, &input)])?.encode_record(&ao)?;
        assert_eq!(
            output, expected,
            "record{n} native COBOL/RPG differs from interpreter"
        );
        let detail = o.decode(&output)?;
        let mut item = i.decode(&input)?;
        for field in ["ID", "NAME", "PRICE", "QTY"] {
            item.insert(field.into(), detail[field].clone());
        }
        rows.push(l400_dspf::Record {
            id: detail["ID"].trim_end_matches(' ').to_string(),
            values: item,
        });
        details.push(detail);
    }
    let display_model = l400_dspf::parse(DISPLAY)?;
    let mut display = l400_dspf::Session::new(
        &display_model,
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
            ("COUNT".into(), "2 COBOL/RPG records".into()),
        ]),
        rows,
    )?;
    display.event(l400_dspf::Event::PageDown)?;
    assert_eq!(display.render().pages, 2);
    let report = l400_prtf::render(
        &l400_prtf::parse(PRINTER)?,
        &ReportPlan {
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
        },
        &Values::from([("QUERY".into(), "Same".into())]),
        &details,
    )?;
    assert_eq!(report.totals["QTYSUM"], "10000000001");
    assert_eq!(report.totals["NETSUM"], "9999999899000000.21");
    assert_eq!(report.pages.len(), 2);
    println!(
        "PASS real COBOL -> generated adapter -> native RPG; full record byte parity; 2 DSPF/PRTF pages QTY=10000000001 NET=9999999899000000.21"
    );
    Ok(())
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode, dir] if mode == "prepare" => prepare(Path::new(dir)),
        [mode, dir] if mode == "check" => check(Path::new(dir)),
        _ => Err("Usage: cobol_records prepare|check FRESH_FIXTURE_DIRECTORY".into()),
    }
}
