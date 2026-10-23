use l400_prtf::DecimalType;
#[test]
fn descriptor_rejects_invalid_shapes_before_any_conversion() {
    for (p, s) in [(0, 0), (32, 0), (2, 3), (u32::MAX, u32::MAX)] {
        assert!(DecimalType::new(p, s).is_err());
    }
}
#[test]
fn shared_codec_roundtrips_full_precision_and_fraction_only_values() {
    for (p, s, text) in [
        (31, 2, "99999999999999999999999999999.99"),
        (1, 1, "-0.9"),
        (31, 31, "0.0000000000000000000000000000001"),
    ] {
        let d = DecimalType::new(p, s).unwrap();
        assert_eq!((d.precision(), d.scale()), (p, s));
        assert_eq!(d.encode(d.decode(text).unwrap()).unwrap(), text);
    }
}
#[test]
fn canonical_input_and_output_ranges_match_existing_decimal_contract() {
    let d = DecimalType::new(4, 2).unwrap();
    for text in ["01.00", "+1.00", "-0.00", "1.0", "100.00", "1e2"] {
        assert!(d.decode(text).is_err());
    }
    assert!(d.encode(10000).is_err());
    assert!(d.encode(i128::MIN).is_err());
    assert_eq!(d.encode(-123).unwrap(), "-1.23");
}
