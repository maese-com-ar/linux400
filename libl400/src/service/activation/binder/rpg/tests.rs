use super::*;
use crate::{auth::L400Authority, service::activation::tests::Fixture};
use l400_rpg_frontend::Program;
mod compiled {
    include!("provider_native.inc");
}
const EXPORTS: &[&str] = &["POST", "READ", "COUNTER", "ECHO", "FLIP", "TOUCH", "SPIN"];
fn descriptor() -> Descriptor {
    let exports = compiled::Service::signatures()
        .iter()
        .map(|s| Export {
            name: s.name.clone(),
            native_symbol: format!("rpg_{}_v1", s.name.to_ascii_lowercase()),
            semantic_version: 1,
            parameters: s
                .parameters
                .iter()
                .map(|p| Parameter {
                    name: p.name.clone(),
                    scalar: scalar(p.kind),
                    mode: match p.passing {
                        Passing::Reference => Mode::CopyInOut,
                        _ => Mode::Value,
                    },
                })
                .collect(),
            result: s.result.map(scalar),
            context: "none".into(),
        })
        .collect();
    Descriptor::local(
        "RPGLEDGER".into(),
        "rpg-free1-native-procedure-v1".into(),
        exports,
    )
}
fn payload() -> Vec<u8> {
    let mut v = include_bytes!("provider.rpgle").to_vec();
    v.extend(include_bytes!("provider_native.inc"));
    v
}
fn setup() -> (Fixture, Binder<Provider<compiled::Service>>, Descriptor) {
    let f = Fixture::new();
    let d = descriptor();
    let r =
        registry::<compiled::Service>(d.clone(), payload(), ExecutionLimits::default()).unwrap();
    std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
    (f, Binder::new(2, 2, vec![r]).unwrap(), d)
}
fn call<S>(b: &Binder<S>, o: &Owner, j: &Job<S>, p: &Procedure<S>, inputs: &[&str]) -> Reply {
    let mut bytes = [165; 2048];
    let n = b.invoke(o, j, p, inputs, &mut bytes).unwrap();
    assert!(bytes[n..].iter().all(|b| *b == 165));
    p.decode_reply(&bytes[..n]).unwrap()
}
fn post_input(policy: &str) -> [&str; 5] {
    ["0.01", "before  ", "0", "*OFF", policy]
}
#[test]
fn actual_rpg_procedure_module_is_reproducible_and_never_runs_main_or_ast() {
    let p = Program::compile(include_str!("provider.rpgle")).unwrap();
    assert_eq!(
        p.emit_service_module(EXPORTS).unwrap(),
        include_str!("provider_native.inc")
    );
    assert!(!include_str!("provider_native.inc").contains("main_body"));
    assert!(p.emit_service_module(&[]).is_err());
    assert!(p.emit_service_module(&["MISSING"]).is_err());
    assert!(p.emit_service_module(&["POST", "post"]).is_err());
    let main = Program::compile("**free\ndcl-s N int(5);N=1;dcl-proc P;end-proc;").unwrap();
    assert!(main.emit_service_module(&["P"]).is_err());
    assert!(p.emit_service_module(&["TOTAL"]).is_err());
    for s in compiled::Service::signatures() {
        s.validate().unwrap();
    }
}
#[test]
fn native_procedures_preserve_exact_decimal_residence_fresh_locals_and_typed_returns() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    for expected in ["9007199254740992.04", "9007199254740992.05"] {
        let r = call(&b, &o, &j, &post, &post_input("0"));
        assert_eq!(r.result.as_deref(), Some(expected));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*ON".into())]
        );
    }
    let count = bound.resolve(&d.exports[2]).unwrap();
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("2"));
    let other = f.owner(1);
    let otherj = b.open(&other).unwrap();
    let p = b
        .bind(&other, &otherj, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert_eq!(
        call(&b, &other, &otherj, &p, &post_input("0"))
            .result
            .as_deref(),
        Some("9007199254740992.04")
    );
    let echo = bound.resolve(&d.exports[3]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &echo, &["unchange"]).result.as_deref(),
        Some("ECHO    ")
    );
    let flip = bound.resolve(&d.exports[4]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &flip, &["*ON"]).result.as_deref(),
        Some("*OFF")
    );
    let touch = bound.resolve(&d.exports[5]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &touch, &[]),
        Reply {
            values: vec![],
            result: None
        }
    );
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("3"));
    assert_eq!(b.close(&o, &j).unwrap().len(), 1);
    assert!(matches!(
        b.invoke(&o, &j, &post, &post_input("0"), &mut [165; 2048]),
        Err(Error::Closed)
    ));
}
#[test]
fn mismatched_formals_modes_dimensions_order_result_and_noncanonical_inputs_fail() {
    let d = descriptor();
    for which in 0..7 {
        let mut bad = d.clone();
        let e = &mut bad.exports[0];
        match which {
            0 => e.parameters[1].mode = Mode::CopyOut,
            1 => e.parameters[4].mode = Mode::CopyInOut,
            2 => {
                e.parameters[0].scalar = Scalar::Decimal {
                    precision: 30,
                    scale: 2,
                }
            }
            3 => e.parameters.swap(1, 2),
            4 => e.result = Some(Scalar::Int16),
            5 => e.name = "WRONG".into(),
            _ => {
                e.parameters[0].name = "WRONG".into();
            }
        }
        assert!(registry::<compiled::Service>(bad, payload(), ExecutionLimits::default()).is_err());
    }
    let mut native = compiled::Service::create().unwrap();
    let sig = compiled::Service::signatures()[0].clone();
    for input in [
        ["+0.01", "before  ", "0", "*OFF", "0"],
        ["0.01", "short", "0", "*OFF", "0"],
        ["0.01", "before  ", "00", "*OFF", "0"],
        ["0.01", "before  ", "0", "on", "0"],
    ] {
        assert!(
            native
                .invoke(&sig, &input, ExecutionLimits::default())
                .is_err()
        );
    }
    let mut wrong = sig.clone();
    wrong.parameters.swap(1, 2);
    assert!(
        native
            .invoke(&wrong, &post_input("0"), ExecutionLimits::default())
            .is_err()
    );
    assert!(
        native
            .invoke(&sig, &["0.01"], ExecutionLimits::default())
            .is_err()
    );
    let counter = compiled::Service::signatures()[2].clone();
    assert_eq!(
        native
            .invoke(&counter, &[], ExecutionLimits::default())
            .unwrap()
            .result
            .as_deref(),
        Some("0")
    );
}
#[test]
fn provider_error_and_budget_exhaustion_keep_native_effects_without_partial_copyout() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    let count = bound.resolve(&d.exports[2]).unwrap();
    let mut out = [165; 2048];
    assert!(matches!(
        b.invoke(&o, &j, &post, &post_input("1"), &mut out),
        Err(Error::Provider(_))
    ));
    assert!(out.iter().all(|b| *b == 165));
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("1"));
    let read = bound.resolve(&d.exports[1]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.04")
    );
    let mut service = compiled::Service::create().unwrap();
    let signatures = compiled::Service::signatures();
    assert!(
        service
            .invoke(
                &signatures[6],
                &[],
                ExecutionLimits {
                    steps: 8,
                    call_depth: 2
                }
            )
            .is_err()
    );
    assert_ne!(
        service
            .invoke(&signatures[2], &[], ExecutionLimits::default())
            .unwrap()
            .result
            .as_deref(),
        Some("0")
    );
}
#[test]
fn revocation_before_entry_blocks_native_work_and_new_version_starts_private_state() {
    let (f, b, d) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    f.rights("APP/COUNTER", L400Authority::Exclude);
    let mut out = [165; 2048];
    assert!(matches!(
        b.invoke(&o, &j, &post, &post_input("0"), &mut out),
        Err(Error::Denied)
    ));
    assert!(out.iter().all(|b| *b == 165));
    f.rights("APP/COUNTER", L400Authority::Use);
    let count = bound.resolve(&d.exports[2]).unwrap();
    assert_eq!(call(&b, &o, &j, &count, &[]).result.as_deref(), Some("0"));
    call(&b, &o, &j, &post, &post_input("0"));
    let mut next = d.clone();
    next.producer = "rpg-free1-native-procedure-v2".into();
    let r =
        registry::<compiled::Service>(next.clone(), payload(), ExecutionLimits::default()).unwrap();
    std::fs::write(f.root.path().join("APP/COUNTER"), r.artifact().unwrap()).unwrap();
    assert!(b.invoke(&o, &j, &post, &post_input("0"), &mut out).is_err());
    let fresh = Binder::new(2, 2, vec![r]).unwrap();
    let newj = fresh.open(&o).unwrap();
    let p = fresh
        .bind(&o, &newj, "APP/COUNTER", &next)
        .unwrap()
        .resolve(&next.exports[2])
        .unwrap();
    assert_eq!(
        call(&fresh, &o, &newj, &p, &[]).result.as_deref(),
        Some("0")
    );
}
#[test]
#[ignore = "Explicit fixture header generation, not qualification"]
fn emit_c_header() {
    let dir = std::env::var("L400_SERVICE_C_HEADER_DIR").unwrap();
    std::fs::write(
        std::path::Path::new(&dir).join("rpg_post.h"),
        descriptor().exports[0].c_header("rpg_post").unwrap(),
    )
    .unwrap();
}
#[cfg(feature = "native-service-c-tests")]
#[path = "consumer.rs"]
mod consumer;

#[path = "client_tests.rs"]
mod client;
