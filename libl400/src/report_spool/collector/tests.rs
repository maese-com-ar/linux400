use super::*;
#[test]
fn sequential_rust_records_finish_the_same_exact_report() {
    let input = crate::report_spool::tests::fixture();
    let mut collector = ReportCollector::new(&input.file, &input.plan).unwrap();
    collector.push(RecordRole::Header, &input.header).unwrap();
    for row in &input.records {
        collector.push(RecordRole::Detail, row).unwrap();
    }
    let report = collector.finish().unwrap();
    assert_eq!(report.text(), input.prepare().text());
}
#[test]
fn invalid_late_record_or_duplicate_header_poison_earlier_valid_records() {
    for duplicate in [false, true] {
        let input = crate::report_spool::tests::fixture();
        let mut collector = ReportCollector::new(&input.file, &input.plan).unwrap();
        collector.push(RecordRole::Header, &input.header).unwrap();
        collector
            .push(RecordRole::Detail, &input.records[0])
            .unwrap();
        if duplicate {
            assert!(collector.push(RecordRole::Header, &input.header).is_err());
        } else {
            let mut bad = input.records[1].clone();
            bad.push(0);
            assert!(collector.push(RecordRole::Detail, &bad).is_err());
        }
        assert!(collector.finish().is_err());
    }
}
#[test]
fn failed_native_producer_cannot_finish_or_resume_with_another_context() {
    let input = crate::report_spool::tests::fixture();
    let mut collector = ReportCollector::new(&input.file, &input.plan).unwrap();
    assert!(collector.with_native(|_| 7).is_err());
    assert!(
        collector
            .with_native(|_| panic!("no second invocation"))
            .is_err()
    );
    assert!(collector.finish().is_err());
}
