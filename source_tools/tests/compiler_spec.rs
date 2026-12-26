use l400_source_tools::{build::Revision, compiler::EntrySpec};
const SOURCE: &str = include_str!("../../rpg_frontend/examples/compiler_invoice.rpgle");
#[test]
fn only_requested_entries_contain_live_statement_and_lexical_cell_hooks() {
    for (source, format, line) in [
        (SOURCE, "free", 6),
        (
            include_str!("../../rpg_frontend/examples/column_invoice.rpgle"),
            "column",
            8,
        ),
    ] {
        let spec =
            EntrySpec::capture(source, format, "invoice", &["Qty", "Price"], &["Total"]).unwrap();
        let ordinary = spec.linked_module(source).unwrap();
        assert!(!ordinary.contains("rpg_debug_stop"));
        let module = spec.instrumented_module(source).unwrap();
        assert!(module.contains("__l400_runtime::ffi::rpg_debug_stop"));
        assert!(module.contains(&format!("driver.before(native::Site::new({line},")));
        assert!(module.contains("native::SqlBinding::decimal(\"TOTAL\""));
        assert!(!module.contains("Program::compile("));
        if format == "free" {
            assert!(module.contains("let _procedure=\"AMOUNT\""));
        }
        assert!(spec.instrumented_module(&format!("{source} ")).is_err());
    }
}
#[test]
fn traditional_fields_reach_the_real_entry_descriptor_and_preserve_diagnostics() {
    use l400_source_tools::compiler::Error;
    let text = include_str!("../../rpg_frontend/examples/column_invoice.rpgle");
    let spec =
        EntrySpec::capture(text, "column", "invoice", &["Qty", "Price"], &["Total"]).unwrap();
    let verified = EntrySpec::from_manifest(&spec.manifest()).unwrap();
    assert!(
        verified
            .linked_module(text)
            .unwrap()
            .contains("extern crate l400 as __l400_runtime")
    );
    let invalid = text.replace("Price         Total", "Other         Total");
    assert!(verified.linked_module(&invalid).is_err());
    let Err(Error::Source(error)) =
        EntrySpec::capture(&invalid, "column", "invoice", &["Qty", "Price"], &["Total"])
    else {
        panic!("Expected a source diagnostic for the second factor");
    };
    assert_eq!((error.line, error.column), (8, 36));
}
#[test]
fn option_errors_do_not_fabricate_a_navigable_source_diagnostic() {
    use l400_source_tools::compiler::Error;
    assert!(matches!(
        EntrySpec::capture(SOURCE, "free", "../bad", &[], &[]),
        Err(Error::Metadata(_))
    ));
    assert!(matches!(
        EntrySpec::capture(SOURCE, "free", "invoice", &["UNKNOWN"], &[]),
        Err(Error::Metadata(_))
    ));
    let bad = SOURCE.replace("Total=Amount(Price:Qty);", "Total=;");
    let Err(Error::Source(d)) = EntrySpec::capture(&bad, "free", "invoice", &[], &[]) else {
        panic!("Expected an actual source diagnostic")
    };
    assert_eq!((d.line, d.column), (6, 7));
}
#[test]
fn canonical_bindings_transport_explicit_order_format_and_source_revision() {
    let spec =
        EntrySpec::capture(SOURCE, "free", "invoice", &["Qty", "price"], &["Total"]).unwrap();
    let wire = spec.manifest();
    assert!(wire.contains("PARAMETERS QTY,PRICE\nRESULTS TOTAL\n"));
    assert!(wire.contains(&Revision::of(SOURCE.as_bytes()).hex()));
    let reopened = EntrySpec::from_manifest(&wire).unwrap();
    assert_eq!(spec, reopened);
    reopened.prepare(SOURCE).unwrap();
    let module = reopened.linked_module(SOURCE).unwrap();
    assert!(module.contains("extern crate l400 as __l400_runtime"));
    assert!(module.contains("use __l400_runtime::ffi::"));
    assert!(
        !module.contains("fn l400_finish_program")
            && !module.contains("RuntimeSession")
            && !module.contains("Program::compile(")
    );
}
#[test]
fn stale_source_even_same_size_and_unknown_schema_are_not_silently_rebound() {
    let wire = EntrySpec::capture(SOURCE, "free", "invoice", &["PRICE"], &["TOTAL"])
        .unwrap()
        .manifest();
    let spec = EntrySpec::from_manifest(&wire).unwrap();
    assert!(
        spec.prepare(&SOURCE.replace("12.50", "19.50"))
            .unwrap_err()
            .to_string()
            .contains("Source changed")
    );
    let bad = wire.replace("PARAMETERS PRICE", "PARAMETERS UNIT");
    assert!(
        EntrySpec::from_manifest(&bad)
            .unwrap()
            .prepare(SOURCE)
            .is_err()
    );
    assert!(EntrySpec::capture(SOURCE, "guess", "invoice", &[], &[]).is_err());
    assert!(EntrySpec::capture(SOURCE, "free", "../escape", &[], &[]).is_err());
    assert!(EntrySpec::capture(SOURCE, "free", "invoice", &["PRICE", "price"], &[]).is_err());
}
#[test]
fn malformed_trailing_duplicate_noncanonical_and_unbounded_transport_is_rejected() {
    let wire = EntrySpec::capture(SOURCE, "free", "invoice", &["PRICE"], &["TOTAL"])
        .unwrap()
        .manifest();
    for bad in [
        wire.clone() + "extra\n",
        wire.trim_end().to_owned(),
        wire.replace("L400RPGARGV1", "L400RPGARGV2"),
        wire.replace("PARAMETERS PRICE", "PARAMETERS price"),
        wire.replace("PARAMETERS PRICE", "PARAMETERS PRICE,PRICE"),
        wire.replace("PROFILE free", "PROFILE guess"),
        wire.replace("RESULTS TOTAL", "RESULTS TOTAL\nUNKNOWN 1"),
        wire.replace("SOURCE_SHA256 ", "SOURCE_SHA256 0"),
    ] {
        assert!(EntrySpec::from_manifest(&bad).is_err(), "{bad}");
    }
    assert!(EntrySpec::from_manifest(&"x".repeat(8193)).is_err());
}
#[test]
fn empty_bindings_are_explicit_and_column_profile_never_inferred() {
    let source = include_str!("../../rpg_frontend/native_example/fixtures/column_control.rpgle");
    let spec = EntrySpec::capture(source, "column", "column", &[], &[]).unwrap();
    assert!(spec.manifest().contains("PARAMETERS -\nRESULTS -\n"));
    assert_eq!(spec.profile(), "column");
    assert_eq!(spec.prefix(), "column");
    EntrySpec::from_manifest(&spec.manifest())
        .unwrap()
        .prepare(source)
        .unwrap();
    assert!(EntrySpec::capture(source, "free", "column", &[], &[]).is_err());
}
