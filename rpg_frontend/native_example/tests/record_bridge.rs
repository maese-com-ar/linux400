use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::Program;
use l400_rpg_native_example::records;
unsafe extern "C" {
    fn l400_rpg_record_adapter_fixture(
        output: *mut u8,
        capacity: u32,
        written: *mut u32,
        checks: *mut u32,
    ) -> u32;
}
#[test]
fn generated_c_adapter_transfers_full_records_with_no_manual_field_mapping() {
    std::hint::black_box(
        records::ordline_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    let input = RecordBinding::compile(
        Kind::Display,
        include_str!("../../../examples/order_entry_memory/display.dds"),
        "ITEM",
    )
    .unwrap();
    let output = RecordBinding::compile(
        Kind::Printer,
        include_str!("../../../examples/order_entry_memory/report.dds"),
        "DETAIL",
    )
    .unwrap();
    let p = Program::compile(include_str!("../../examples/line_amount.rpgle")).unwrap();
    let i = p.bind_record("Item", &input).unwrap();
    let o = p.bind_record("Detail", &output).unwrap();
    let mut bytes = vec![0; 2 * output.record_len()];
    let (mut written, mut checks) = (0, 0);
    // SAFETY: C receives valid output storage and disjoint aligned counters.
    let status = unsafe {
        l400_rpg_record_adapter_fixture(
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            &mut written,
            &mut checks,
        )
    };
    assert_eq!(
        status, 0,
        "C fixture failed line {status} after {checks} checks"
    );
    assert!(checks >= 35);
    assert_eq!(written as usize, bytes.len());
    for (n, (price, qty, amount)) in [
        ("0.10", "1", "0.20"),
        ("999999.99", "9999999998", "9999999899000000.01"),
    ]
    .into_iter()
    .enumerate()
    {
        let row = l400_prtf::Values::from([
            ("ID".into(), format!("A{}", n + 1)),
            ("NAME".into(), "Same  ".into()),
            ("PRICE".into(), price.into()),
            ("QTY".into(), qty.into()),
            ("ACTIVE".into(), "Y".into()),
        ]);
        let record = input.encode(&row).unwrap();
        let expected = p
            .execute_records(&[(&i, &record)])
            .unwrap()
            .encode_record(&o)
            .unwrap();
        let actual = &bytes[n * output.record_len()..(n + 1) * output.record_len()];
        assert_eq!(actual, expected);
        assert_eq!(output.decode(actual).unwrap()["AMOUNT"], amount);
    }
    println!("PASS {checks} C record adapter checks, full byte parity with interpreter");
}
