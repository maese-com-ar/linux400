#[path = "response_native/model.rs"]
mod model;
use l400_format_bindings::{ResponseBinding, Status, response::HEADER_BYTES};
fn set32(w: &mut [u8], p: usize, n: u32) {
    w[p..p + 4].copy_from_slice(&n.to_le_bytes());
}
#[test]
fn real_session_responses_roundtrip_main_rows_selection_and_indicators() {
    let b = model::binding();
    for mode in 0..4 {
        let r = model::reply(mode).unwrap();
        let wire = b.encode(&r).unwrap();
        assert_eq!(b.decode(&wire).unwrap(), r);
        assert!(wire.len() <= b.max_bytes());
    }
    let r = model::reply(0).unwrap();
    let d = r.data.unwrap();
    assert_eq!(d.values["AMOUNT"], "9007199254740992.03");
    assert_eq!(d.rows.len(), 2);
    assert_eq!(d.selected_id.as_deref(), Some("A2"));
    assert!(model::reply(4).is_none());
}
#[test]
fn canonical_byte_header_and_attention_never_carry_stale_input() {
    let b = model::binding();
    let cf = b.encode(&model::reply(0).unwrap()).unwrap();
    assert_eq!(&cf[..16], b"L4DRSP1\0\x11\x01\x5b\x01\x02\x00\x01\x00");
    let ca = b.encode(&model::reply(1).unwrap()).unwrap();
    assert_eq!(ca.len(), HEADER_BYTES);
    assert_eq!(&ca[12..24], &[0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert!(!ca.windows(3).any(|w| w == b"bad"));
}
#[test]
fn no_partial_output_for_capacity_invalid_response_or_wrong_key_metadata() {
    let b = model::binding();
    let mut output = vec![165; 28];
    let r = model::reply(0).unwrap();
    assert_eq!(
        b.encode_into(&r, &mut output).unwrap_err().status,
        Status::Capacity
    );
    assert!(output.iter().all(|b| *b == 165));
    let mut r = model::reply(1).unwrap();
    r.data = model::reply(0).unwrap().data;
    assert!(b.encode_into(&r, &mut output).is_err());
    assert!(output.iter().all(|b| *b == 165));
    let mut r = model::reply(0).unwrap();
    r.key.text = Some("unbound".into());
    assert!(b.encode(&r).is_err());
}
#[test]
fn header_truncation_tags_lengths_key_class_and_flags_fail_canonically() {
    let b = model::binding();
    let good = b.encode(&model::reply(0).unwrap()).unwrap();
    for length in 0..good.len() {
        assert!(b.decode(&good[..length]).is_err());
    }
    for pos in [0, 7, 8, 9, 10, 11, 12, 14, 16, 20, 24] {
        let mut bad = good.clone();
        bad[pos] ^= 255;
        assert!(b.decode(&bad).is_err(), "byte{pos}");
    }
    let mut extra = good.clone();
    extra.push(0);
    let length = extra.len();
    set32(&mut extra, 24, length as u32);
    assert!(b.decode(&extra).is_err());
}
#[test]
fn attention_rejects_payload_counts_selection_or_forged_data_flag() {
    let b = model::binding();
    let good = b.encode(&model::reply(1).unwrap()).unwrap();
    for pos in [11, 12, 14, 16, 20] {
        let mut bad = good.clone();
        bad[pos] ^= 1;
        assert!(b.decode(&bad).is_err());
    }
    let mut bad = good.clone();
    bad.extend_from_slice(b"stale input");
    let length = bad.len();
    set32(&mut bad, 24, length as u32);
    assert!(b.decode(&bad).is_err());
}
#[test]
fn row_ids_padding_duplicates_and_selection_are_validated() {
    let b = model::binding();
    let good = b.encode(&model::reply(0).unwrap()).unwrap();
    let first = 28 + b.main().record_len();
    let stride = 11 + b.row().unwrap().record_len();
    for (p, v) in [
        (first, 0),
        (first, 11),
        (first + 1, b'a'),
        (first + 3, 1),
        (first + stride + 2, b'1'),
        (14, 2),
    ] {
        let mut bad = good.clone();
        bad[p] = v;
        assert!(b.decode(&bad).is_err(), "byte{p}");
    }
}
#[test]
fn full_logical_validation_rejects_bad_record_header_or_decimal_in_any_row() {
    let b = model::binding();
    let good = b.encode(&model::reply(0).unwrap()).unwrap();
    let first = 28 + b.main().record_len();
    let stride = 11 + b.row().unwrap().record_len();
    for p in [
        28,
        28 + b.main().fields()[1].offset() + 2,
        first + stride + 11,
        first + stride + 11 + b.row().unwrap().fields()[1].offset() + 2,
    ] {
        let mut bad = good.clone();
        bad[p] = b'x';
        assert!(b.decode(&bad).is_err(), "byte{p}");
    }
}
#[test]
fn binding_rejects_missing_keys_unknown_formats_row_conflicts_and_capacity() {
    for (main, rows) in [
        ("NONE", None),
        ("FORM", Some(("FORM", 1))),
        ("FORM", Some(("NONE", 1))),
        ("FORM", Some(("ROW", 0))),
        ("FORM", Some(("ROW", 4097))),
    ] {
        assert!(ResponseBinding::compile(model::SOURCE, main, rows).is_err());
    }
    let no_keys = model::SOURCE
        .lines()
        .filter(|s| {
            !s.get(44..)
                .is_some_and(|s| s.starts_with("CF") || s.starts_with("CA"))
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(ResponseBinding::compile(&no_keys, "FORM", None).is_err());
}
#[test]
fn main_only_and_empty_subfile_remain_distinct_explicit_bindings() {
    let b = ResponseBinding::compile(model::SOURCE, "FORM", None).unwrap();
    let empty = model::reply(2).unwrap();
    assert_eq!(b.decode(&b.encode(&empty).unwrap()).unwrap(), empty);
    assert!(b.encode(&model::reply(0).unwrap()).is_err());
    let b = model::binding();
    let empty = b.encode(&empty).unwrap();
    assert!(
        b.decode(&empty)
            .unwrap()
            .data
            .unwrap()
            .selected_id
            .is_none()
    );
}
#[test]
fn encoder_rejects_missing_selection_invalid_rows_and_invalid_typed_values() {
    let b = model::binding();
    let mut r = model::reply(0).unwrap();
    r.data.as_mut().unwrap().selected_id = None;
    assert!(b.encode(&r).is_err());
    let mut r = model::reply(0).unwrap();
    r.data.as_mut().unwrap().rows[1].id = "lower".into();
    assert!(b.encode(&r).is_err());
    let mut r = model::reply(0).unwrap();
    r.data
        .as_mut()
        .unwrap()
        .values
        .insert("AMOUNT".into(), "bad".into());
    assert!(b.encode(&r).is_err());
}
#[test]
fn generators_reuse_record_types_and_common_sdk_without_unsafe_names() {
    let b = model::binding();
    let header = b.c_header("demo_response").unwrap();
    assert!(header.contains("demo_response_m_record_v1"));
    assert!(header.contains("demo_response_r_record_v1"));
    assert!(header.contains("l400_dspf_response_v1_validate"));
    assert!(b.c_header("bad; injected").is_err());
    let copies = b.cobol_bindings("RESP").unwrap();
    assert!(copies.procedures.contains("CALL STATIC"));
    assert!(copies.procedures.contains("RESP-GET-ROW"));
    assert!(
        [copies.record, copies.storage, copies.procedures]
            .iter()
            .all(|s| s.lines().all(|l| l.len() <= 128))
    );
    assert!(b.cobol_bindings("bad.NAME").is_err());
    let copy = b.cobol_bindings(&"P".repeat(20)).unwrap();
    assert!(
        [copy.record, copy.storage, copy.procedures]
            .iter()
            .all(|s| s.lines().all(|l| l.len() <= 128))
    );
}

unsafe extern "C" {
    fn l400_dspf_response_v1_validate(
        source: *const u8,
        source_len: *const u32,
        format: *const u8,
        format_len: *const u32,
        row: *const u8,
        row_len: *const u32,
        max_rows: *const u32,
        wire: *const u8,
        wire_len: *const u32,
    ) -> u32;
}
#[test]
fn common_c_abi_validates_actual_response_without_pointer_struct_layout() {
    let b = model::binding();
    let wire = b.encode(&model::reply(0).unwrap()).unwrap();
    let sl = model::SOURCE.len() as u32;
    let fl = 4;
    let rl = 3;
    let mr = 4;
    let wl = wire.len() as u32;
    let check = |wire: &[u8], wl: u32| unsafe {
        l400_dspf_response_v1_validate(
            model::SOURCE.as_ptr(),
            &sl,
            b"FORM".as_ptr(),
            &fl,
            b"ROW".as_ptr(),
            &rl,
            &mr,
            wire.as_ptr(),
            &wl,
        )
    };
    assert_eq!(check(&wire, wl), 0);
    let mut bad = wire.clone();
    bad[10] ^= 1;
    assert_eq!(check(&bad, wl), Status::InvalidRecord as u32);
    assert_eq!(check(&wire, 27), Status::InvalidRecord as u32);
    // A length beyond the binding capacity is rejected before a wire slice is made.
    let mut large = vec![0; b.max_bytes() + 1];
    large[..wire.len()].copy_from_slice(&wire);
    assert_eq!(check(&large, large.len() as u32), Status::Capacity as u32);
    let nil = std::ptr::null();
    assert_eq!(
        unsafe {
            l400_dspf_response_v1_validate(
                nil,
                &sl,
                b"FORM".as_ptr(),
                &fl,
                b"ROW".as_ptr(),
                &rl,
                &mr,
                wire.as_ptr(),
                &wl,
            )
        },
        Status::InvalidArgument as u32
    );
}

#[test]
fn direct_cobol_compatible_abi_accepts_explicit_no_subfile_and_attention() {
    let b = ResponseBinding::compile(model::SOURCE, "FORM", None).unwrap();
    let sl = model::SOURCE.len() as u32;
    let fl = 4;
    let rl = 0;
    let mr = 0;
    for mode in [1, 2] {
        let wire = b.encode(&model::reply(mode).unwrap()).unwrap();
        let wl = wire.len() as u32;
        assert_eq!(
            unsafe {
                l400_dspf_response_v1_validate(
                    model::SOURCE.as_ptr(),
                    &sl,
                    b"FORM".as_ptr(),
                    &fl,
                    std::ptr::null(),
                    &rl,
                    &mr,
                    wire.as_ptr(),
                    &wl,
                )
            },
            0
        );
    }
}
