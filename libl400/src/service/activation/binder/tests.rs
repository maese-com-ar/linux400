use super::*;
use crate::{auth::L400Authority, service::activation::tests::Fixture};
use std::fs;
include!("native_counter.rs");
const SOURCE: &[u8] = include_bytes!("native_counter.rs");
fn decimal() -> Scalar {
    Scalar::Decimal {
        precision: 31,
        scale: 2,
    }
}
fn post_contract() -> Export {
    Export {
        name: "POST".into(),
        native_symbol: "fixture_post_v1".into(),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "AMOUNT".into(),
                mode: Mode::Value,
                scalar: decimal(),
            },
            Parameter {
                name: "NOTE".into(),
                mode: Mode::CopyInOut,
                scalar: Scalar::Character { length: 8 },
            },
            Parameter {
                name: "RECEIPT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Int16,
            },
        ],
        result: Some(decimal()),
        context: "none".into(),
    }
}
fn descriptor() -> Descriptor {
    Descriptor::local(
        "LEDGER".into(),
        "fixture-rust-static-1".into(),
        vec![
            post_contract(),
            Export {
                name: "READ".into(),
                native_symbol: "fixture_read_v1".into(),
                semantic_version: 1,
                parameters: vec![],
                result: Some(decimal()),
                context: "none".into(),
            },
        ],
    )
}
fn registry() -> Registry<Counter> {
    let d = descriptor();
    let exports = vec![
        LinkedExport {
            contract: d.exports[0].clone(),
            entry: post,
        },
        LinkedExport {
            contract: d.exports[1].clone(),
            entry: read,
        },
    ];
    Registry::new(d, SOURCE.into(), exports, create).unwrap()
}
fn install(f: &Fixture, artifact: &[u8]) {
    fs::write(f.root.path().join("APP/COUNTER"), artifact).unwrap();
}
fn setup() -> (Fixture, Binder<Counter>) {
    let f = Fixture::new();
    let r = registry();
    install(&f, &r.artifact().unwrap());
    (f, Binder::new(2, 2, vec![r]).unwrap())
}
fn call(
    b: &Binder<Counter>,
    o: &Owner,
    j: &Job<Counter>,
    p: &Procedure<Counter>,
    input: &[&str],
) -> Reply {
    let mut bytes = [165; 1024];
    let n = b.invoke(o, j, p, input, &mut bytes).unwrap();
    assert!(bytes[n..].iter().all(|b| *b == 165));
    p.decode_reply(&bytes[..n]).unwrap()
}
#[test]
fn actual_native_exports_share_resident_state_formal_copyback_and_exact_return() {
    let (f, b) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = s.resolve(&d.exports[0]).unwrap();
    let read = s.resolve(&d.exports[1]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &post, &["0.01", "first   "]),
        Reply {
            values: vec![(1, "FIRST   ".into()), (2, "1".into())],
            result: Some("9007199254740992.04".into())
        }
    );
    assert_eq!(
        call(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.04")
    );
    let again = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert_eq!(
        call(&b, &o, &j, &again, &["0.01", "next    "]).values[1],
        (2, "2".into())
    );
    let other = f.owner(1);
    let other_job = b.open(&other).unwrap();
    let other_call = b
        .bind(&other, &other_job, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert_eq!(
        call(&b, &other, &other_job, &other_call, &["0.01", "other   "]).values[1],
        (2, "1".into())
    );
    assert_eq!(b.close(&o, &j).unwrap()[0].count, 2);
    assert!(matches!(
        b.invoke(&o, &j, &post, &[], &mut [165; 20]),
        Err(Error::Invalid(_))
    ));
}
#[test]
fn full_import_and_formal_signatures_reject_every_incompatible_dimension() {
    let (f, b) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let mut changes = Vec::new();
    let original = d.exports[0].clone();
    let mut e = original.clone();
    e.name = "MISSING".into();
    changes.push(e);
    let mut e = original.clone();
    e.native_symbol = "other_symbol".into();
    changes.push(e);
    let mut e = original.clone();
    e.semantic_version = 2;
    changes.push(e);
    let mut e = original.clone();
    e.parameters.swap(0, 1);
    changes.push(e);
    let mut e = original.clone();
    e.parameters[1].mode = Mode::CopyOut;
    changes.push(e);
    let mut e = original.clone();
    e.parameters[0].scalar = Scalar::Decimal {
        precision: 30,
        scale: 2,
    };
    changes.push(e);
    let mut e = original.clone();
    e.parameters[1].scalar = Scalar::Character { length: 9 };
    changes.push(e);
    let mut e = original.clone();
    e.parameters[0].name = "RENAMED".into();
    changes.push(e);
    let mut e = original.clone();
    e.result = None;
    changes.push(e);
    let mut e = original.clone();
    e.context = "sql".into();
    changes.push(e);
    for e in changes {
        assert!(s.resolve(&e).is_err());
    }
    let mut other = d.clone();
    other.producer = "different-build".into();
    assert!(b.bind(&o, &j, "APP/COUNTER", &other).is_err());
    let mut other = d.clone();
    other.exports.swap(0, 1);
    assert!(b.bind(&o, &j, "APP/COUNTER", &other).is_err());
    let mut other = d.clone();
    other.abi = "l400-unknown".into();
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.target.pointer_bits = if usize::BITS == 64 { 32 } else { 64 };
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.target.environment = "alien-libc".into();
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.target.operating_system = "alien-os".into();
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.target.architecture = "alien-arch".into();
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.target.endian = "alien-endian".into();
    assert!(other.validate().is_err());
    let mut other = d.clone();
    other.descriptor_version = 2;
    assert!(other.validate().is_err());
    assert_ne!(
        d.exports[0].signature().unwrap(),
        d.exports[1].signature().unwrap()
    );
}
#[test]
fn artifact_integrity_full_payload_and_registry_association_are_required() {
    let (f, b) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let valid = registry().artifact().unwrap();
    let decoded = Artifact::decode(&valid).unwrap();
    assert_eq!(decoded.descriptor(), &d);
    assert_eq!(decoded.payload(), SOURCE);
    let mut corrupt = valid.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    install(&f, &corrupt);
    assert!(b.bind(&o, &j, "APP/COUNTER", &d).is_err());
    let unregistered = Artifact::encode(&d, b"not the linked source").unwrap();
    install(&f, &unregistered);
    assert!(matches!(
        b.bind(&o, &j, "APP/COUNTER", &d),
        Err(Error::Invalid(_))
    ));
    for bytes in [b"\x7fELFdynamic".to_vec(), valid[..15].to_vec(), {
        let mut v = valid.clone();
        v[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        v
    }] {
        assert!(Artifact::decode(&bytes).is_err());
    }
    install(&f, &valid);
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&d.exports[0]).unwrap();
    assert_eq!(call(&b, &o, &j, &p, &["0.01", "valid   "]).values[1].1, "1");
}
#[test]
fn descriptor_schema_duplicates_unknown_modes_types_and_names_are_rejected() {
    let d = descriptor();
    let mut duplicate = d.clone();
    duplicate.exports.push(duplicate.exports[0].clone());
    assert!(duplicate.validate().is_err());
    let mut duplicate = d.clone();
    duplicate.exports[0].parameters[1].name = "AMOUNT".into();
    assert!(duplicate.validate().is_err());
    for mode in ["reference", "const_ref", "unknown"] {
        let value =
            serde_json::to_string(&d)
                .unwrap()
                .replacen("\"value\"", &format!("\"{mode}\""), 1);
        assert!(serde_json::from_str::<Descriptor>(&value).is_err());
    }
    let value = serde_json::to_string(&d)
        .unwrap()
        .replacen("\"int16\"", "\"pointer\"", 1);
    assert!(serde_json::from_str::<Descriptor>(&value).is_err());
    let value = serde_json::to_string(&d).unwrap().replacen(
        "\"descriptor_version\":1",
        "\"descriptor_version\":1,\"autoload\":true",
        1,
    );
    assert!(serde_json::from_str::<Descriptor>(&value).is_err());
    let duplicate = serde_json::to_string(&d).unwrap().replacen(
        "\"descriptor_version\":1",
        "\"descriptor_version\":1,\"descriptor_version\":1",
        1,
    );
    assert!(serde_json::from_str::<Descriptor>(&duplicate).is_err());
    for invalid_name in ["", "lower", "BAD/NAME"] {
        let mut x = d.clone();
        x.provider = invalid_name.into();
        assert!(x.validate().is_err());
    }
    let mut duplicate = d.clone();
    duplicate.exports[1].native_symbol = duplicate.exports[0].native_symbol.clone();
    assert!(duplicate.validate().is_err());
    let entries = vec![
        LinkedExport {
            contract: d.exports[1].clone(),
            entry: post,
        },
        LinkedExport {
            contract: d.exports[0].clone(),
            entry: read,
        },
    ];
    assert!(Registry::new(d, SOURCE.into(), entries, create).is_err());
    assert!(Binder::<Counter>::new(1, 1, vec![]).is_err());
    assert!(Binder::new(1, 1, vec![registry(), registry()]).is_err());
}
#[test]
fn canonical_scalars_reuse_decimal_rules_without_rounding_or_double() {
    for text in ["9007199254740992.03", "-0.01", "0.00"] {
        assert!(decimal().validate(text).is_ok());
    }
    for text in ["01.00", "-0.00", "1.001", "NaN", "+1.00", "1e2", "1"] {
        assert!(decimal().validate(text).is_err());
    }
    for text in ["-32768", "0", "32767"] {
        assert!(Scalar::Int16.validate(text).is_ok());
    }
    for text in ["32768", "+1", "01", "-0"] {
        assert!(Scalar::Int16.validate(text).is_err());
    }
    assert!(Scalar::Character { length: 3 }.validate("A  ").is_ok());
    assert!(Scalar::Character { length: 3 }.validate("A").is_err());
    assert!(Scalar::Character { length: 3 }.validate("A\n ").is_err());
    assert!(Scalar::Indicator.validate("*ON").is_ok());
    assert!(Scalar::Indicator.validate("TRUE").is_err());
    assert!(
        Scalar::Decimal {
            precision: 32,
            scale: 2
        }
        .maximum()
        .is_err()
    );
    assert!(
        Scalar::Decimal {
            precision: 1,
            scale: 2
        }
        .maximum()
        .is_err()
    );
}
#[test]
fn invalid_inputs_are_rejected_before_entry_and_output_buffers_remain_untouched() {
    let (f, b) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&d.exports[0]).unwrap();
    for input in [
        vec![],
        vec!["0.01"],
        vec!["0.001", "bad     "],
        vec!["0.01", "short"],
        vec!["0.01", "longer123"],
    ] {
        let mut bytes = [165; 1024];
        assert!(b.invoke(&o, &j, &p, &input, &mut bytes).is_err());
        assert_eq!(bytes, [165; 1024]);
    }
    assert_eq!(call(&b, &o, &j, &p, &["0.01", "valid   "]).values[1].1, "1");
    let mut small = [165; 1];
    assert!(matches!(
        b.invoke(&o, &j, &p, &["0.01", "valid   "], &mut small),
        Err(Error::Capacity)
    ));
    assert_eq!(small, [165]);
    assert_eq!(call(&b, &o, &j, &p, &["0.01", "valid   "]).values[1].1, "3");
}
#[test]
fn reply_validation_is_complete_and_no_copyout_is_a_live_reference() {
    let d = descriptor();
    let e = &d.exports[0];
    let mut a = Arguments::new(e, &["0.01", "input   "]).unwrap();
    assert!(a.get(2).is_err());
    assert!(a.set(0, "9.00".into()).is_err());
    assert_eq!(a.get(0).unwrap(), "0.01");
    assert!(a.set(2, "32768".into()).is_err());
    assert!(a.reply(Some("1.00".into())).is_err());
    let good = Reply {
        values: vec![(1, "VALID   ".into()), (2, "1".into())],
        result: Some("1.00".into()),
    };
    assert!(good.validate(e).is_ok());
    for reply in [
        Reply {
            values: vec![(2, "1".into()), (1, "VALID   ".into())],
            result: Some("1.00".into()),
        },
        Reply {
            values: good.values.clone(),
            result: None,
        },
        Reply {
            values: good.values.clone(),
            result: Some("1.001".into()),
        },
        Reply {
            values: vec![(1, "VALID   ".into())],
            result: Some("1.00".into()),
        },
    ] {
        assert!(reply.validate(e).is_err());
    }
}
#[test]
fn authority_replacement_foreign_handles_and_explicit_closure_still_use_a3_e2() {
    let (f, b) = setup();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&d.exports[0]).unwrap();
    f.rights("APP/COUNTER", L400Authority::Exclude);
    let mut bytes = [165; 1024];
    assert!(matches!(
        b.invoke(&o, &j, &p, &["0.01", "entry   "], &mut bytes),
        Err(Error::Denied)
    ));
    assert_eq!(bytes, [165; 1024]);
    f.rights("APP/COUNTER", L400Authority::Use);
    let other = f.owner(1);
    let other_job = b.open(&other).unwrap();
    assert!(matches!(
        b.invoke(&other, &other_job, &p, &["0.01", "other   "], &mut bytes),
        Err(Error::OwnerChanged)
    ));
    let artifact = registry().artifact().unwrap();
    fs::write(
        f.root.path().join("APP/COUNTER"),
        Artifact::encode(&d, b"changed image").unwrap(),
    )
    .unwrap();
    assert!(matches!(
        b.invoke(&o, &j, &p, &["0.01", "entry   "], &mut bytes),
        Err(Error::VersionChanged)
    ));
    install(&f, &artifact);
    assert!(matches!(
        b.invoke(&o, &j, &p, &["0.01", "entry   "], &mut bytes),
        Err(Error::Closing)
    ));
    assert_eq!(b.reclaim(&o, &j, s.version()).unwrap().unwrap().count, 0);
    let new = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert_eq!(
        call(&b, &o, &j, &new, &["0.01", "fresh   "]).values[1].1,
        "1"
    );
    b.close(&o, &j).unwrap();
    assert!(matches!(
        b.invoke(&o, &j, &new, &["0.01", "closed  "], &mut bytes),
        Err(Error::Closed)
    ));
}

