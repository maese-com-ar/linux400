#[path = "../../examples/support/record_demo.rs"]
mod demo;
use l400_prtf::{PageSize, ReportPlan, SumBinding, Values};
use l400_rpg_native_example::records;
unsafe extern "C" {
    fn l400_rpg_c_fixture(
        payload: *mut u8,
        capacity: u32,
        written: *mut u32,
        checks: *mut u32,
    ) -> u32;
}
#[test]
fn actual_c_caller_invokes_compiled_rpg_and_returns_renderable_typed_records() {
    // Retain the exported entry point when the C fixture is linked from an archive.
    std::hint::black_box(
        records::ordline_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    std::hint::black_box(
        l400_rpg_native_example::arithmetic::ordmath_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    std::hint::black_box(
        l400_rpg_native_example::empty::ordempty_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    std::hint::black_box(
        l400_rpg_native_example::smallint::ordsmall_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    let (display, printer) = demo::files().unwrap();
    let item = &display.records()["ITEM"];
    let detail = &printer.records()["DETAIL"];
    let required = 2 * (item.record_len() + detail.record_len());
    let mut payload = vec![0; required];
    let (mut written, mut checks) = (0, 0);
    // SAFETY: C writes only the bounded payload and disjoint aligned counters.
    let status = unsafe {
        l400_rpg_c_fixture(
            payload.as_mut_ptr(),
            payload.len() as u32,
            &mut written,
            &mut checks,
        )
    };
    assert_eq!(
        status, 0,
        "C assertion failed at line {status}; {checks} checks reached"
    );
    assert!(checks >= 80, "{checks}");
    assert_eq!(written as usize, required);
    let mut details = vec![];
    let mut rows = vec![];
    for i in 0..2 {
        details.push(
            detail
                .decode(&payload[i * detail.record_len()..(i + 1) * detail.record_len()])
                .unwrap(),
        );
        let start = 2 * detail.record_len() + i * item.record_len();
        let values = item
            .decode(&payload[start..start + item.record_len()])
            .unwrap();
        rows.push(l400_dspf::Record {
            id: values["ID"].clone(),
            values,
        });
    }
    assert_eq!(details[0]["AMOUNT"], "0.20");
    assert_eq!(details[1]["AMOUNT"], "9999999899000000.01");
    let mut screen = l400_dspf::Session::new(
        display.display().unwrap(),
        l400_dspf::DisplayPlan {
            size: l400_dspf::ScreenSize::new(27, 132).unwrap(),
            format: "BROWSE".into(),
            subfile: Some(l400_dspf::SubfilePlan {
                format: "ITEM".into(),
                first_line: 6,
                page_size: 1,
                capacity: 2,
            }),
        },
        Values::from([
            ("NAME".into(), "Same".into()),
            ("COUNT".into(), "2 C/RPG records".into()),
        ]),
        rows,
    )
    .unwrap();
    screen.event(l400_dspf::Event::PageDown).unwrap();
    assert_eq!(screen.render().pages, 2);
    let plan = ReportPlan {
        size: PageSize::new(4, 132).unwrap(),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
            SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
        ],
    };
    let report = l400_prtf::render(
        printer.printer().unwrap(),
        &plan,
        &Values::from([("QUERY".into(), "Same".into())]),
        &details,
    )
    .unwrap();
    assert_eq!(report.pages.len(), 2);
    assert_eq!(report.totals["QTYSUM"], "10000000001");
    assert_eq!(report.totals["NETSUM"], "9999999899000000.21");
    println!(
        "{checks} C assertions PASS; actual C -> compiled RPG -> typed DSPF/PRTF, 2 pages, NET9999999899000000.21"
    );
    // Keep the ordinary example fixture available as a separate declared oracle.
    let interpreted = demo::run().unwrap();
    assert_eq!(report.totals["NETSUM"], interpreted.net);
    assert_eq!(report.totals["QTYSUM"], interpreted.qty);
    assert_eq!(
        (screen.render().pages, report.pages.len()),
        (interpreted.screen_pages, interpreted.report_pages)
    );
    assert!(interpreted.rejected);
    assert_eq!(
        details
            .iter()
            .map(|d| d["NAME"].clone())
            .collect::<Vec<_>>(),
        interpreted.names
    );
}
