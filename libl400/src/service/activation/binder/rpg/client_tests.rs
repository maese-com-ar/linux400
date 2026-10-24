use super::*;
use l400_rpg_frontend::{
    Diagnostic,
    native::service::{ClientFrame, Dispatcher, NativeClient, Transfer},
    service_client::ClientProgram,
};
use std::collections::BTreeMap;
mod compiled_client {
    include!("client_native.inc");
}
fn procedures<S>(bound: &Service<S>, d: &Descriptor, client: &NativeClient) -> Vec<Procedure<S>> {
    client
        .imports()
        .iter()
        .map(|s| {
            bound
                .resolve(d.exports.iter().find(|e| e.name == s.name).unwrap())
                .unwrap()
        })
        .collect()
}
fn snapshot(f: &ClientFrame) -> Vec<String> {
    [
        "AMOUNT", "CALLS", "ECHOED", "FLAG", "FLIPPED", "NOTE", "POLICY", "RECEIPT", "RESULT",
        "SEEN",
    ]
    .iter()
    .map(|n| f.text(n).unwrap())
    .collect()
}
#[test]
fn dcl_pr_profile_rejects_undefined_contracts_conflicts_and_external_output_aliases() {
    let source = include_str!("client.rpgle");
    let p = ClientProgram::compile(source).unwrap();
    assert_eq!(
        p.emit_rust_module().unwrap(),
        include_str!("client_native.inc")
    );
    assert_eq!(p.imports(), compiled_client::program().unwrap().imports());
    assert!(Program::compile(source).is_err());
    for body in [
        "dcl-pr P; A int(5);B int(5);end-pr;dcl-s N int(5);P(N:N);",
        "dcl-pr P; A int(5);end-pr;P(1);",
        "dcl-pr P; A int(5) options(*nopass);end-pr;",
        "dcl-pr P extproc('OTHER');end-pr;",
        "dcl-pr P;A int(5) inz(0);end-pr;",
        "dcl-pr P;A int(5);A int(5);end-pr;",
        "dcl-pr P;end-pr;dcl-pr P;end-pr;",
        "dcl-pr P;end-pr;dcl-s P int(5);",
        "dcl-pr P;end-pr;dcl-proc P;end-proc;",
        "dcl-pr P;end-pr;Missing();",
        "dcl-pr P int(5);end-pr;P();",
        "dcl-pr P;end-pr;dcl-s N int(5);N=P();",
        "dcl-s N int(5);N=1;",
    ] {
        assert!(
            ClientProgram::compile(&format!("**free\n{body}")).is_err(),
            "{body}"
        );
    }
    assert!(
        ClientProgram::compile(
            "**free\ndcl-pr P;end-pr;dcl-s N int(5);P();dcl-proc Local;P();end-proc;"
        )
        .is_ok()
    );
}
#[test]
fn actual_native_rpg_consumer_calls_rpg_producers_and_retains_private_job_state() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let client = compiled_client::program().unwrap();
    let mut imports = Imports::new(
        &b,
        &o,
        &j,
        client.imports(),
        procedures(&bound, &d, &client),
    )
    .unwrap();
    for (total, calls) in [("9007199254740992.04", "2"), ("9007199254740992.05", "4")] {
        let mut frame = client
            .frame(&BTreeMap::new(), ExecutionLimits::default())
            .unwrap();
        client.execute_frame(&mut frame, &mut imports).unwrap();
        for (n, v) in [
            ("RESULT", total),
            ("SEEN", total),
            ("CALLS", calls),
            ("NOTE", "POSTED  "),
            ("RECEIPT", "8"),
            ("FLAG", "*ON"),
            ("POLICY", "0"),
            ("AMOUNT", "0.01"),
            ("ECHOED", "ECHO    "),
            ("FLIPPED", "*OFF"),
        ] {
            assert_eq!(frame.text(n).unwrap(), v, "{n}");
        }
    }
    let other = f.owner(1);
    let otherj = b.open(&other).unwrap();
    let otherbound = b.bind(&other, &otherj, "APP/COUNTER", &d).unwrap();
    let mut otherimports = Imports::new(
        &b,
        &other,
        &otherj,
        client.imports(),
        procedures(&otherbound, &d, &client),
    )
    .unwrap();
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    client.execute_frame(&mut frame, &mut otherimports).unwrap();
    assert_eq!(frame.text("RESULT").unwrap(), "9007199254740992.04");
    assert_eq!(frame.text("CALLS").unwrap(), "2");
    assert_eq!(b.close(&o, &j).unwrap().len(), 1);
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let before = snapshot(&frame);
    assert!(client.execute_frame(&mut frame, &mut imports).is_err());
    assert_eq!(snapshot(&frame), before);
}
#[test]
fn explicit_imports_fail_on_signature_or_job_mismatch_without_adopting_context() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let client = compiled_client::program().unwrap();
    for which in 0..5 {
        let mut bad = client.imports().to_vec();
        match which {
            0 => bad[0].parameters.swap(1, 2),
            1 => bad[0].result = Some(Kind::Integer16),
            2 => bad[0].parameters[1].passing = Passing::Value,
            3 => bad[0].parameters[0].kind = Kind::Packed(30, 2),
            _ => bad[0].parameters[0].name = "OTHER".into(),
        };
        assert!(Imports::new(&b, &o, &j, &bad, procedures(&bound, &d, &client)).is_err());
    }
    assert!(Imports::new(&b, &o, &j, client.imports(), vec![]).is_err());
    let other = f.owner(1);
    let otherj = b.open(&other).unwrap();
    let mut wrong = Imports::new(
        &b,
        &other,
        &otherj,
        client.imports(),
        procedures(&bound, &d, &client),
    )
    .unwrap();
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let before = snapshot(&frame);
    assert!(client.execute_frame(&mut frame, &mut wrong).is_err());
    assert_eq!(snapshot(&frame), before);
}
#[test]
fn native_provider_errors_and_denial_preserve_all_consumer_reference_cells() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let client = compiled_client::program().unwrap();
    let mut imports = Imports::new(
        &b,
        &o,
        &j,
        client.imports(),
        procedures(&bound, &d, &client),
    )
    .unwrap();
    let mut frame = client
        .frame(
            &[("POLICY".into(), "1".into())].into(),
            ExecutionLimits::default(),
        )
        .unwrap();
    let before = snapshot(&frame);
    assert!(client.execute_frame(&mut frame, &mut imports).is_err());
    assert_eq!(snapshot(&frame), before);
    let count = bound.resolve(&d.exports[2]).unwrap();
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("1"));
    f.rights("APP/COUNTER", L400Authority::Exclude);
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let before = snapshot(&frame);
    assert!(client.execute_frame(&mut frame, &mut imports).is_err());
    assert_eq!(snapshot(&frame), before);
    f.rights("APP/COUNTER", L400Authority::Use);
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("1"));
}
#[test]
fn malformed_response_and_missing_acceptance_never_commit_partial_native_caller_outputs() {
    struct Bad(u8);
    impl Dispatcher for Bad {
        fn invoke(
            &mut self,
            _: &Signature,
            _: &[String],
            accept: &mut dyn FnMut(Transfer) -> Result<(), Diagnostic>,
        ) -> Result<(), Diagnostic> {
            if self.0 == 3 {
                return Ok(());
            }
            let mut t = Transfer {
                values: vec![(1, "CHANGED ".into()), (2, "9".into()), (3, "*ON".into())],
                result: Some("9007199254740992.04".into()),
            };
            match self.0 {
                0 => t.values[1].1 = "40000".into(),
                1 => t.values.swap(0, 1),
                _ => t.result = Some("+1".into()),
            };
            accept(t)
        }
    }
    let client = compiled_client::program().unwrap();
    for n in 0..4 {
        let mut frame = client
            .frame(&BTreeMap::new(), ExecutionLimits::default())
            .unwrap();
        let before = snapshot(&frame);
        assert!(client.execute_frame(&mut frame, &mut Bad(n)).is_err());
        assert_eq!(snapshot(&frame), before);
    }
    let mut frame = client
        .frame(
            &BTreeMap::new(),
            ExecutionLimits {
                steps: 1,
                call_depth: 1,
            },
        )
        .unwrap();
    let before = snapshot(&frame);
    assert!(client.execute_frame(&mut frame, &mut Bad(3)).is_err());
    assert_eq!(snapshot(&frame), before);
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let other = compiled_client::program().unwrap();
    assert!(other.execute_frame(&mut frame, &mut Bad(3)).is_err());
}
#[cfg(feature = "native-service-c-tests")]
#[test]
fn actual_rpg_to_rpg_late_revocation_suppresses_response_and_keeps_prior_provider_effects() {
    use super::consumer::{REVOKE, Revoking};
    for policy in ["0", "1"] {
        let f = Fixture::new();
        let d = descriptor();
        let r = registry::<Revoking>(d.clone(), payload(), ExecutionLimits::default()).unwrap();
        std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
        let b = Binder::new(1, 1, vec![r]).unwrap();
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
        let client = compiled_client::program().unwrap();
        let mut imports = Imports::new(
            &b,
            &o,
            &j,
            client.imports(),
            procedures(&bound, &d, &client),
        )
        .unwrap();
        REVOKE.with_borrow_mut(|c| {
            *c = Some((
                f.root.path().join("APP/COUNTER"),
                o.identity.profile.clone(),
            ))
        });
        let mut frame = client
            .frame(
                &[("POLICY".into(), policy.into())].into(),
                ExecutionLimits::default(),
            )
            .unwrap();
        let before = snapshot(&frame);
        let error = client.execute_frame(&mut frame, &mut imports).unwrap_err();
        assert!(error.message.contains("denied"));
        assert_eq!(snapshot(&frame), before);
        REVOKE.with_borrow_mut(|c| *c = None);
        f.rights("APP/COUNTER", L400Authority::Use);
        let count = bound.resolve(&d.exports[2]).unwrap();
        assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("1"));
        let read = bound.resolve(&d.exports[1]).unwrap();
        assert_eq!(
            call(&b, &o, &j, &read, &[]).result.as_deref(),
            Some("9007199254740992.04")
        );
    }
}

#[test]
fn forwarded_internal_aliases_are_rejected_before_external_dispatch() {
    mod alias {
        include!("alias_client_native.inc");
    }
    struct Never(usize);
    impl Dispatcher for Never {
        fn invoke(
            &mut self,
            _: &Signature,
            _: &[String],
            _: &mut dyn FnMut(Transfer) -> Result<(), Diagnostic>,
        ) -> Result<(), Diagnostic> {
            self.0 += 1;
            Err(Diagnostic {
                line: 1,
                column: 1,
                message: "must not dispatch".into(),
            })
        }
    }
    let source = ClientProgram::compile(include_str!("alias_client.rpgle")).unwrap();
    assert_eq!(
        source.emit_rust_module().unwrap(),
        include_str!("alias_client_native.inc")
    );
    let client = alias::program().unwrap();
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let mut never = Never(0);
    let error = client.execute_frame(&mut frame, &mut never).unwrap_err();
    assert!(error.message.contains("alias"));
    assert_eq!(never.0, 0);
    assert_eq!(frame.text("N").unwrap(), "1");
}
