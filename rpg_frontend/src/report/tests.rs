use super::*;
use l400_format_file::{CompiledFile, FileName, Kind};
use l400_prtf::{PageSize, ReportPlan, SumBinding};
fn config() -> Config {
    let file = CompiledFile::compile(
        FileName::new("ORDAPP", "REPORT").unwrap(),
        Kind::Printer,
        include_str!("../../../examples/order_entry_memory/report.dds"),
    )
    .unwrap();
    let plan = ReportPlan {
        size: PageSize::new(6, 132).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
            SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
        ],
    };
    Config::new_rpg(
        &file,
        &plan,
        Rpg {
            prefix: "rpgentry".into(),
            header: Some("HEADER".into()),
            details: (1..=4).map(|i| format!("LINE{i}")).collect(),
            parameters: vec!["INPUTPRICE".into(), "INPUTQTY".into()],
        },
        "QGPL/REPORTQ",
        "RPGREPORT",
    )
    .unwrap()
}
const SOURCE: &str = include_str!("../../../examples/native_rpg_report/report.rpgle");
#[test]
fn report_v2_native_generation_is_explicit_bounded_and_has_no_source_evaluator() {
    let c = config();
    let bytes = c.encode().unwrap();
    assert_eq!(Config::decode(&bytes).unwrap().encode().unwrap(), bytes);
    assert!(c.main_source(false).is_err());
    let generated = ReportBuild::compile(SOURCE, &c)
        .unwrap()
        .linked_module()
        .unwrap();
    assert!(generated.contains("rpgentry_prtf_producer_v1"));
    assert!(generated.contains("run_inherited"));
    assert!(!generated.contains("Program::compile"));
    assert!(!generated.contains("Synthetic native report';"));
}
#[test]
fn report_source_layout_and_unsupported_native_operations_are_not_silently_accepted() {
    let c = config();
    for source in [
        SOURCE.replace("QTY packed(10:0)", "QTY char(10)"),
        SOURCE.replace(
            "dcl-s InputQty",
            "dcl-f ORD usage(*input) keyed;\ndcl-s InputQty",
        ),
        format!("{SOURCE}\nexec sql commit;\n"),
    ] {
        assert!(ReportBuild::compile(&source, &c).is_err());
    }
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().parameters[0] = "UNKNOWN".into();
    assert!(ReportBuild::compile(SOURCE, &bad).is_err());
}
#[test]
fn profile_shape_order_and_parameter_limits_fail_before_codegen() {
    let c = config();
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().details.push("LINE1".into());
    assert!(bad.encode().is_err());
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().header = None;
    assert!(bad.encode().is_err());
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().parameters = vec!["X".into(); 64];
    assert!(bad.encode().is_err());
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().details[0] = "line1".into();
    assert!(bad.encode().is_err());
    let mut bad = c.clone();
    bad.entry = "wrong".into();
    assert!(bad.encode().is_err());
    let mut bad = c.clone();
    bad.rpg.as_mut().unwrap().details[0] = "UNKNOWN".into();
    assert!(ReportBuild::compile(SOURCE, &bad).is_err());
    let mut bad = c;
    bad.version = 1;
    assert!(bad.encode().is_err());
}
