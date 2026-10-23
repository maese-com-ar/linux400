use l400_format_file::{Catalog, CompiledFile, FileName, Kind, MAX_MANIFEST_BYTES};
const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");
fn file(kind: Kind, source: &str) -> CompiledFile {
    CompiledFile::compile(
        FileName::new(
            "ORDAPP",
            if kind == Kind::Display {
                "ORDDSP"
            } else {
                "ORDPRT"
            },
        )
        .unwrap(),
        kind,
        source,
    )
    .unwrap()
}
#[test]
fn both_attributes_reload_canonical_references_against_actual_models() {
    for (kind, source, format) in [
        (Kind::Display, DISPLAY, "ITEM"),
        (Kind::Printer, PRINTER, "DETAIL"),
    ] {
        let f = file(kind, source);
        let reference = f.reference(format).unwrap();
        let bytes = reference.manifest();
        let catalog = Catalog::new([f]).unwrap();
        let loaded = catalog.reference_from_manifest(&bytes).unwrap();
        assert_eq!(loaded, reference);
        assert_eq!(loaded.manifest(), bytes);
        assert_eq!(
            catalog.resolve(&loaded).unwrap().record.signature(),
            reference.signature()
        );
    }
}
#[test]
fn missing_wrong_attribute_and_changed_record_fail_before_reference_is_returned() {
    let f = file(Kind::Display, DISPLAY);
    let bytes = f.reference("ITEM").unwrap().manifest();
    assert!(Catalog::default().reference_from_manifest(&bytes).is_err());
    let wrong = CompiledFile::compile(f.file().clone(), Kind::Printer, PRINTER).unwrap();
    assert!(
        Catalog::new([wrong])
            .unwrap()
            .reference_from_manifest(&bytes)
            .is_err()
    );
    let changed = file(Kind::Display, &DISPLAY.replace("8S 2O", "8S 3O"));
    assert!(
        Catalog::new([changed])
            .unwrap()
            .reference_from_manifest(&bytes)
            .is_err()
    );
}
#[test]
fn layout_change_preserves_reference_but_uses_new_real_model() {
    let before = file(Kind::Display, DISPLAY);
    let bytes = before.reference("ITEM").unwrap().manifest();
    let changed = file(Kind::Display, &DISPLAY.replace("  1 80", "  2 80"));
    let catalog = Catalog::new([changed]).unwrap();
    let loaded = catalog.reference_from_manifest(&bytes).unwrap();
    assert_eq!(loaded.manifest(), bytes);
    assert!(
        catalog
            .resolve(&loaded)
            .unwrap()
            .file
            .source()
            .contains("  2 80")
    );
}
#[test]
fn reference_metadata_tampering_and_noncanonical_bytes_are_rejected() {
    let f = file(Kind::Display, DISPLAY);
    let bytes = f.reference("ITEM").unwrap().manifest();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let catalog = Catalog::new([f]).unwrap();
    for (from, to) in [
        ("L400FMTREF1", "L400FMTREF2"),
        ("FORMAT ITEM", "FORMAT WRONG"),
        ("ATTRIBUTE DSPF", "ATTRIBUTE PRTF"),
        ("RECORD 222", "RECORD 0222"),
        ("L400TXT1|1|ITEM", "L400TXT1|1|FAKE"),
        ("FILE ORDAPP", "FILE *LIBL"),
    ] {
        assert!(
            catalog
                .reference_from_manifest(text.replace(from, to).as_bytes())
                .is_err(),
            "{from}"
        );
    }
    for n in [0, 1, 20, bytes.len() - 1] {
        assert!(catalog.reference_from_manifest(&bytes[..n]).is_err());
    }
    let mut extra = bytes.clone();
    extra.push(b'\n');
    assert!(catalog.reference_from_manifest(&extra).is_err());
    assert!(
        catalog
            .reference_from_manifest(&vec![b'A'; MAX_MANIFEST_BYTES + 1])
            .is_err()
    );
}
