//! Bind the C module to the exact compiled DDS before importing any source.
//! Everything needed to rebuild DAYBRG in SEU is in its source member.
use crate::report_spool::{
    CompiledFile, FileName, Kind, PageSize, ReportPlan, SumBinding, Values, program::Config,
};
use std::fmt::Write;

const INSERT: &str = "/* ORDAPP generated PRTF binding */";

fn bytes(code: &mut String, name: &str, value: &[u8]) {
    writeln!(code, "static const uint8_t {name}[] = {{").unwrap();
    for part in value.chunks(20) {
        for n in part {
            write!(code, "{n},").unwrap();
        }
        code.push('\n');
    }
    code.push_str("};\n");
}

pub(super) fn module(source: &str, template: &str) -> Result<String, String> {
    if template.matches(INSERT).count() != 1 {
        return Err("DAYBRG requires exactly one printer configuration marker".into());
    }
    let file = CompiledFile::compile(
        FileName::new("ORDAPP", "DAYPRT").map_err(|e| e.to_string())?,
        Kind::Printer,
        source,
    )
    .map_err(|e| e.to_string())?;
    let plan = ReportPlan {
        size: PageSize::new(5, 80).map_err(|e| e.to_string())?,
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![SumBinding {
            source: "NET".into(),
            target: "SUMNET".into(),
        }],
    };
    let config = Config::new(&file, &plan, "day_produce", "ORDAPP/DAYOUT", "DAYCLOSE")
        .and_then(|c| c.encode())
        .map_err(|e| e.to_string())?;
    let record = |name: &str| {
        file.records()
            .get(name)
            .ok_or_else(|| format!("Missing DAYPRT {name}"))
    };
    let mut code = include_str!("../../../include/l400_prtf_program_v1.h").replace(
        "#include \"l400_prtf_records_v1.h\"",
        include_str!("../../../include/l400_prtf_records_v1.h"),
    );
    code.push_str(
        &record("DETAIL")?
            .c_header("day")
            .map_err(|e| e.to_string())?
            .replace(
                "#include \"l400_format_v1.h\"",
                include_str!("../../../../format_bindings/include/l400_format_v1.h"),
            ),
    );
    bytes(&mut code, "day_config", &config);
    bytes(
        &mut code,
        "day_header",
        &record("HEADER")?
            .encode(&Values::new())
            .map_err(|e| e.to_string())?,
    );
    let generated = template.replace(INSERT, &code);
    if generated.len() > 30000 {
        return Err(format!(
            "Generated DAYBRG exceeds the source limit ({} bytes)",
            generated.len()
        ));
    }
    Ok(generated)
}

#[test]
fn source_kit_emits_a_complete_self_contained_binding() {
    let source = include_str!("../../../../examples/order_entry/daily.dds");
    let template = include_str!("../../../../examples/order_entry/daily.c");
    let code = module(source, template).unwrap();
    assert!(code.contains("day_set_NET("));
    assert!(code.contains("static const uint8_t day_config[]"));
    assert!(!code.contains("#include \""));
    assert!(!code.contains(INSERT));
    assert!(module(source, &template.repeat(2)).is_err());
    assert!(module(&source.replace("SUMNET", "BADSUM"), template).is_err());
}
