//! Prepare/check a native compiler fixture. No service, job, history or terminal.
use l400_format_file::{Catalog, CompiledFile, FileName, Kind};
use l400_prtf::{PageSize, ReportPlan, SumBinding, Values};
use std::{fs, path::Path};
const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");
const EMPTY: &str = "     A          R EMPTY\n     A                                  1  1'Hello'";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn definitions() -> Result<[CompiledFile; 3]> {
    Ok([
        CompiledFile::compile(FileName::new("ORDAPP", "ORDDSP")?, Kind::Display, DISPLAY)?,
        CompiledFile::compile(FileName::new("ORDAPP", "ORDPRT")?, Kind::Printer, PRINTER)?,
        CompiledFile::compile(FileName::new("ORDAPP", "EMPTY")?, Kind::Printer, EMPTY)?,
    ])
}
fn prepare(dir: &Path) -> Result<()> {
    let [d, p, e] = definitions()?;
    fs::create_dir(dir)?; // Never replace an existing fixture directory.
    let names = l400_format_file::RecordBinding::compile(
        Kind::Printer,
        include_str!("../tests/cobol/names.dds"),
        "NAMES",
    )?
    .cobol_bindings("ABCDEFGHIJKLMNOPQRST")?;
    fs::write(dir.join("names_record.cpy"), names.record)?;
    fs::write(dir.join("names_storage.cpy"), names.storage)?;
    fs::write(dir.join("names_procedures.cpy"), names.procedures)?;
    for (file, format, stem, prefix) in [
        (&d, "ITEM", "item", "ORD-ITEM"),
        (&p, "DETAIL", "detail", "ORD-DETAIL"),
        (&e, "EMPTY", "empty", "ORD-EMPTY"),
    ] {
        let binding = &file.records()[format];
        let copy = binding.cobol_bindings(prefix)?;
        fs::write(dir.join(format!("{stem}_record.cpy")), copy.record)?;
        fs::write(dir.join(format!("{stem}_storage.cpy")), copy.storage)?;
        fs::write(dir.join(format!("{stem}_procedures.cpy")), copy.procedures)?;
        fs::write(
            dir.join(format!("ord_{stem}.h")),
            binding.c_header(&format!("ord_{stem}"))?,
        )?;
        fs::write(dir.join(format!("{stem}.manifest")), file.manifest())?;
    }
    for (n, price, qty) in [(1, "0.10", "1"), (2, "999999.99", "9999999998")] {
        let values = Values::from([
            ("ID".into(), format!("A{n}")),
            ("NAME".into(), "Same  ".into()),
            ("PRICE".into(), price.into()),
            ("QTY".into(), qty.into()),
            ("ACTIVE".into(), "Y".into()),
        ]);
        fs::write(
            dir.join(format!("input{n}.bin")),
            d.records()["ITEM"].encode(&values)?,
        )?;
    }
    println!("PASS prepared 3 binding sets and 2 validated input records");
    Ok(())
}
fn check(dir: &Path) -> Result<()> {
    let [d, p, e] = definitions()?;
    let refs = [
        d.reference("ITEM")?,
        p.reference("DETAIL")?,
        e.reference("EMPTY")?,
    ];
    let catalog = Catalog::new([
        CompiledFile::from_manifest(&fs::read(dir.join("item.manifest"))?)?,
        CompiledFile::from_manifest(&fs::read(dir.join("detail.manifest"))?)?,
        CompiledFile::from_manifest(&fs::read(dir.join("empty.manifest"))?)?,
    ])?;
    let resolved = catalog.preflight(&refs)?;
    let mut rows = vec![];
    let mut details = vec![];
    for (n, qty, amount) in [(1, "2", "0.20"), (2, "9999999999", "9999999899000000.01")] {
        let input = resolved[0]
            .record
            .decode(&fs::read(dir.join(format!("display{n}.bin")))?)?;
        let output = resolved[1]
            .record
            .decode(&fs::read(dir.join(format!("detail{n}.bin")))?)?;
        assert_eq!(input["QTY"], qty);
        assert_eq!(output["QTY"], qty);
        assert_eq!(output["AMOUNT"], amount);
        for name in ["ID", "NAME", "PRICE"] {
            assert_eq!(input[name], output[name]);
        }
        assert_eq!(output["NAME"], "Same  ");
        rows.push(l400_dspf::Record {
            id: input["ID"].clone(),
            values: input,
        });
        details.push(output);
    }
    assert!(
        resolved[2]
            .record
            .decode(&fs::read(dir.join("empty.bin"))?)?
            .is_empty()
    );
    let mut session = l400_dspf::Session::new(
        resolved[0].file.display().unwrap(),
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
            ("COUNT".into(), "2 records".into()),
        ]),
        rows,
    )?;
    assert_eq!(session.render().page, 1);
    session.event(l400_dspf::Event::PageDown)?;
    let frame = session.render();
    assert_eq!((frame.page, frame.pages), (2, 2));
    assert!(frame.lines[5].contains("9999999999"));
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
        resolved[1].file.printer().unwrap(),
        &plan,
        &Values::from([("QUERY".into(), "Same".into())]),
        &details,
    )?;
    assert_eq!(report.totals["QTYSUM"], "10000000001");
    assert_eq!(report.totals["NETSUM"], "9999999899000000.21");
    assert_eq!(report.pages.len(), 2);
    println!(
        "PASS native COBOL -> L400TXT1 -> real DSPF/PRTF: 2 records, 2 screen/report pages, QTY=10000000001 NET=9999999899000000.21"
    );
    Ok(())
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode, dir] if mode == "prepare" => prepare(Path::new(dir)),
        [mode, dir] if mode == "check" => check(Path::new(dir)),
        _ => Err("Usage: cobol_bridge prepare|check FIXTURE_DIRECTORY".into()),
    }
}
