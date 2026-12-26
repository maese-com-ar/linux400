//! Real construction and pure admission only: no mapping, callbacks or runtime.
use super::*;
use crate::service::activation::binder::image::resources::Admission;
fn fixture(prefix: &str) -> (tempfile::TempDir, Config, Vec<u8>) {
    let root = tempfile::tempdir().unwrap();
    let c = super::super::tests::config();
    fs::write(
        root.path().join("own.c"),
        format!("{prefix}\n{}", include_str!("../fixture.c")),
    )
    .unwrap();
    fs::create_dir(root.path().join("compile")).unwrap();
    fs::create_dir(root.path().join("image")).unwrap();
    let p = compile_c(
        &c,
        &root.path().join("own.c"),
        &[],
        &root.path().join("compile"),
    )
    .unwrap();
    (root, c, p)
}
fn built() -> (tempfile::TempDir, Config, Vec<u8>, Built) {
    let (r, c, p) = fixture("");
    let b = build(&p, &r.path().join("image")).unwrap();
    (r, c, p, b)
}
#[test]
fn real_image_links_and_loader_preflight_checks_without_mapping_or_resources() {
    let (_r, c, p, b) = built();
    let pinned = b.receipt.clone();
    let bundle = Bundle::new(&p, b).unwrap();
    let bytes = bundle.bytes().unwrap();
    let decoded = Bundle::decode(&bytes).unwrap();
    assert_eq!(decoded.package().bytes(), p);
    assert_eq!(&decoded.image()[..4], b"\x7fELF");
    assert_eq!(
        u16::from_le_bytes(decoded.image()[16..18].try_into().unwrap()),
        3
    );
    assert_eq!(decoded.receipt().manifest.config, c);
    let admitted = Admission::check(&decoded, &c, &pinned).unwrap();
    assert_eq!(admitted.receipt(), &pinned);
    assert_eq!(
        pinned.manifest.symbols(),
        vec![
            "l400_service_state_init_v1",
            "l400_service_state_dispose_v1",
            "l400_image_resources_export_0"
        ]
    );
    for key in [
        "native_execution_approved",
        "resources_resolved",
        "image_loaded",
        "callbacks_executed",
        "runtime_activated",
    ] {
        assert_eq!(admitted.report()[key], false);
    }
    for key in [
        "provenance_verified",
        "resources_resolved",
        "image_loaded",
        "callbacks_executed",
        "runtime_activated",
    ] {
        assert_eq!(decoded.report()[key], false);
    }
}
#[test]
fn admission_pins_complete_build_and_caller_config_not_just_self_consistent_hashes() {
    let (_r, c, p, b) = built();
    let pinned = b.receipt.clone();
    let bundle = Bundle::new(&p, b).unwrap();
    for change in 0..6 {
        let mut other = c.clone();
        match change {
            0 => other.requirements.sql = false,
            1 => other.requirements.display.as_mut().unwrap().object_id = "other".into(),
            2 => other.profile.imports[0].artifact_sha256 = "0".repeat(64),
            3 => other.descriptor.exports[0].semantic_version += 1,
            4 => other.state.state_alignment = 8,
            _ => other.descriptor.producer = "another-build".into(),
        }
        other.validate().unwrap();
        assert!(Admission::check(&bundle, &other, &pinned).is_err());
    }
    let mut receipt = pinned.clone();
    receipt.image_sha256 = "0".repeat(64);
    assert!(Admission::check(&bundle, &c, &receipt).is_err());
    receipt = pinned.clone();
    receipt.manifest.module_sha256 = "0".repeat(64);
    assert!(Admission::check(&bundle, &c, &receipt).is_err());
    receipt = pinned;
    receipt.manifest.config.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(Admission::check(&bundle, &c, &receipt).is_err());
}
#[test]
fn manifests_reject_abi2_wrong_versions_unknown_fields_and_incompatible_embedded_contract() {
    let (_r, _c, p, b) = built();
    let m = b.receipt.manifest.clone();
    for change in 0..5 {
        let mut v = m.clone();
        match change {
            0 => v.image_version = 2,
            1 => v.abi = super::super::super::borrowed::ABI.into(),
            2 => v.config.profile.profile_version = 1,
            3 => v.config.descriptor.descriptor_version = 2,
            _ => v.package_sha256 = "invalid".into(),
        };
        assert!(v.bytes().is_err());
    }
    let mut v = serde_json::to_value(&m).unwrap();
    v["activate"] = true.into();
    assert!(serde_json::from_value::<Manifest>(v).is_err());
    let mut bad = b.receipt.clone();
    bad.manifest.config.state.state_bytes = 8;
    assert!(
        crate::service::activation::binder::image::resources::validate_image(
            &b.bytes,
            &bad.manifest
        )
        .is_err()
    );
    assert!(
        Bundle::new(
            &p,
            Built {
                bytes: b.bytes,
                receipt: bad
            }
        )
        .is_err()
    );
}
#[test]
fn image_transport_rejects_truncation_corruption_noncanonical_receipts_and_package_swaps() {
    let (_r, _c, p, b) = built();
    let good = Bundle::new(&p, b).unwrap();
    let bytes = good.bytes().unwrap();
    assert!(Bundle::decode(&p).is_err());
    assert!(Package::decode(&bytes).is_err());
    for len in [0, 1, MAGIC.len() + 7, bytes.len() - 1] {
        assert!(Bundle::decode(&bytes[..len]).is_err());
    }
    let mut corrupt = bytes.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(Bundle::decode(&corrupt).is_err());
    let start = MAGIC.len() + 8;
    let n = u32::from_le_bytes(bytes[MAGIC.len()..MAGIC.len() + 4].try_into().unwrap()) as usize;
    let pretty = serde_json::to_vec_pretty(good.receipt()).unwrap();
    let mut altered = MAGIC.to_vec();
    altered.extend((pretty.len() as u32).to_le_bytes());
    altered.extend((p.len() as u32).to_le_bytes());
    altered.extend(pretty);
    altered.extend(&bytes[start + n..]);
    assert!(Bundle::decode(&altered).is_err());
    let mut bad = good.receipt().clone();
    bad.manifest.package_sha256 = "0".repeat(64);
    assert!(
        Bundle::new(
            &p,
            Built {
                bytes: good.image().into(),
                receipt: bad
            }
        )
        .is_err()
    );
}
fn rehashed_rejected(p: &[u8], original: &Built, altered: Vec<u8>) {
    let mut receipt = original.receipt.clone();
    receipt.image_sha256 = crate::spool::digest(&altered);
    assert!(
        Bundle::new(
            p,
            Built {
                bytes: altered,
                receipt
            }
        )
        .is_err()
    );
}
#[test]
fn elf_rejects_metadata_missing_symbols_needed_tls_and_executable_stack_even_when_rehashed() {
    let (_r, _c, p, b) = built();
    let mut wrong = b.bytes.clone();
    wrong[18..20].copy_from_slice(&0u16.to_le_bytes());
    rehashed_rejected(&p, &b, wrong);
    let mut wrong = b.bytes.clone();
    let name = b"l400_image_resources_export_0";
    let at = wrong.windows(name.len()).position(|s| s == name).unwrap();
    wrong[at] = b'x';
    rehashed_rejected(&p, &b, wrong);
    let metadata = b.receipt.manifest.bytes().unwrap();
    let at = b
        .bytes
        .windows(metadata.len())
        .position(|s| s == metadata)
        .unwrap();
    let mut wrong = b.bytes.clone();
    wrong[at + 1] ^= 1;
    rehashed_rejected(&p, &b, wrong);
    let ph = u64::from_le_bytes(b.bytes[32..40].try_into().unwrap()) as usize;
    let pn = u16::from_le_bytes(b.bytes[56..58].try_into().unwrap()) as usize;
    let mut stack = false;
    let mut dynamic = false;
    let mut tls = false;
    for i in 0..pn {
        let at = ph + i * 56;
        let kind = u32::from_le_bytes(b.bytes[at..at + 4].try_into().unwrap());
        if kind == 0x6474e553 {
            let offset = u64::from_le_bytes(b.bytes[at + 8..at + 16].try_into().unwrap()) as usize;
            for index in [at + 4, at + 48, offset + 16, offset + 24, offset + 28] {
                let mut wrong = b.bytes.clone();
                wrong[index] ^= 0x40;
                rehashed_rejected(&p, &b, wrong);
            }
        }
        if kind == 0x6474e551 {
            let mut wrong = b.bytes.clone();
            wrong[at + 4] |= 1;
            rehashed_rejected(&p, &b, wrong);
            stack = true;
        }
        if kind == 2 {
            let offset = u64::from_le_bytes(b.bytes[at + 8..at + 16].try_into().unwrap()) as usize;
            let mut wrong = b.bytes.clone();
            wrong[offset..offset + 8].copy_from_slice(&1u64.to_le_bytes());
            rehashed_rejected(&p, &b, wrong);
            dynamic = true;
        }
        if kind == 1 && !tls {
            let mut wrong = b.bytes.clone();
            wrong[at..at + 4].copy_from_slice(&7u32.to_le_bytes());
            rehashed_rejected(&p, &b, wrong);
            tls = true;
        }
    }
    assert!(stack && dynamic && tls);
}
#[test]
fn external_dependencies_and_native_initializers_are_not_admitted_or_run() {
    for prefix in [
        "extern void external_dependency(void);void own_external(void){external_dependency();}",
        "static void __attribute__((constructor)) own_init(void){}",
    ] {
        let (r, _c, p) = fixture(prefix);
        assert!(build(&p, &r.path().join("image")).is_err());
    }
}
#[test]
fn invalid_package_or_nonfresh_workspace_is_rejected_before_writing_build_inputs() {
    let (r, _c, p) = fixture("");
    let dir = r.path().join("image");
    assert!(build(b"invalid-package", &dir).is_err());
    assert!(fs::read_dir(&dir).unwrap().next().is_none());
    fs::write(dir.join("unique"), b"preserve").unwrap();
    assert!(build(&p, &dir).is_err());
    assert_eq!(fs::read(dir.join("unique")).unwrap(), b"preserve");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}
