use l400_prtf::{PageSize, ReportPlan, SumBinding, Values, parse, render};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let definition = parse(include_str!("ordapp.dds"))?;
    let plan = ReportPlan {
        size: PageSize::new(8, 80)?,
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![SumBinding {
            source: "NET".into(),
            target: "SUMNET".into(),
        }],
    };
    // Synthetic rows only; no database, runtime, job or spool calls.
    let rows = (1..=10)
        .map(|n| {
            Values::from([
                ("OID".into(), format!("O{n}")),
                ("CID".into(), "C1".into()),
                ("NET".into(), "0.10".into()),
            ])
        })
        .collect::<Vec<_>>();
    let report = render(&definition, &plan, &Values::new(), &rows)?;
    print!("{}", report.text());
    Ok(())
}
