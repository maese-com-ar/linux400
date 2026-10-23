//! Isolated native qualification fixture. No catalog, jobs, history or terminal.
#[cfg(test)]
#[path = "../../tests/validation_model.rs"]
mod model;
#[cfg(test)]
mod tests {
    use super::model;
    mod compiled {
        include!(concat!(env!("OUT_DIR"), "/validation.rs"));
    }
    pub(super) mod bad_target {
        include!(concat!(env!("OUT_DIR"), "/bad_target.rs"));
    }
    pub(super) mod program_error {
        include!(concat!(env!("OUT_DIR"), "/program_error.rs"));
    }
    use l400_dspf::{FunctionResponse, Outcome, Session, Target};
    use l400_format_bindings::response::validation::NativeValidator;
    use l400_rpg_frontend::Program;
    use std::ffi::{c_char, c_void};
    unsafe extern "C" {
        fn cob_init(argc: i32, argv: *mut *mut c_char);
        fn cob_tidy() -> i32;
        fn validate_c(
            wire: *const u8,
            len: *const u32,
            row: *const u32,
            out: *mut u8,
            cap: *const u32,
            written: *mut u32,
            context: *mut c_void,
        ) -> u32;
        fn validate__cob(
            wire: *const u8,
            len: *const u32,
            row: *const u32,
            out: *mut u8,
            cap: *const u32,
            written: *mut u32,
            context: *mut c_void,
        ) -> u32;
    }
    fn main_target() -> Target {
        Target::Field("AMOUNT".into())
    }
    fn row_target() -> Target {
        Target::Subfile {
            id: "A3".into(),
            field: "QTY".into(),
        }
    }
    fn lifecycle(
        mut run: impl FnMut(&mut Session<'_>, u8) -> Result<Outcome, l400_dspf::DisplayError>,
    ) {
        let definition = l400_dspf::parse(model::SOURCE).unwrap();
        let mut s = model::session(&definition);
        let Outcome::ValidationErrors(errors) = run(&mut s, 17).unwrap() else {
            panic!()
        };
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].target, main_target());
        assert_eq!(errors[1].target, row_target());
        assert_eq!(errors[1].message, "nonnegative");
        assert!(!s.render().closed);
        assert_eq!(s.render().page, 1);
        s.replace_input(&main_target(), "0.00").unwrap();
        let Outcome::ValidationErrors(errors) = run(&mut s, 17).unwrap() else {
            panic!()
        };
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].target, row_target());
        assert_eq!(s.render().page, 3);
        s.replace_input(&row_target(), "4").unwrap();
        let Outcome::Function(FunctionResponse {
            data: Some(data), ..
        }) = run(&mut s, 17).unwrap()
        else {
            panic!()
        };
        assert!(s.render().closed);
        assert!(s.render().errors.is_empty());
        assert_eq!(data.values["AMOUNT"], "0.00");
        assert_eq!(data.rows[2].values["QTY"], "4");
        assert_eq!(data.rows[0].values["QTY"], "1");
    }
    fn bypass(
        mut run: impl FnMut(&mut Session<'_>, u8) -> Result<Outcome, l400_dspf::DisplayError>,
    ) {
        let definition = l400_dspf::parse(model::SOURCE).unwrap();
        let mut s = model::session(&definition);
        s.replace_input(&row_target(), "bad").unwrap();
        assert!(matches!(
            run(&mut s, 17).unwrap(),
            Outcome::ValidationErrors(_)
        ));
        assert!(matches!(
            run(&mut s, 12).unwrap(),
            Outcome::Function(FunctionResponse { data: None, .. })
        ));
        assert!(s.render().closed);
    }
    #[test]
    fn c_and_gnucobol_real_callbacks_before_cf_close() {
        unsafe {
            cob_init(0, std::ptr::null_mut());
        }
        for callback in [
            validate_c as NativeValidator,
            validate__cob as NativeValidator,
        ] {
            let binding = model::binding();
            let mut counter = 0u32;
            lifecycle(|s, key| unsafe {
                binding.function_with_native(
                    s,
                    key,
                    Some(callback),
                    (&mut counter as *mut u32).cast(),
                )
            });
            assert_eq!(counter, 12); // principal + all 3 rows, for each of 3 CF attempts
            counter = 0;
            bypass(|s, key| unsafe {
                binding.function_with_native(
                    s,
                    key,
                    Some(callback),
                    (&mut counter as *mut u32).cast(),
                )
            });
            assert_eq!(counter, 0); // invalid typed draft and CA both bypass application
            let d = l400_dspf::parse(model::SOURCE).unwrap();
            let mut session = model::session(&d);
            let Outcome::Function(reply) = session.function_with(17, |_| Ok(vec![])).unwrap()
            else {
                panic!()
            };
            let wire = binding.response().encode(&reply).unwrap();
            for mode in 0..3 {
                let mut candidate = wire.clone();
                if mode == 1 {
                    candidate[10] = 90;
                }
                let length = candidate.len() as u32;
                let row = if mode == 2 { 65534 } else { 65535 };
                let capacity = binding.verdict().record_len() as u32 - u32::from(mode == 0);
                let mut output = vec![165; binding.verdict().record_len()];
                let old = output.clone();
                let mut written = 71;
                let status = unsafe {
                    callback(
                        candidate.as_ptr(),
                        &length,
                        &row,
                        output.as_mut_ptr(),
                        &capacity,
                        &mut written,
                        (&mut counter as *mut u32).cast(),
                    )
                };
                assert_eq!(status, if mode == 0 { 4 } else { 5 });
                assert_eq!(output, old);
                assert_eq!(written, 71);
            }
        }
        assert_eq!(unsafe { cob_tidy() }, 0);
    }
    #[test]
    fn interpreted_and_compiled_rpg_before_cf_close() {
        let source = include_str!("../../../rpg_frontend/examples/dds_validation.rpgle");
        let p = Program::compile(source).unwrap();
        let n = compiled::program().unwrap();
        let b = model::binding();
        let response = p
            .bind_response(b.response(), "Reply", "Main", Some("Line"))
            .unwrap();
        let adapter = p.bind_validation(&response, "Verdict").unwrap();
        lifecycle(|s, key| p.validate_function(&adapter, s, key));
        lifecycle(|s, key| n.validate_function(&adapter, s, key));
        bypass(|s, key| p.validate_function(&adapter, s, key));
        bypass(|s, key| n.validate_function(&adapter, s, key));
    }
}

#[cfg(test)]
mod negative_rpg {
    use super::{
        model,
        tests::{bad_target, program_error},
    };
    #[test]
    fn compiled_rpg_late_errors_never_apply_partial_results() {
        let b = model::binding();
        let d = l400_dspf::parse(model::SOURCE).unwrap();
        for p in [
            bad_target::program().unwrap(),
            program_error::program().unwrap(),
        ] {
            let response = p
                .bind_response(b.response(), "Reply", "Main", Some("Line"))
                .unwrap();
            let adapter = p.bind_validation(&response, "Verdict").unwrap();
            let mut s = model::session(&d);
            let before = s.render();
            assert!(p.validate_function(&adapter, &mut s, 17).is_err());
            assert_eq!(before, s.render());
        }
    }
}
