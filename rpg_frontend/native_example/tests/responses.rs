#[path = "../../examples/support/response_build.rs"]
mod demo;
#[path = "../../../format_bindings/tests/response_native/model.rs"]
mod model;
use l400_rpg_frontend::{response::RowSelection, response_build::ResponseBuild};
use l400_rpg_native_example::dds_response;
#[test]
fn interpreted_and_actual_compiled_rpg_share_response_binding_and_records() {
    let (b, c) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let b = ResponseBuild::from_manifest(&b.manifest(), &c).unwrap();
    let native = dds_response::program().unwrap();
    let adapter = native
        .bind_response(b.adapter().binding(), "Reply", "Main", Some("Line"))
        .unwrap();
    for mode in 0..4 {
        for selection in [
            RowSelection::Selected,
            RowSelection::None,
            RowSelection::Index(0),
        ] {
            let wire = model::binding()
                .encode(&model::reply(mode).unwrap())
                .unwrap();
            let before = wire.clone();
            let interpreted = b
                .base()
                .program()
                .execute_response(b.adapter(), &wire, selection);
            let compiled = native.execute_response(&adapter, &wire, selection);
            match (interpreted, compiled) {
                (Ok(a), Ok(n)) => {
                    for name in b.base().program().variables() {
                        assert_eq!(a.text(&name).unwrap(), n.text(&name).unwrap());
                    }
                    assert_eq!(
                        a.encode_record(b.base().output_adapter()).unwrap(),
                        n.encode_record(b.base().output_adapter()).unwrap()
                    );
                }
                (Err(a), Err(n)) => assert_eq!(a, n),
                other => panic!("response parity differs: {other:?}"),
            }
            assert_eq!(wire, before);
        }
    }
}
unsafe extern "C" {
    fn l400_rpg_response_no_row_fixture(
        wire: *const u8,
        length: u32,
        selection: u32,
        out: *mut u8,
        capacity: u32,
        written: *mut u32,
        checks: *mut u32,
    ) -> u32;
    fn l400_rpg_response_fixture(
        wire: *const u8,
        length: u32,
        selection: u32,
        out: *mut u8,
        capacity: u32,
        written: *mut u32,
        checks: *mut u32,
    ) -> u32;
}
#[test]
fn main_only_native_c_response_header_is_compiled_and_uses_same_rpg_entry() {
    std::hint::black_box(
        dds_response::handle_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    let (b, c) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let b = ResponseBuild::compile(b.base().clone(), "Reply", None, &c).unwrap();
    let mut total = 0;
    for mode in [1, 2] {
        let wire = b
            .adapter()
            .binding()
            .encode(&model::reply(mode).unwrap())
            .unwrap();
        let expected = b
            .base()
            .program()
            .execute_response(b.adapter(), &wire, RowSelection::Selected)
            .unwrap()
            .encode_record(b.base().output_adapter())
            .unwrap();
        let mut out = vec![0; expected.len()];
        let (mut written, mut checks) = (0, 0);
        let status = unsafe {
            l400_rpg_response_no_row_fixture(
                wire.as_ptr(),
                wire.len() as u32,
                u32::MAX,
                out.as_mut_ptr(),
                out.len() as u32,
                &mut written,
                &mut checks,
            )
        };
        assert_eq!(status, 0, "C main-only line{status} after{checks} checks");
        assert_eq!(written as usize, expected.len());
        assert_eq!(out, expected);
        total += checks;
    }
    println!(
        "PASS {total} C main-only response bridge checks; CF/CA and aliasing with the same compiled RPG entry"
    );
}
#[test]
fn actual_c_generated_response_bridge_invokes_native_rpg_with_byte_parity() {
    std::hint::black_box(
        dds_response::handle_invoke
            as unsafe extern "C" fn(*const l400_rpg_frontend::native::c::Call) -> u32,
    );
    let (b, _) = demo::build(demo::SOURCE, demo::DISPLAY).unwrap();
    let mut checks_total = 0;
    for (mode, selection, raw) in [
        (0, RowSelection::Selected, u32::MAX),
        (0, RowSelection::None, 65535),
        (0, RowSelection::Index(0), 0),
        (1, RowSelection::Selected, u32::MAX),
        (2, RowSelection::Selected, u32::MAX),
        (3, RowSelection::Selected, u32::MAX),
    ] {
        let wire = model::binding()
            .encode(&model::reply(mode).unwrap())
            .unwrap();
        let expected = b
            .base()
            .program()
            .execute_response(b.adapter(), &wire, selection)
            .unwrap()
            .encode_record(b.base().output_adapter())
            .unwrap();
        let mut output = vec![0; expected.len()];
        let (mut written, mut checks) = (0, 0);
        let status = unsafe {
            l400_rpg_response_fixture(
                wire.as_ptr(),
                wire.len() as u32,
                raw,
                output.as_mut_ptr(),
                output.len() as u32,
                &mut written,
                &mut checks,
            )
        };
        assert_eq!(status, 0, "C fixture line{status} after{checks} checks");
        assert_eq!(written as usize, expected.len());
        assert_eq!(output, expected);
        assert!(checks >= 15);
        checks_total += checks;
    }
    println!(
        "PASS {checks_total} C response bridge checks; compiled RPG matches interpreter, CF17/18/CA12, explicit/selected/no row and aliasing"
    );
}