thread_local! {
    static REVOKE: std::cell::RefCell<Option<(std::path::PathBuf,String,bool)>> = const { std::cell::RefCell::new(None) };
}
fn revoking_post(state: &mut Counter, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    let result = post(state, args)?;
    REVOKE.with_borrow(|config| {
        let (path, profile, fail) = config
            .as_ref()
            .ok_or("Missing private fixture configuration")?;
        crate::auth::set_object_authorities(
            path,
            &[
                (profile.clone(), L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .map_err(|e| e.to_string())?;
        if *fail {
            Err("private provider diagnostic after mutation".into())
        } else {
            Ok(result)
        }
    })
}
#[test]
fn final_a3_suppresses_complete_formal_reply_and_error_detail_but_preserves_provider_effects() {
    for fail in [false, true] {
        let f = Fixture::new();
        let o = f.owner(0);
        let d = descriptor();
        let entries = vec![
            LinkedExport {
                contract: d.exports[0].clone(),
                entry: revoking_post,
            },
            LinkedExport {
                contract: d.exports[1].clone(),
                entry: read,
            },
        ];
        let r = Registry::new(
            d.clone(),
            include_bytes!("tests.rs").to_vec(),
            entries,
            create,
        )
        .unwrap();
        install(&f, &r.artifact().unwrap());
        let b = Binder::new(1, 1, vec![r]).unwrap();
        let j = b.open(&o).unwrap();
        let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
        let post = s.resolve(&d.exports[0]).unwrap();
        let read = s.resolve(&d.exports[1]).unwrap();
        REVOKE.with_borrow_mut(|v| {
            *v = Some((
                f.root.path().join("APP/COUNTER"),
                o.identity.profile.clone(),
                fail,
            ))
        });
        let mut bytes = [165; 1024];
        assert!(matches!(
            b.invoke(&o, &j, &post, &["0.01", "private "], &mut bytes),
            Err(Error::Denied)
        ));
        assert_eq!(bytes, [165; 1024]);
        REVOKE.with_borrow_mut(|v| *v = None);
        f.rights("APP/COUNTER", L400Authority::Use);
        assert_eq!(
            call(&b, &o, &j, &read, &[]).result.as_deref(),
            Some("9007199254740992.04")
        );
        assert_eq!(b.close(&o, &j).unwrap()[0].count, 1);
    }
}
fn invalid_return(state: &mut Counter, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    post(state, args)?;
    Ok(Some("1.001".into()))
}
#[test]
fn invalid_provider_return_never_copies_any_formal_output_or_rolls_back_resident_state() {
    let f = Fixture::new();
    let o = f.owner(0);
    let d = descriptor();
    let entries = vec![
        LinkedExport {
            contract: d.exports[0].clone(),
            entry: invalid_return,
        },
        LinkedExport {
            contract: d.exports[1].clone(),
            entry: read,
        },
    ];
    let r = Registry::new(
        d.clone(),
        include_bytes!("tests.rs").to_vec(),
        entries,
        create,
    )
    .unwrap();
    install(&f, &r.artifact().unwrap());
    let b = Binder::new(1, 1, vec![r]).unwrap();
    let j = b.open(&o).unwrap();
    let s = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = s.resolve(&d.exports[0]).unwrap();
    let mut bytes = [165; 1024];
    assert!(matches!(
        b.invoke(&o, &j, &p, &["0.01", "invalid "], &mut bytes),
        Err(Error::Provider(_))
    ));
    assert_eq!(bytes, [165; 1024]);
    let read = s.resolve(&d.exports[1]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.04")
    );
    assert!(
        p.decode_reply(b"{\"values\":[],\"result\":null,\"extra\":true}")
            .is_err()
    );
    assert!(p.decode_reply(&vec![0; MAX_COPY_OUT + 1]).is_err());
}

fn post_twice(state: &mut Counter, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    post(state, args)?;
    post(state, args)
}
#[test]
fn registered_versions_of_one_provider_bind_explicitly_and_keep_separate_resident_state() {
    let f = Fixture::new();
    let o = f.owner(0);
    let r1 = registry();
    let a1 = r1.artifact().unwrap();
    let d1 = descriptor();
    let mut d2 = d1.clone();
    d2.producer = "fixture-rust-static-2".into();
    d2.exports[0].semantic_version = 2;
    let entries = vec![
        LinkedExport {
            contract: d2.exports[0].clone(),
            entry: post_twice,
        },
        LinkedExport {
            contract: d2.exports[1].clone(),
            entry: read,
        },
    ];
    let r2 = Registry::new(
        d2.clone(),
        include_bytes!("tests.rs").to_vec(),
        entries,
        create,
    )
    .unwrap();
    let a2 = r2.artifact().unwrap();
    let b = Binder::new(1, 2, vec![r1, r2]).unwrap();
    let j = b.open(&o).unwrap();
    install(&f, &a1);
    let s1 = b.bind(&o, &j, "APP/COUNTER", &d1).unwrap();
    let p1 = s1.resolve(&d1.exports[0]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &p1, &["0.01", "first   "]).values[1].1,
        "1"
    );
    install(&f, &a2);
    assert!(b.bind(&o, &j, "APP/COUNTER", &d1).is_err());
    let s2 = b.bind(&o, &j, "APP/COUNTER", &d2).unwrap();
    assert!(s2.resolve(&d1.exports[0]).is_err());
    let p2 = s2.resolve(&d2.exports[0]).unwrap();
    assert_eq!(
        call(&b, &o, &j, &p2, &["0.01", "second  "]).values[1].1,
        "2"
    );
    assert_ne!(s1.version(), s2.version());
    let mut bytes = [165; 1024];
    assert!(matches!(
        b.invoke(&o, &j, &p1, &["0.01", "old     "], &mut bytes),
        Err(Error::VersionChanged)
    ));
    assert_eq!(bytes, [165; 1024]);
    assert_eq!(b.reclaim(&o, &j, s1.version()).unwrap().unwrap().count, 1);
    assert_eq!(b.close(&o, &j).unwrap()[0].count, 2);
}
