//! Own compiled images only. No installed dispatcher, history or arbitrary code.
use super::*;
use crate::{
    compiler::service::{self, image as build},
    service::activation::tests::Fixture,
};
use std::io;
fn descriptor() -> Descriptor {
    Descriptor::local(
        "LOCALCOUNTER".into(),
        "own-c-image-fixture1".into(),
        vec![
            Export {
                name: "POST".into(),
                native_symbol: "local_post_v1".into(),
                semantic_version: 1,
                parameters: vec![
                    Parameter {
                        name: "DELTA".into(),
                        mode: Mode::Value,
                        scalar: Scalar::Int16,
                    },
                    Parameter {
                        name: "NOTE".into(),
                        mode: Mode::CopyInOut,
                        scalar: Scalar::Character { length: 8 },
                    },
                    Parameter {
                        name: "COUNT".into(),
                        mode: Mode::CopyOut,
                        scalar: Scalar::Int16,
                    },
                ],
                result: Some(Scalar::Int16),
                context: "none".into(),
            },
            Export {
                name: "READ".into(),
                native_symbol: "local_read_v1".into(),
                semantic_version: 1,
                parameters: vec![],
                result: Some(Scalar::Int16),
                context: "none".into(),
            },
        ],
    )
}
struct BuiltFixture {
    _files: tempfile::TempDir,
    package: Vec<u8>,
    built: build::Built,
}
impl BuiltFixture {
    fn new(prefix: &str) -> Self {
        Self::try_new(prefix).unwrap()
    }
    fn try_new(prefix: &str) -> io::Result<Self> {
        let files = tempfile::tempdir()?;
        let p = files.path();
        let d = descriptor();
        let include = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include");
        for (name, e) in [("post.h", &d.exports[0]), ("read.h", &d.exports[1])] {
            fs::write(
                p.join(name),
                e.c_header(name.strip_suffix(".h").unwrap()).unwrap(),
            )?;
        }
        fs::write(
            p.join("source.c"),
            format!("{prefix}\n{}", include_str!("fixture.c")),
        )?;
        fs::write(p.join("descriptor.json"), serde_json::to_vec(&d)?)?;
        fs::create_dir(p.join("compile"))?;
        fs::create_dir(p.join("link"))?;
        let package = service::compile_c(
            &p.join("source.c"),
            &p.join("descriptor.json"),
            &[include, p.into()],
            &p.join("compile"),
        )?;
        let built = build::build(
            &package,
            Plan {
                state_bytes: 8,
                state_alignment: 4,
            },
            &p.join("link"),
        );
        let built = match built {
            Ok(b) => b,
            Err(e) => {
                if prefix.is_empty() {
                    eprintln!(
                        "Own fixture build retained for inspection: {}",
                        files.keep().display()
                    );
                }
                return Err(e);
            }
        };
        Ok(Self {
            _files: files,
            package,
            built,
        })
    }
    fn open(&self, workspace: &Path) -> Image {
        // SAFETY: this receipt is obtained directly from our known fixture source,
        // compiler and link above, not client or catalog metadata.
        let approved =
            unsafe { Approval::reviewed_project_build(self.built.receipt.clone()) }.unwrap();
        Image::open(&approved, &self.package, &self.built.bytes, workspace).unwrap()
    }
}
fn publish(f: &Fixture, image: &Image) {
    fs::write(f.root.path().join("APP/COUNTER"), image.artifact().unwrap()).unwrap();
}
fn call(
    b: &Binder<Provider>,
    o: &Owner,
    j: &Job<Provider>,
    p: &Procedure<Provider>,
    inputs: &[&str],
) -> Reply {
    let mut out = [165; 1024];
    let n = b.invoke(o, j, p, inputs, &mut out).unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    p.decode_reply(&out[..n]).unwrap()
}
#[test]
fn own_loaded_c_calls_reside_per_job_then_dispose_and_unload_explicitly() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let f = Fixture::new();
    publish(&f, &image);
    let binding = build::binding::Binding::decode(&image.artifact().unwrap()).unwrap();
    assert_eq!(binding.receipt(), &compiled.built.receipt);
    let b = Binder::new(2, 2, vec![image.registry().unwrap()]).unwrap();
    let d = descriptor();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    for (delta, count, total) in [
        ("2", "1", "2"),
        ("3", "2", "5"),
        ("32762", "3", "32767"),
        ("-32768", "4", "-1"),
        ("-32767", "5", "-32768"),
        ("32767", "6", "-1"),
        ("1", "7", "0"),
        ("10", "8", "10"),
    ] {
        let r = call(&b, &o, &j, &post, &[delta, "native  "]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(r.values, vec![(1, "NATIVE  ".into()), (2, count.into())]);
    }
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    let op = b
        .bind(&other, &oj, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[1])
        .unwrap();
    assert_eq!(call(&b, &other, &oj, &op, &[]).result.as_deref(), Some("0"));
    assert_eq!(
        image.status().unwrap(),
        Status {
            phase: Phase::Ready,
            instances: 2,
            active: 0
        }
    );
    for p in b.close(&o, &j).unwrap() {
        p.dispose().unwrap();
    }
    for p in b.close(&other, &oj).unwrap() {
        p.dispose().unwrap();
    }
    assert_eq!(image.status().unwrap().instances, 0);
    image.close().unwrap();
    assert_eq!(image.status().unwrap().phase, Phase::Closed);
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 0);
    let new = b.open(&o).unwrap();
    assert!(b.bind(&o, &new, "APP/COUNTER", &d).is_err());
    b.close(&o, &new).unwrap();
    assert!(image.close().is_err());
    if let Ok(dir) = std::env::var("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(
            Path::new(&dir).join("qualified-own-c-image.so"),
            &compiled.built.bytes,
        )
        .unwrap();
        fs::write(
            Path::new(&dir).join("qualified-own-c-package.srvpkg"),
            &compiled.package,
        )
        .unwrap();
        fs::write(Path::new(&dir).join("real-loaded-c-trace.json"),serde_json::to_vec_pretty(&serde_json::json!({"receipt":compiled.built.receipt,"loaded_not_prelinked":true,"two_calls_result":["2","5"],"other_job_result":"0","instances_disposed":2,"closed_unloaded":true,"private_stage_removed":true,"installed_dispatcher_used":false})).unwrap()).unwrap();
    }
}
#[test]
fn a3_revocation_and_bad_inputs_do_not_enter_loaded_provider_or_copy_partial_output() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let f = Fixture::new();
    publish(&f, &image);
    let b = Binder::new(1, 1, vec![image.registry().unwrap()]).unwrap();
    let d = descriptor();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, "APP/COUNTER", &d).unwrap();
    let p = bound.resolve(&d.exports[0]).unwrap();
    let read = bound.resolve(&d.exports[1]).unwrap();
    let mut out = [165; 1024];
    assert!(b.invoke(&o, &j, &p, &["+1", "native  "], &mut out).is_err());
    assert!(out.iter().all(|b| *b == 165));
    assert_eq!(call(&b, &o, &j, &read, &[]).result.as_deref(), Some("0"));
    f.rights("APP/COUNTER", crate::auth::L400Authority::Exclude);
    assert!(matches!(
        b.invoke(&o, &j, &p, &["2", "native  "], &mut out),
        Err(Error::Denied)
    ));
    assert!(out.iter().all(|b| *b == 165));
    f.rights("APP/COUNTER", crate::auth::L400Authority::Use);
    assert_eq!(call(&b, &o, &j, &read, &[]).result.as_deref(), Some("0"));
    for p in b.close(&o, &j).unwrap() {
        p.dispose().unwrap();
    }
    image.close().unwrap();
}
#[test]
fn drain_blocks_new_calls_and_construction_until_retired_instances_are_disposed() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let f = Fixture::new();
    publish(&f, &image);
    let b = Binder::new(2, 1, vec![image.registry().unwrap()]).unwrap();
    let d = descriptor();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let p = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert!(matches!(image.close(), Err(Error::Busy)));
    assert_eq!(image.status().unwrap().phase, Phase::Draining);
    let mut out = [165; 1024];
    assert!(b.invoke(&o, &j, &p, &["1", "native  "], &mut out).is_err());
    assert!(out.iter().all(|b| *b == 165));
    let other = f.owner(1);
    let oj = b.open(&other).unwrap();
    assert!(b.bind(&other, &oj, "APP/COUNTER", &d).is_err());
    b.close(&other, &oj).unwrap();
    let retired = b.close(&o, &j).unwrap();
    assert!(matches!(image.close(), Err(Error::Busy)));
    for p in retired {
        p.dispose().unwrap();
    }
    image.close().unwrap();
}
#[test]
fn failed_init_or_disposal_quarantines_without_native_cleanup_from_drop() {
    for (prefix, init_fail) in [
        ("#define INIT_STATUS 73", true),
        ("#define DISPOSE_STATUS 74", false),
    ] {
        let compiled = BuiltFixture::new(prefix);
        let private = tempfile::tempdir().unwrap();
        let image = compiled.open(private.path());
        let f = Fixture::new();
        publish(&f, &image);
        let b = Binder::new(2, 1, vec![image.registry().unwrap()]).unwrap();
        let d = descriptor();
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let result = b.bind(&o, &j, "APP/COUNTER", &d);
        if init_fail {
            assert!(result.is_err());
            b.close(&o, &j).unwrap();
        } else {
            result.unwrap();
            let state = b.close(&o, &j).unwrap().pop().unwrap();
            assert!(state.dispose().is_err());
        }
        assert_eq!(
            image.status().unwrap(),
            Status {
                phase: Phase::Quarantined,
                instances: 1,
                active: 0
            }
        );
        assert!(matches!(image.close(), Err(Error::Unavailable)));
        let next = b.open(&o).unwrap();
        assert!(b.bind(&o, &next, "APP/COUNTER", &d).is_err());
        b.close(&o, &next).unwrap();
        assert_eq!(image.status().unwrap().instances, 1);
        // No unload or native retry. These own mappings live only until this
        // isolated test process exits; private workspace is under its temp root.
    }
}
#[test]
fn abandoning_retired_state_quarantines_instead_of_running_a_finalizer_implicitly() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let f = Fixture::new();
    publish(&f, &image);
    let b = Binder::new(1, 1, vec![image.registry().unwrap()]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    b.bind(&o, &j, "APP/COUNTER", &descriptor()).unwrap();
    drop(b.close(&o, &j).unwrap());
    assert_eq!(image.status().unwrap().phase, Phase::Quarantined);
    assert!(image.close().is_err());
}
#[test]
fn full_approval_integrity_contract_and_private_path_are_required_before_loading() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let approved =
        unsafe { Approval::reviewed_project_build(compiled.built.receipt.clone()) }.unwrap();
    let mut bad = compiled.built.bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(Image::open(&approved, &compiled.package, &bad, private.path()).is_err());
    let mut pkg = compiled.package.clone();
    *pkg.last_mut().unwrap() ^= 1;
    assert!(Image::open(&approved, &pkg, &compiled.built.bytes, private.path()).is_err());
    let mut wrong = compiled.built.receipt.clone();
    wrong.manifest.descriptor.exports[0].semantic_version += 1;
    let wrong = unsafe { Approval::reviewed_project_build(wrong) }.unwrap();
    assert!(
        Image::open(
            &wrong,
            &compiled.package,
            &compiled.built.bytes,
            private.path()
        )
        .is_err()
    );
    // Read-only rejection of the existing public tmp directory. Creating a
    // mode755 fixture would be masked by this Cloud's private umask; no chmod
    // or process umask change is needed to test the real boundary.
    assert!(
        Image::open(
            &approved,
            &compiled.package,
            &compiled.built.bytes,
            Path::new("/tmp")
        )
        .is_err()
    );
    let link = private.path().join("alias");
    std::os::unix::fs::symlink(private.path(), &link).unwrap();
    assert!(Image::open(&approved, &compiled.package, &compiled.built.bytes, &link).is_err());
    assert_eq!(fs::read_dir(private.path()).unwrap().count(), 1);
}
#[test]
fn loader_rejects_initializers_tls_external_imports_and_incompatible_callback_abi() {
    for extra in [
        "__attribute__((constructor)) static void automatic(void){}",
        "#define l400_service_state_init_v1 unused_init",
        "_Thread_local int hidden_tls; int use_tls(void){return ++hidden_tls;}",
        "extern int unavailable_import(void);int use_import(void){return unavailable_import();}",
    ] {
        let source = format!("{extra}\n");
        assert!(BuiltFixture::try_new(&source).is_err(), "{extra}");
    }
    // This conflicting native signature is rejected by the forced C declarations.
    assert!(BuiltFixture::try_new("uint32_t l400_service_state_init_v1(void);").is_err());
}
#[test]
fn image_plan_is_in_version_identity_and_never_adopts_an_older_instance() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let f = Fixture::new();
    publish(&f, &image);
    let b = Binder::new(1, 1, vec![image.registry().unwrap()]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let d = descriptor();
    let post = b
        .bind(&o, &j, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[0])
        .unwrap();
    assert_eq!(
        call(&b, &o, &j, &post, &["2", "native  "])
            .result
            .as_deref(),
        Some("2")
    );
    let link = tempfile::tempdir().unwrap();
    let next = build::build(
        &compiled.package,
        Plan {
            state_bytes: 8,
            state_alignment: 8,
        },
        link.path(),
    )
    .unwrap();
    let approval = unsafe { Approval::reviewed_project_build(next.receipt.clone()) }.unwrap();
    let next_image =
        Image::open(&approval, &compiled.package, &next.bytes, private.path()).unwrap();
    assert_ne!(image.artifact().unwrap(), next_image.artifact().unwrap());
    publish(&f, &next_image);
    assert!(
        b.invoke(&o, &j, &post, &["1", "native  "], &mut [165; 1024])
            .is_err()
    );
    let fresh = Binder::new(1, 1, vec![next_image.registry().unwrap()]).unwrap();
    let nj = fresh.open(&o).unwrap();
    let read = fresh
        .bind(&o, &nj, "APP/COUNTER", &d)
        .unwrap()
        .resolve(&d.exports[1])
        .unwrap();
    assert_eq!(
        call(&fresh, &o, &nj, &read, &[]).result.as_deref(),
        Some("0")
    );
    for p in fresh.close(&o, &nj).unwrap() {
        p.dispose().unwrap();
    }
    next_image.close().unwrap();
    for p in b.close(&o, &j).unwrap() {
        p.dispose().unwrap();
    }
    image.close().unwrap();
}
#[test]
fn active_lease_prevents_unload_and_rejects_new_leases_after_drain() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let lease = image.resident.enter(false).unwrap();
    assert!(matches!(image.close(), Err(Error::Busy)));
    assert_eq!(image.status().unwrap().active, 1);
    assert!(image.resident.enter(false).is_err());
    drop(lease);
    image.close().unwrap();
}
#[test]
fn malformed_elf_and_extra_dynamic_behavior_are_rejected_as_data() {
    let compiled = BuiltFixture::new("");
    let original = &compiled.built.bytes;
    let m = &compiled.built.receipt.manifest;
    for n in [0, 1, 7, 63, original.len() - 1] {
        assert!(validate_image(&original[..n], m).is_err());
    }
    for at in [16, 18, 54, 58] {
        let mut b = original.clone();
        b[at] ^= 0xff;
        assert!(validate_image(&b, m).is_err());
    }
    let ph = u64::from_le_bytes(original[32..40].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(original[56..58].try_into().unwrap()) as usize;
    for i in 0..count {
        let p = ph + i * 56;
        if u32::from_le_bytes(original[p..p + 4].try_into().unwrap()) == 2 {
            let at = u64::from_le_bytes(original[p + 8..p + 16].try_into().unwrap()) as usize;
            let mut b = original.clone();
            let address = u64::from_le_bytes(b[p + 16..p + 24].try_into().unwrap());
            b[p + 16..p + 24].copy_from_slice(&(address + 16).to_le_bytes());
            assert!(validate_image(&b, m).is_err());
            let length = u64::from_le_bytes(original[p + 32..p + 40].try_into().unwrap()) as usize;
            for dyn_at in (at..at + length).step_by(16) {
                let tag = u64::from_le_bytes(original[dyn_at..dyn_at + 8].try_into().unwrap());
                if matches!(tag, 5 | 6) {
                    let mut b = original.clone();
                    b[dyn_at + 8..dyn_at + 16].copy_from_slice(&0u64.to_le_bytes());
                    assert!(validate_image(&b, m).is_err());
                }
            }

            for tag in [1u64, 12, 13, 15, 29, 7, 17, 35] {
                let mut b = original.clone();
                b[at..at + 8].copy_from_slice(&tag.to_le_bytes());
                assert!(validate_image(&b, m).is_err(), "tag {tag}");
            }
        }
    }
    for plan in [
        Plan {
            state_bytes: 0,
            state_alignment: 4,
        },
        Plan {
            state_bytes: 65537,
            state_alignment: 4,
        },
        Plan {
            state_bytes: 8,
            state_alignment: 3,
        },
        Plan {
            state_bytes: 8,
            state_alignment: 128,
        },
    ] {
        assert!(plan.validate().is_err());
    }
}

#[test]
fn bounded_instances_and_native_state_size_mismatch_are_explicit() {
    let compiled = BuiltFixture::new("");
    let private = tempfile::tempdir().unwrap();
    let image = compiled.open(private.path());
    let mut states = vec![];
    for _ in 0..32 {
        states.push(image.resident.create().unwrap());
    }
    assert!(matches!(image.resident.create(), Err(Error::Capacity)));
    assert_eq!(image.status().unwrap().instances, 32);
    for state in states {
        state.dispose().unwrap();
    }
    image.close().unwrap();
    let link = tempfile::tempdir().unwrap();
    let wrong = build::build(
        &compiled.package,
        Plan {
            state_bytes: 12,
            state_alignment: 4,
        },
        link.path(),
    )
    .unwrap();
    let approval = unsafe { Approval::reviewed_project_build(wrong.receipt.clone()) }.unwrap();
    let image = Image::open(&approval, &compiled.package, &wrong.bytes, private.path()).unwrap();
    assert!(matches!(image.resident.create(), Err(Error::Provider(_))));
    assert_eq!(image.status().unwrap().phase, Phase::Quarantined);
    assert!(image.close().is_err());
}
