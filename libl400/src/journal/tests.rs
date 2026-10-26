use super::*;
fn binding() -> Binding {
    Binding {
        object_id: 42,
        library: "LIB".into(),
        file: "PF".into(),
    }
}
fn row(sequence: i64) -> ObservedEntry {
    ObservedEntry {
        sequence,
        object_id: 42,
        rrn: 1,
        member: Some("M1".into()),
        operation: Some("INSERT".into()),
        actor: Some("old_sql_role_not_a_person".into()),
        transaction: Some("123".into()),
        recorded_utc: Some("2026-10-26T00:00:00.000001Z".into()),
    }
}
#[test]
fn malformed_lookahead_must_fail_the_whole_metadata_page() {
    let mut bad = row(20);
    bad.member = None;
    assert!(
        Page::from_observed(binding(), Bounds::new(1, 1).unwrap(), vec![row(10), bad]).is_err()
    );
}
#[test]
fn all_lookahead_fields_and_order_are_checked_before_exposing_any_prefix() {
    for variant in 0..9 {
        let mut bad = row(20);
        match variant {
            0 => bad.object_id = 43,
            1 => bad.sequence = 10,
            2 => bad.rrn = 0,
            3 => bad.member = None,
            4 => bad.member = Some("lowercase".into()),
            5 => bad.operation = Some("BOGUS".into()),
            6 => bad.actor = Some("role\ninjection".into()),
            7 => bad.transaction = Some("abc".into()),
            _ => bad.recorded_utc = None,
        }
        assert!(
            Page::from_observed(binding(), Bounds::new(1, 1).unwrap(), vec![row(10), bad]).is_err(),
            "{variant}"
        );
    }
}
#[test]
fn gappy_allocations_roundtrip_the_exact_existing_wire_schema_and_next_is_not_lookahead() {
    let page = Page::from_observed(
        binding(),
        Bounds::new(1, 2).unwrap(),
        vec![row(10), row(20), row(30)],
    )
    .unwrap();
    assert_eq!(page.next_from_sequence(), Some(21));
    let output = page.output().unwrap();
    assert_eq!(output.tables[0].rows.len(), 2);
    let fixture: Response = serde_json::from_str(include_str!(
        "../../tests/fixtures/journal-committed-page.json"
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&output.tables).unwrap(),
        serde_json::to_value(&fixture.tables).unwrap()
    );
    assert_eq!(Page::from_tables(&output.tables).unwrap(), page);
    let text = project_response(&fixture).unwrap().join("\n");
    for notice in [
        "NOT a commit watermark",
        "not Unix identity",
        "current bindings",
        "Reinspect older ranges",
        "NEXT_FROMSEQ 21",
    ] {
        assert!(text.contains(notice), "{notice}");
    }
    assert!(!text.contains(&fixture.message));
}
#[test]
fn independent_snapshots_allow_late_commits_below_prior_inspection_continuation() {
    let first = Page::from_observed(
        binding(),
        Bounds::new(1, 1).unwrap(),
        vec![row(10), row(20)],
    )
    .unwrap();
    assert_eq!(first.next_from_sequence(), Some(11));
    let second =
        Page::from_observed(binding(), Bounds::new(1, 2).unwrap(), vec![row(2), row(10)]).unwrap();
    assert_eq!(second.entries[0].sequence, 2);
    assert!(!second.more);
}
#[test]
fn empty_maximum_and_excess_pages_preserve_bounds_without_inventing_next_cursor() {
    let empty = Page::from_observed(binding(), Bounds::new(1, 128).unwrap(), vec![]).unwrap();
    let decoded = Page::from_tables(&empty.tables()).unwrap();
    assert!(decoded.entries.is_empty());
    assert!(decoded.next_from_sequence().is_none());
    let last = Page::from_observed(
        binding(),
        Bounds::new(i64::MAX, 1).unwrap(),
        vec![row(i64::MAX)],
    )
    .unwrap();
    assert_eq!(last.next_from_sequence(), None);
    assert!(Page::from_tables(&last.tables()).is_ok());
    let max = Page::from_observed(
        binding(),
        Bounds::new(1, 128).unwrap(),
        (1..=129).map(row).collect(),
    )
    .unwrap();
    assert_eq!(max.entries.len(), 128);
    assert_eq!(max.next_from_sequence(), Some(129));
    assert!(
        Page::from_observed(
            binding(),
            Bounds::new(1, 1).unwrap(),
            vec![row(1), row(2), row(3)]
        )
        .is_err()
    );
    for (from, n) in [(0, 1), (1, 0), (1, 129)] {
        assert!(Bounds::new(from, n).is_err());
    }
}
#[test]
fn inconsistent_or_image_bearing_wire_tables_fail_closed() {
    let fixture: Response = serde_json::from_str(include_str!(
        "../../tests/fixtures/journal-committed-page.json"
    ))
    .unwrap();
    let original = serde_json::to_string(&fixture).unwrap();
    for variant in 0..21 {
        let mut r: Response = serde_json::from_str(&original).unwrap();
        match variant {
            0 => r.tables.pop().map(|_| ()).unwrap(),
            1 => r.tables[0].columns[0] = "IMAGE".into(),
            2 => r.tables[0].rows[0].push(Some("hidden-image".into())),
            3 => r.tables[0].rows[0][0] = Some("0".into()),
            4 => r.tables[0].rows[1][0] = Some("10".into()),
            5 => r.tables[0].rows[1][1] = Some("43".into()),
            6 => r.tables[0].rows[1][2] = Some("OTHER".into()),
            7 => r.tables[0].rows[0][7] = None,
            8 => r.tables[0].rows[0][8] = Some("tx?".into()),
            9 => r.tables[0].rows[0][4] = Some("m1".into()),
            10 => r.tables[1].rows[0][0] = Some("11".into()),
            11 => r.tables[1].rows[0][1] = Some("129".into()),
            12 => r.tables[1].rows[0][2] = Some("1".into()),
            13 => r.tables[1].rows[0][3] = Some("TRUE".into()),
            14 => r.tables[1].rows[0][4] = Some("30".into()),
            15 => r.tables[1].rows[0][5] = Some("COMMIT".into()),
            16 => r.tables[1].rows[0][6] = Some("WATERMARK".into()),
            17 => {
                let row = r.tables[1].rows[0].clone();
                r.tables[1].rows.push(row);
            }
            18 => r.tables[0].rows.clear(),
            19 => r.tables[0].rows[0][7] = Some("x".repeat(64)),
            _ => r.tables[1].rows[0][1] = Some("02".into()),
        }
        assert!(project_response(&r).is_err(), "{variant}");
    }
}
#[test]
fn failed_or_wrong_protocol_responses_never_expose_row_data() {
    let mut r: Response = serde_json::from_str(include_str!(
        "../../tests/fixtures/journal-committed-page.json"
    ))
    .unwrap();
    r.version = 0;
    assert!(project_response(&r).is_err());
    r.version = crate::service::PROTOCOL_VERSION;
    r.code = "CPF2204".into();
    assert!(project_response(&r).is_err());
}
#[test]
fn nonpermanent_or_ambiguous_bindings_and_oversized_metadata_are_rejected() {
    for variant in 0..4 {
        let mut b = binding();
        match variant {
            0 => b.object_id = 0,
            1 => b.library = "QTEMP".into(),
            2 => b.library = "lib".into(),
            _ => b.file = "PF/OTHER".into(),
        };
        assert!(Page::from_observed(b, Bounds::new(1, 1).unwrap(), vec![row(1)]).is_err());
    }
    let mut e = row(1);
    e.member = Some("M".repeat(64));
    assert!(Page::from_observed(binding(), Bounds::new(1, 1).unwrap(), vec![e]).is_err());
}
