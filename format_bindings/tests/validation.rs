mod validation_model;
use l400_dspf::{FieldError, FunctionResponse, Outcome, Target};
use l400_format_bindings::response::validation::{MAIN_CONTEXT, NativeValidator};
use l400_format_bindings::{BindingError, Status};
use validation_model::*;
fn main_target() -> Target {
    Target::Field("AMOUNT".into())
}
fn row_target() -> Target {
    Target::Subfile {
        id: "A3".into(),
        field: "QTY".into(),
    }
}
fn candidate() -> Vec<u8> {
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    let Outcome::Function(r) = s.function_with(17, |_| Ok(vec![])).unwrap() else {
        panic!()
    };
    binding().response().encode(&r).unwrap()
}
#[test]
fn explicit_accept_and_full_256_byte_message() {
    let b = binding();
    let c = candidate();
    assert_eq!(
        b.decode(&c, MAIN_CONTEXT, &b.encode(None).unwrap())
            .unwrap(),
        None
    );
    let message = "M".repeat(255) + " ";
    let v = b.encode(Some(("QTY", &message))).unwrap();
    assert_eq!(
        b.decode(&c, 2, &v).unwrap(),
        Some(FieldError {
            target: row_target(),
            message
        })
    );
}
#[test]
fn malformed_or_wrong_context_is_never_acceptance() {
    let b = binding();
    let c = candidate();
    for field in ["TITLE", "MISSING", "QTY"] {
        assert!(
            b.decode(&c, MAIN_CONTEXT, &b.encode(Some((field, "bad"))).unwrap())
                .is_err()
        );
    }
    assert!(b.decode(&c, 3, &b.encode(None).unwrap()).is_err());
    for wire in [
        vec![],
        vec![0; b.verdict().record_len()],
        b.encode(None).unwrap()[1..].into(),
    ] {
        assert!(b.decode(&c, MAIN_CONTEXT, &wire).is_err());
    }
    let mut bad = b.verdict().decode(&b.encode(None).unwrap()).unwrap();
    for (key, value) in [
        ("REJECT", "2"),
        ("FIELDLEN", "00"),
        ("FIELD", "X         "),
        ("MSGLEN", "257"),
    ] {
        let old = bad.insert(key.into(), value.into()).unwrap();
        assert!(
            b.verdict()
                .encode(&bad)
                .and_then(|wire| b.decode(&c, MAIN_CONTEXT, &wire))
                .is_err()
        );
        bad.insert(key.into(), old);
    }
}
#[test]
fn bad_padding_lengths_and_missing_message_are_rejected() {
    let b = binding();
    let c = candidate();
    let original = b
        .verdict()
        .decode(&b.encode(Some(("AMOUNT", "bad"))).unwrap())
        .unwrap();
    for (key, value) in [
        ("MESSAGE2", "X"),
        ("FIELDLEN", "1"),
        ("MSGLEN", "0"),
        ("REJECT", "0"),
        ("FIELD", "AMOUNT"),
    ] {
        let mut v = original.clone();
        v.insert(key.into(), value.into());
        assert!(
            b.decode(&c, MAIN_CONTEXT, &b.verdict().encode(&v).unwrap())
                .is_err()
        );
    }
    for (field, msg) in [
        ("", "bad"),
        ("amount", "bad"),
        ("AMOUNT", ""),
        ("AMOUNT", "\n"),
    ] {
        assert!(b.encode(Some((field, msg))).is_err());
    }
    assert!(b.encode(Some(("AMOUNT", &"X".repeat(257)))).is_err());
}
#[test]
fn complete_multifield_result_preserves_drafts_and_focuses_offpage() {
    let b = binding();
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    let mut calls = vec![];
    let out = b
        .function_with(&mut s, 17, |_, row| {
            calls.push(row);
            b.encode(match row {
                MAIN_CONTEXT => Some(("AMOUNT", "nonnegative")),
                2 => Some(("QTY", "nonnegative")),
                _ => None,
            })
        })
        .unwrap();
    assert!(matches!(out,Outcome::ValidationErrors(ref e) if e.len()==2));
    assert_eq!(calls, vec![65535, 0, 1, 2]);
    assert!(!s.render().closed);
    assert_eq!(s.render().page, 1);
    assert_eq!(s.render().errors[0].target, main_target());
    s.replace_input(&main_target(), "0.00").unwrap();
    b.function_with(&mut s, 17, |_, row| {
        b.encode((row == 2).then_some(("QTY", "nonnegative")))
    })
    .unwrap();
    assert_eq!(s.render().page, 3);
    assert_eq!(s.render().selected_id.as_deref(), Some("A3"));
    s.replace_input(&row_target(), "4").unwrap();
    let Outcome::Function(FunctionResponse {
        data: Some(data), ..
    }) = b.function_with(&mut s, 17, |_, _| b.encode(None)).unwrap()
    else {
        panic!()
    };
    assert!(s.render().closed);
    assert!(s.render().errors.is_empty());
    assert_eq!(data.values["AMOUNT"], "0.00");
    assert_eq!(data.rows[2].values["QTY"], "4");
}
#[test]
fn later_failure_applies_no_partial_errors_or_focus() {
    let b = binding();
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    b.function_with(&mut s, 17, |_, row| {
        b.encode((row == 2).then_some(("QTY", "old error")))
    })
    .unwrap();
    let before = s.render();
    let result = b.function_with(&mut s, 17, |_, row| {
        if row == 2 {
            Ok(vec![0])
        } else {
            b.encode((row == MAIN_CONTEXT).then_some(("AMOUNT", "new error")))
        }
    });
    assert!(result.is_err());
    assert_eq!(s.render(), before);
    let result = b.function_with(&mut s, 17, |_, row| {
        if row == 2 {
            Err(BindingError {
                status: Status::Internal,
                field: None,
                message: "application failure".into(),
            })
        } else {
            b.encode(None)
        }
    });
    assert!(result.is_err());
    assert_eq!(s.render(), before);
}
#[test]
fn typed_validation_and_ca_do_not_call_application() {
    let b = binding();
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    s.replace_input(&row_target(), "bad").unwrap();
    let mut calls = 0;
    assert!(matches!(
        b.function_with(&mut s, 17, |_, _| {
            calls += 1;
            b.encode(None)
        })
        .unwrap(),
        Outcome::ValidationErrors(_)
    ));
    assert_eq!(calls, 0);
    assert!(matches!(
        b.function_with(&mut s, 12, |_, _| {
            calls += 1;
            b.encode(None)
        })
        .unwrap(),
        Outcome::Function(FunctionResponse { data: None, .. })
    ));
    assert_eq!(calls, 0);
    assert!(s.render().closed);
    assert!(b.function_with(&mut s, 17, |_, _| panic!()).is_err());
}
#[test]
fn binding_mismatch_or_undeclared_key_never_runs_application() {
    let b = binding();
    let d = l400_dspf::parse(&SOURCE.replace("CF17(91", "CF17(90")).unwrap();
    let mut s = session(&d);
    let before = s.render();
    assert!(b.function_with(&mut s, 17, |_, _| panic!()).is_err());
    assert_eq!(s.render(), before);
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    assert!(b.function_with(&mut s, 19, |_, _| panic!()).is_err());
    assert!(!s.render().closed);
}
unsafe extern "C" fn broken(
    _: *const u8,
    _: *const u32,
    row: *const u32,
    out: *mut u8,
    cap: *const u32,
    written: *mut u32,
    context: *mut std::ffi::c_void,
) -> u32 {
    let mode = unsafe { *(context as *const u32) };
    unsafe {
        std::ptr::write_bytes(out, 165, *cap as usize);
        *written = if mode == 1 { *cap + 1 } else { 1 };
    }
    if mode == 2 {
        999
    } else if mode == 3 && unsafe { *row } == 2 {
        5
    } else {
        0
    }
}
#[test]
fn native_status_and_written_length_never_close_or_mutate() {
    let b = binding();
    let d = l400_dspf::parse(SOURCE).unwrap();
    for mut mode in 0..4u32 {
        let mut s = session(&d);
        let before = s.render();
        assert!(
            unsafe {
                b.function_with_native(
                    &mut s,
                    17,
                    Some(broken as NativeValidator),
                    (&mut mode as *mut u32).cast(),
                )
            }
            .is_err()
        );
        assert_eq!(s.render(), before);
    }
    let mut s = session(&d);
    assert!(unsafe { b.function_with_native(&mut s, 17, None, std::ptr::null_mut()) }.is_err());
    assert!(unsafe { b.function_with_native(&mut s, 12, None, std::ptr::null_mut()) }.is_ok());
}

