//! Entry preparation only; real catalog authority/native producer covered by service fixtures.
use super::*;
fn printer() -> CatalogedPrinter {
    let model = crate::report_spool::tests::fixture().file;
    CatalogedPrinter {
        name: model.file().to_string(),
        id: "unit-fixture".into(),
        digest: crate::spool::digest(&model.manifest()),
        model,
    }
}
#[test]
fn invalid_structural_contract_never_enters_native_body() {
    let input = crate::report_spool::tests::fixture();
    let printer = printer();
    let mut bad = vec![];
    let mut p = input.plan.clone();
    p.size = PageSize::new(1, 132).unwrap();
    bad.push(p);
    let mut p = input.plan.clone();
    p.size = PageSize::new(6, 10).unwrap();
    bad.push(p);
    let mut p = input.plan.clone();
    p.detail = "ABSENT".into();
    bad.push(p);
    let mut p = input.plan.clone();
    p.total = Some("ABSENT".into());
    bad.push(p);
    let mut p = input.plan.clone();
    p.detail = "HEADER".into();
    bad.push(p);
    let mut p = input.plan.clone();
    p.total = None;
    bad.push(p);
    let mut p = input.plan.clone();
    p.sums[0].source = "ABSENT".into();
    bad.push(p);
    let mut p = input.plan.clone();
    p.sums[0].source = "NAME".into();
    bad.push(p);
    let mut p = input.plan.clone();
    p.sums[0].target = "QTYSUM".into();
    bad.push(p);
    let mut p = input.plan.clone();
    p.sums.pop();
    bad.push(p);
    let mut p = input.plan.clone();
    p.sums.push(p.sums[0].clone());
    bad.push(p);
    for plan in bad {
        let mut entered = false;
        assert!(
            printer
                .run_native(&plan, |_| {
                    entered = true;
                    0
                })
                .is_err()
        );
        assert!(!entered, "invalid plan entered native body: {plan:?}");
    }
}
#[test]
fn native_entry_sees_borrowed_abi_once_and_cannot_return_incomplete_output() {
    let input = crate::report_spool::tests::fixture();
    let printer = printer();
    let mut entered = 0;
    let result = printer.run_native(&input.plan, |context| {
        entered += 1;
        assert!(!context.is_null());
        assert_eq!(unsafe { (**context).abi_version }, 1);
        0 // Missing mandatory header is still a rendering/record failure.
    });
    assert_eq!(entered, 1);
    assert!(result.is_err());
}
#[test]
fn native_nonzero_is_reported_without_reentry_or_prepared_output() {
    let input = crate::report_spool::tests::fixture();
    let printer = printer();
    let mut entered = 0;
    let result = printer.run_native(&input.plan, |_| {
        entered += 1;
        19
    });
    assert_eq!(entered, 1);
    assert!(result.unwrap_err().to_string().contains("returned 19"));
}

#[test]
fn runtime_bundled_c_abi_collects_real_records_through_the_entry() {
    unsafe extern "C" {
        fn l400_prtf_record_v1(
            context: *const *const NativeContext,
            role: *const u32,
            record: *const u8,
            record_bytes: *const u32,
        ) -> u32;
    }
    let input = crate::report_spool::tests::fixture();
    let printer = printer();
    let report = printer
        .run_native(&input.plan, |context| {
            for (role, bytes) in [(1_u32, &input.header)]
                .into_iter()
                .chain(input.records.iter().map(|bytes| (2_u32, bytes)))
            {
                let length = bytes.len() as u32;
                let result =
                    unsafe { l400_prtf_record_v1(context, &role, bytes.as_ptr(), &length) };
                if result != 0 {
                    return 1;
                }
            }
            0
        })
        .unwrap();
    assert_eq!(report.text(), input.prepare().text());
    assert_eq!(report.totals()["NETSUM"], "9007199254740992.20");
    assert!(!report.attempted());
}

fn snapshot(model: &CompiledFile) -> Response {
    Response {
        version: crate::service::PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: "synthetic response; actual DDS model/manifest".into(),
        session: None,
        tables: vec![crate::service::ResultTable {
            columns: ["PRTF", "OBJID", "SHA256", "MANIFEST"]
                .map(String::from)
                .to_vec(),
            rows: vec![vec![
                Some(model.file().to_string()),
                Some("fixture-printer-id".into()),
                Some(crate::spool::digest(&model.manifest())),
                Some(String::from_utf8(model.manifest()).unwrap()),
            ]],
        }],
    }
}

#[test]
fn coherent_snapshot_of_another_printer_cannot_replace_the_requested_reference() {
    let source = crate::report_spool::tests::fixture().file;
    for (request, library, name) in [
        ("ORDAPP/REPORT", "OTHER", "REPORT"),
        ("ORDAPP/REPORT", "ORDAPP", "OTHER"),
        ("REPORT", "ORDAPP", "OTHER"),
    ] {
        let other = CompiledFile::compile(
            FileName::new(library, name).unwrap(),
            Kind::Printer,
            source.source(),
        )
        .unwrap();
        let mut calls = 0;
        let result = CatalogedPrinter::resolve_with(request, |args| {
            calls += 1;
            assert_eq!(
                args,
                &[format!("PRTF({})", crate::cl::quote_value(request))]
            );
            Ok(snapshot(&other))
        });
        assert_eq!(calls, 1);
        assert!(
            result.is_err(),
            "request {request} accepted coherent snapshot {}",
            other.file()
        );
    }
}

#[test]
fn snapshot_reference_matching_preserves_case_spaces_and_server_libl_selection() {
    let source = crate::report_spool::tests::fixture().file;
    for (request, library) in [
        ("ORDAPP/REPORT", "ORDAPP"),
        (" ordapp / report ", "ORDAPP"),
        (" report ", "ORDAPP"),
        ("REPORT", "OTHER"),
    ] {
        let model = CompiledFile::compile(
            FileName::new(library, "REPORT").unwrap(),
            Kind::Printer,
            source.source(),
        )
        .unwrap();
        let mut calls = 0;
        let printer = CatalogedPrinter::resolve_with(request, |args| {
            calls += 1;
            assert_eq!(
                args,
                &[format!("PRTF({})", crate::cl::quote_value(request))]
            );
            Ok(snapshot(&model))
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(printer.model().file(), model.file());
    }
}
