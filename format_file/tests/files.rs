use l400_format_file::{
    Catalog, CompiledFile, ErrorCode, FileName, Kind, MAX_FILES, MAX_MANIFEST_BYTES, MAX_REFERENCES,
};
use l400_prtf::Values;

const DISPLAY: &str = include_str!("../../examples/order_entry_memory/display.dds");
const PRINTER: &str = include_str!("../../examples/order_entry_memory/report.dds");
const EMPTY: &str = "     A          R EMPTY\n     A                                  1  1'Hello'";
fn key(object: &str) -> FileName {
    FileName::new("ORDAPP", object).unwrap()
}
fn display() -> CompiledFile {
    CompiledFile::compile(key("ORDDSP"), Kind::Display, DISPLAY).unwrap()
}
fn printer() -> CompiledFile {
    CompiledFile::compile(key("ORDPRT"), Kind::Printer, PRINTER).unwrap()
}
fn change_field(source: &str, name: &str, column: usize, value: u8) -> String {
    source
        .lines()
        .map(|line| {
            let mut bytes = line.as_bytes().to_vec();
            if line.get(18..28).is_some_and(|s| s.trim() == name) {
                bytes[column] = value;
            }
            String::from_utf8(bytes).unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn manifest_roundtrip_keeps_real_declared_key_model_and_record_layout() {
    let source = include_str!("../../dspf_compiler/examples/function_keys.dds");
    let file = CompiledFile::compile(key("KEYS"), Kind::Display, source).unwrap();
    let loaded = CompiledFile::from_manifest(&file.manifest()).unwrap();
    assert_eq!(loaded.manifest(), file.manifest());
    assert_eq!(loaded.source(), source);
    assert_eq!(loaded.records().len(), file.records().len());
    for (name, record) in loaded.records() {
        assert_eq!(record.signature(), file.records()[name].signature());
        assert_eq!(record.record_len(), file.records()[name].record_len());
    }
    let keys = loaded.display().unwrap().formats()["FORM"].function_keys();
    assert_eq!(keys[&17].indicator, Some(91));
    assert_eq!(keys[&12].kind, l400_dspf::FunctionKind::Attention);
}

#[test]
fn exact_names_do_not_perform_implicit_resolution_or_case_folding() {
    for (library, object) in [
        ("ORDAPP", "ORDDSP"),
        ("A", "FILE_1"),
        ("ABCDEFGHIJ", "Z123456789"),
    ] {
        let file = FileName::new(library, object).unwrap();
        assert_eq!(file.library(), library);
        assert_eq!(file.object(), object);
        assert_eq!(file.to_string(), format!("{library}/{object}"));
    }
    for invalid in [
        "",
        "lower",
        "*LIBL",
        "*CURLIB",
        "A/B",
        "A B",
        "A\nB",
        "_A",
        "1FILE",
        "ABCDEFGHIJK",
        "á",
    ] {
        assert_eq!(
            FileName::new(invalid, "FILE").unwrap_err().code,
            ErrorCode::InvalidName
        );
        assert_eq!(
            FileName::new("LIB", invalid).unwrap_err().code,
            ErrorCode::InvalidName
        );
    }
}

#[test]
fn whole_file_retains_all_real_formats_and_records() {
    let d = display();
    let p = printer();
    assert_eq!(d.attribute(), "DSPF");
    assert_eq!(p.attribute(), "PRTF");
    assert_eq!(
        d.records().keys().map(String::as_str).collect::<Vec<_>>(),
        ["BROWSE", "ITEM", "QUERY"]
    );
    assert_eq!(
        p.records().keys().map(String::as_str).collect::<Vec<_>>(),
        ["DETAIL", "HEADER", "TOTAL"]
    );
    assert!(d.display().is_some() && d.printer().is_none());
    assert!(p.printer().is_some() && p.display().is_none());
    assert_eq!(d.records()["ITEM"].fields().len(), 5);
    assert_eq!(p.records()["HEADER"].fields().len(), 1); // Constants/PAGNBR aren't input slots.
}

#[test]
fn manifest_roundtrip_preserves_source_and_compiled_models_for_both_attributes() {
    for compiled in [display(), printer()] {
        let serialized = compiled.manifest();
        assert!(serialized.len() <= MAX_MANIFEST_BYTES);
        let loaded = CompiledFile::from_manifest(&serialized).unwrap();
        assert_eq!(loaded.manifest(), serialized);
        assert_eq!(loaded.file(), compiled.file());
        assert_eq!(loaded.source(), compiled.source());
        assert_eq!(loaded.display(), compiled.display());
        assert_eq!(loaded.printer(), compiled.printer());
        for (name, binding) in compiled.records() {
            assert_eq!(loaded.records()[name].signature(), binding.signature());
            assert_eq!(
                loaded.reference(name).unwrap(),
                compiled.reference(name).unwrap()
            );
        }
    }
}

#[test]
fn source_lengths_preserve_crlf_trailing_spaces_and_missing_final_newline() {
    for source in [EMPTY.to_string(), EMPTY.replace('\n', "\r\n") + "  \r\n"] {
        let compiled = CompiledFile::compile(key("PRINT"), Kind::Printer, &source).unwrap();
        assert_eq!(
            CompiledFile::from_manifest(&compiled.manifest())
                .unwrap()
                .source(),
            source
        );
    }
}

#[test]
fn embedded_manifest_words_in_literals_do_not_terminate_source() {
    let source = "     A          R EMPTY\n     A                                  1  1'END SOURCE 0 FORMATS 0'";
    let compiled = CompiledFile::compile(key("PRINT"), Kind::Printer, source).unwrap();
    let loaded = CompiledFile::from_manifest(&compiled.manifest()).unwrap();
    assert_eq!(loaded.source(), source);
    assert!(loaded.records()["EMPTY"].fields().is_empty());
}

#[test]
fn unsupported_versions_profiles_and_attributes_have_explicit_errors() {
    let manifest = String::from_utf8(display().manifest()).unwrap();
    for (before, after, code) in [
        (
            "L400FMTFILE1",
            "L400FMTFILE2",
            ErrorCode::UnsupportedVersion,
        ),
        (
            "PROFILE L400TXT1",
            "PROFILE PACKED1",
            ErrorCode::UnsupportedVersion,
        ),
        ("ATTRIBUTE DSPF", "ATTRIBUTE PF", ErrorCode::InvalidManifest),
        ("TYPE *FILE", "TYPE *PGM", ErrorCode::InvalidManifest),
    ] {
        assert_eq!(
            CompiledFile::from_manifest(manifest.replacen(before, after, 1).as_bytes())
                .unwrap_err()
                .code,
            code
        );
    }
}

#[test]
fn truncated_extended_binary_and_oversized_manifests_are_rejected() {
    let manifest = display().manifest();
    for len in [0, 1, 12, 30, manifest.len() / 2, manifest.len() - 1] {
        assert!(CompiledFile::from_manifest(&manifest[..len]).is_err());
    }
    let mut extended = manifest.clone();
    extended.extend_from_slice(b"EXTRA\n");
    assert_eq!(
        CompiledFile::from_manifest(&extended).unwrap_err().code,
        ErrorCode::InvalidManifest
    );
    let mut binary = manifest.clone();
    binary[0] = 0xff;
    assert_eq!(
        CompiledFile::from_manifest(&binary).unwrap_err().code,
        ErrorCode::InvalidManifest
    );
    assert_eq!(
        CompiledFile::from_manifest(&vec![b' '; MAX_MANIFEST_BYTES + 1])
            .unwrap_err()
            .code,
        ErrorCode::Capacity
    );
}

#[test]
fn supplied_format_metadata_is_recomputed_instead_of_trusted() {
    let original = String::from_utf8(display().manifest()).unwrap();
    let index = original.find("\nFORMATS 3\n").unwrap();
    let (source, metadata) = original.split_at(index);
    for changed in [
        metadata.replacen("FORMATS 3", "FORMATS 2", 1),
        metadata.replacen("FORMAT ITEM", "FORMAT OTHER", 1),
        metadata.replacen("BROWSE 25", "BROWSE 24", 1),
        metadata.replacen("L400TXT1|1|ITEM", "L400TXT1|2|ITEM", 1),
    ] {
        assert_ne!(changed, metadata, "Fixture must actually change metadata");
        assert_eq!(
            CompiledFile::from_manifest(format!("{source}{changed}").as_bytes())
                .unwrap_err()
                .code,
            ErrorCode::InvalidManifest
        );
    }
}

#[test]
fn malformed_lengths_and_noncanonical_headers_do_not_load() {
    let original = String::from_utf8(display().manifest()).unwrap();
    let length = DISPLAY.len().to_string();
    for replacement in [
        "+".to_string() + &length,
        "0".to_string() + &length,
        "65537".into(),
        "999999999999999999999999999999".into(),
        "1".into(),
        "-1".into(),
    ] {
        assert!(
            CompiledFile::from_manifest(
                original
                    .replacen(
                        &format!("SOURCE {length}"),
                        &format!("SOURCE {replacement}"),
                        1
                    )
                    .as_bytes()
            )
            .is_err()
        );
    }
    assert!(
        CompiledFile::from_manifest(
            original
                .replacen("FILE ORDAPP ORDDSP", "FILE ORDAPP  ORDDSP", 1)
                .as_bytes()
        )
        .is_err()
    );
    assert!(
        CompiledFile::from_manifest(
            original
                .replacen("FILE ORDAPP ORDDSP", "FILE *LIBL ORDDSP", 1)
                .as_bytes()
        )
        .is_err()
    );
}

#[test]
fn compilation_respects_existing_dds_errors_and_source_bounds() {
    assert_eq!(
        CompiledFile::compile(key("FILE"), Kind::Display, "bad")
            .unwrap_err()
            .code,
        ErrorCode::InvalidSource
    );
    assert_eq!(
        CompiledFile::compile(key("FILE"), Kind::Printer, DISPLAY)
            .unwrap_err()
            .code,
        ErrorCode::InvalidSource
    );
    assert_eq!(
        CompiledFile::compile(key("FILE"), Kind::Display, &" ".repeat(65537))
            .unwrap_err()
            .code,
        ErrorCode::Capacity
    );
}

#[test]
fn catalog_identity_is_file_name_not_display_or_printer_attribute() {
    let d = display();
    assert_eq!(
        Catalog::new([d.clone(), d]).unwrap_err().code,
        ErrorCode::DuplicateFile
    );
    let same_name = CompiledFile::compile(key("ORDDSP"), Kind::Printer, PRINTER).unwrap();
    assert_eq!(
        Catalog::new([display(), same_name]).unwrap_err().code,
        ErrorCode::DuplicateFile
    );
    let different_library = CompiledFile::compile(
        FileName::new("QGPL", "ORDDSP").unwrap(),
        Kind::Display,
        DISPLAY,
    )
    .unwrap();
    assert_eq!(
        Catalog::new([display(), different_library])
            .unwrap()
            .files()
            .len(),
        2
    );
}

#[test]
fn preflight_resolves_real_compiled_dependencies_in_requested_order() {
    let d = display();
    let p = printer();
    let refs = [
        d.reference("ITEM").unwrap(),
        p.reference("TOTAL").unwrap(),
        d.reference("QUERY").unwrap(),
    ];
    let catalog = Catalog::new([d, p]).unwrap();
    let resolved = catalog.preflight(&refs).unwrap();
    assert_eq!(resolved.len(), 3);
    for (resolved, reference) in resolved.iter().zip(&refs) {
        assert_eq!(resolved.file.file(), reference.file());
        assert_eq!(resolved.file.kind(), reference.kind());
        assert_eq!(resolved.record.record_len(), reference.record_bytes());
        assert_eq!(resolved.record.signature(), reference.signature());
    }
    assert_eq!(refs[0].format(), "ITEM");
    assert!(
        resolved[0]
            .record
            .c_header("ordapp_item")
            .unwrap()
            .contains("ordapp_item_set_QTY")
    );
}

#[test]
fn missing_file_wrong_attribute_and_missing_format_are_distinct() {
    let reference = display().reference("ITEM").unwrap();
    assert_eq!(
        Catalog::default().resolve(&reference).unwrap_err().code,
        ErrorCode::MissingFile
    );
    let wrong = CompiledFile::compile(key("ORDDSP"), Kind::Printer, PRINTER).unwrap();
    assert_eq!(
        Catalog::new([wrong])
            .unwrap()
            .resolve(&reference)
            .unwrap_err()
            .code,
        ErrorCode::WrongAttribute
    );
    let missing = CompiledFile::compile(
        key("ORDDSP"),
        Kind::Display,
        DISPLAY.split("     A          R BROWSE").next().unwrap(),
    )
    .unwrap();
    assert_eq!(
        Catalog::new([missing])
            .unwrap()
            .resolve(&reference)
            .unwrap_err()
            .code,
        ErrorCode::MissingFormat
    );
    assert_eq!(
        display().reference("UNKNOWN").unwrap_err().code,
        ErrorCode::MissingFormat
    );
}

#[test]
fn changed_usage_or_scale_is_incompatible_even_when_record_size_is_equal() {
    let original = display();
    let reference = original.reference("ITEM").unwrap();
    for source in [
        change_field(DISPLAY, "QTY", 37, b'I'),
        change_field(DISPLAY, "PRICE", 36, b'1'),
    ] {
        let changed = CompiledFile::compile(key("ORDDSP"), Kind::Display, &source).unwrap();
        assert_eq!(
            changed.records()["ITEM"].record_len(),
            original.records()["ITEM"].record_len()
        );
        assert_eq!(
            Catalog::new([changed])
                .unwrap()
                .resolve(&reference)
                .unwrap_err()
                .code,
            ErrorCode::IncompatibleRecord
        );
    }
}

#[test]
fn layout_changes_update_manifest_without_breaking_the_program_record() {
    let original = display();
    let reference = original.reference("ITEM").unwrap();
    let changed = CompiledFile::compile(
        key("ORDDSP"),
        Kind::Display,
        &change_field(DISPLAY, "QTY", 40, b'2'),
    )
    .unwrap();
    assert_ne!(original.manifest(), changed.manifest());
    let catalog = Catalog::new([changed]).unwrap();
    assert!(catalog.resolve(&reference).is_ok());
    assert_eq!(
        catalog.files()[&key("ORDDSP")].display().unwrap().formats()["ITEM"].height(),
        2
    );
}

#[test]
fn failed_preflight_returns_no_partial_results_and_preserves_candidate_files() {
    let d = display();
    let p = printer();
    let absent = p.reference("DETAIL").unwrap();
    let refs = [d.reference("ITEM").unwrap(), absent];
    let manifest = d.manifest();
    let catalog = Catalog::new([d]).unwrap();
    let failure = catalog.preflight(&refs).unwrap_err();
    assert_eq!(failure.code, ErrorCode::MissingFile);
    assert_eq!(failure.reference, Some(1));
    assert!(failure.to_string().contains("Reference 1: ORDAPP/ORDPRT"));
    assert_eq!(catalog.files()[&key("ORDDSP")].manifest(), manifest);
}

#[test]
fn catalog_and_reference_limits_are_bounded_without_requiring_external_state() {
    let files = (0..MAX_FILES)
        .map(|n| CompiledFile::compile(key(&format!("P{n}")), Kind::Printer, EMPTY).unwrap())
        .collect::<Vec<_>>();
    let catalog = Catalog::new(files.clone()).unwrap();
    assert_eq!(catalog.files().len(), MAX_FILES);
    let reference = files[0].reference("EMPTY").unwrap();
    assert_eq!(
        catalog
            .preflight(&vec![reference.clone(); MAX_REFERENCES])
            .unwrap()
            .len(),
        MAX_REFERENCES
    );
    assert_eq!(
        catalog
            .preflight(&vec![reference; MAX_REFERENCES + 1])
            .unwrap_err()
            .code,
        ErrorCode::Capacity
    );
    let extra = CompiledFile::compile(key("EXTRA"), Kind::Printer, EMPTY).unwrap();
    assert_eq!(
        Catalog::new(files.into_iter().chain([extra]))
            .unwrap_err()
            .code,
        ErrorCode::Capacity
    );
}

#[test]
fn manifest_loaded_files_drive_the_real_display_and_report_models() {
    let d = display();
    let p = printer();
    let refs = [d.reference("ITEM").unwrap(), p.reference("DETAIL").unwrap()];
    let catalog = Catalog::new([
        CompiledFile::from_manifest(&d.manifest()).unwrap(),
        CompiledFile::from_manifest(&p.manifest()).unwrap(),
    ])
    .unwrap();
    let resolved = catalog.preflight(&refs).unwrap();
    let values = Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Same  ".into()),
        ("PRICE".into(), "0.10".into()),
        ("QTY".into(), "2".into()),
        ("ACTIVE".into(), "Y".into()),
    ]);
    let values = resolved[0]
        .record
        .decode(&resolved[0].record.encode(&values).unwrap())
        .unwrap();
    let session = l400_dspf::Session::new(
        resolved[0].file.display().unwrap(),
        l400_dspf::DisplayPlan {
            size: l400_dspf::ScreenSize::new(27, 132).unwrap(),
            format: "BROWSE".into(),
            subfile: Some(l400_dspf::SubfilePlan {
                format: "ITEM".into(),
                first_line: 6,
                page_size: 3,
                capacity: 8,
            }),
        },
        Values::from([
            ("NAME".into(), "Same".into()),
            ("COUNT".into(), "1 result".into()),
        ]),
        vec![l400_dspf::Record {
            id: "A1".into(),
            values,
        }],
    )
    .unwrap();
    assert!(session.render().lines[5].starts_with("A1"));
    let values = Values::from([
        ("ID".into(), "A1".into()),
        ("NAME".into(), "Same  ".into()),
        ("PRICE".into(), "0.10".into()),
        ("QTY".into(), "2".into()),
        ("AMOUNT".into(), "0.20".into()),
    ]);
    let values = resolved[1]
        .record
        .decode(&resolved[1].record.encode(&values).unwrap())
        .unwrap();
    let plan = l400_prtf::ReportPlan {
        size: l400_prtf::PageSize::new(6, 132).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            l400_prtf::SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
            l400_prtf::SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
        ],
    };
    let report = l400_prtf::render(
        resolved[1].file.printer().unwrap(),
        &plan,
        &Values::from([("QUERY".into(), "Same".into())]),
        &[values],
    )
    .unwrap();
    assert_eq!(report.totals["NETSUM"], "0.20");
    assert_eq!(report.totals["QTYSUM"], "2");
}