#[test]
fn no_subfile_and_empty_subfile_have_explicit_main_verdict() {
    use l400_dspf::{DisplayPlan, ScreenSize, Values};
    use l400_format_bindings::{ResponseBinding, ValidationBinding};
    let d = l400_dspf::parse(SOURCE).unwrap();
    let b = ValidationBinding::new(&ResponseBinding::compile(SOURCE, "FORM", None).unwrap());
    let mut s = l400_dspf::Session::new(
        &d,
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: None,
        },
        Values::from([
            ("TITLE".into(), "Fixture".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        vec![],
    )
    .unwrap();
    let mut calls = vec![];
    assert!(matches!(
        b.function_with(&mut s, 18, |wire, row| {
            calls.push(row);
            let r = b.response().decode(wire)?;
            assert!(r.data.unwrap().rows.is_empty());
            b.encode(None)
        })
        .unwrap(),
        Outcome::Function(_)
    ));
    assert_eq!(calls, vec![MAIN_CONTEXT]);
    let b = binding();
    let mut s = l400_dspf::Session::new(
        &d,
        DisplayPlan {
            size: ScreenSize::new(24, 80).unwrap(),
            format: "FORM".into(),
            subfile: Some(l400_dspf::SubfilePlan {
                format: "ROW".into(),
                first_line: 6,
                page_size: 1,
                capacity: 4,
            }),
        },
        Values::from([
            ("TITLE".into(), "Fixture".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        vec![],
    )
    .unwrap();
    let mut calls = 0;
    b.function_with(&mut s, 18, |_, row| {
        calls += 1;
        assert_eq!(row, MAIN_CONTEXT);
        b.encode(None)
    })
    .unwrap();
    assert_eq!(calls, 1);
}
#[test]
fn changed_field_type_or_capacity_fails_before_application() {
    let b = binding();
    let d = l400_dspf::parse(&SOURCE.replace("AMOUNT        18S", "AMOUNT        17S")).unwrap();
    let mut s = session(&d);
    let before = s.render();
    assert!(b.function_with(&mut s, 17, |_, _| panic!()).is_err());
    assert_eq!(before, s.render());
    let d = l400_dspf::parse(SOURCE).unwrap();
    let mut s = session(&d);
    let mismatched = l400_format_bindings::ValidationBinding::new(
        &l400_format_bindings::ResponseBinding::compile(SOURCE, "FORM", Some(("ROW", 3))).unwrap(),
    );
    assert!(
        mismatched
            .function_with(&mut s, 17, |_, _| panic!())
            .is_err()
    );
}
