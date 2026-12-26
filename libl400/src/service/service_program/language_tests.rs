//! Exact own compiler objects linked at build time. Never a catalog ELF loader.
use super::*;
use crate::service::activation::binder::{Binder, Procedure, Reply, cobol, rpg};
mod linked_rpg {
    include!(concat!(env!("OUT_DIR"), "/service_rpg_package_fixture.rs"));
}
fn install(f: &Fixture, language: &str) -> (Package, Vec<u8>) {
    let key = format!(
        "L400_SERVICE_{}_PACKAGE_PATH",
        language.to_ascii_uppercase()
    );
    let bytes = fs::read(std::env::var(key).expect("explicit prepared own package")).unwrap();
    let p = Package::decode(&bytes).unwrap();
    assert_eq!(p.language(), language);
    let name = format!("APP/{}PKG", language.to_ascii_uppercase());
    let path = f.root.path().join(&name);
    fs::write(&path, &bytes).unwrap();
    crate::context::with_context(&f.session.context, || {
        crate::catalog_object(&path, "*FILE", Some(ATTRIBUTE), None)
    })
    .unwrap();
    f.run(
        "CRTSRVPGM",
        &format!(
            "SRVPGM(APP/{}) FROMFILE({name})",
            language.to_ascii_uppercase()
        ),
    )
    .unwrap();
    let response = f
        .run(
            "DSPSRVPGM",
            &format!("SRVPGM(APP/{})", language.to_ascii_uppercase()),
        )
        .unwrap();
    let column = response.tables[0]
        .columns
        .iter()
        .position(|x| x == "LANGUAGE")
        .unwrap();
    assert!(
        response.tables[0]
            .rows
            .iter()
            .all(|r| r[column].as_deref() == Some(language))
    );
    (p, bytes)
}
fn owner(f: &Fixture, session: &Session) -> Owner {
    Owner::from_authenticated_parts(
        f.root.path().into(),
        crate::scheduler::SessionId::try_from(session.job_id.clone()).unwrap(),
        session.peer,
        session.context.identity.clone(),
    )
    .unwrap()
}
fn invoke<S>(
    b: &Binder<S>,
    o: &Owner,
    j: &binder::Job<S>,
    p: &Procedure<S>,
    inputs: &[&str],
) -> Reply {
    let mut wire = [165; 2048];
    let n = b.invoke(o, j, p, inputs, &mut wire).unwrap();
    assert!(wire[n..].iter().all(|b| *b == 165));
    p.decode_reply(&wire[..n]).unwrap()
}
fn directory(f: &Fixture) -> super::super::super::binding_directory::Manifest {
    super::super::super::binding_directory::inspect(&f.session, "APP/BIND", true).unwrap()
}
#[test]
fn cobol_rpg_packages_and_binding_directory_create_query_link_exact_pins() {
    let f = Fixture::new();
    install(&f, "cobol");
    install(&f, "rpg");
    let created = f
        .run(
            "CRTBNDDIR",
            "BNDDIR(APP/BIND) ENTRY(APP/COBOL APP/RPG) TEXT('Native providers')",
        )
        .unwrap();
    let m = directory(&f);
    assert_eq!(m.entries.len(), 2);
    assert_eq!(m.entries[0].reference, "APP/COBOL");
    assert_eq!(m.entries[1].reference, "APP/RPG");
    let queried = f.run("DSPBNDDIR", "BNDDIR(APP/BIND)").unwrap();
    assert_eq!(queried.tables[0].rows, created.tables[0].rows);
    let linked = f
        .run(
            "L400BNDSRV",
            &format!("BNDDIR(APP/BIND) CONTRACT('{}')", m.digest().unwrap()),
        )
        .unwrap();
    assert_eq!(linked.tables[0].rows, created.tables[0].rows);
    let p = f.root.path().join("APP/BIND");
    let info = object::describe_object(&p).unwrap();
    assert_eq!(info.objtype, "*FILE");
    assert_eq!(info.attribute.as_deref(), Some("BNDDIR"));
    assert_eq!(fs::metadata(p).unwrap().mode() & 0o111, 0);
    assert!(
        f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG)")
            .is_err()
    );
    f.idle();
}
#[test]
fn binding_directory_rejects_bad_inputs_contract_changes_corruption_and_replacement() {
    let f = Fixture::new();
    install(&f, "cobol");
    install(&f, "rpg");
    for raw in [
        "BNDDIR(APP/BIND) ENTRY(APP/RPG APP/RPG)",
        "BNDDIR(APP/BIND) ENTRY()",
        "BNDDIR(APP/BIND) ENTRY(RPG)",
        "BNDDIR(APP/BIND) ENTRY(APP/*)",
        "BNDDIR(QTEMP/BIND) ENTRY(APP/RPG)",
        "BNDDIR(APP/BIND) ENTRY(APP/RPG) REPLACE(*YES)",
        "BNDDIR(APP/BIND) ENTRY(APP/RPG) ignored",
    ] {
        assert!(f.run("CRTBNDDIR", raw).is_err(), "{raw}");
        assert!(!f.root.path().join("APP/BIND").exists());
        f.idle();
    }
    f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG APP/COBOL)")
        .unwrap();
    let raw = format!(
        "BNDDIR(APP/BIND) CONTRACT('{}')",
        directory(&f).digest().unwrap()
    );
    assert!(
        f.run("L400BNDSRV", "BNDDIR(APP/BIND) CONTRACT('wrong')")
            .is_err()
    );
    assert!(
        f.run("L400BNDSRV", &(raw.clone() + " SRVPGM(APP/RPG)"))
            .is_err()
    );
    let p = f.root.path().join("APP/RPG");
    let saved = fs::read(&p).unwrap();
    let mut bad = saved.clone();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&p, bad).unwrap();
    assert!(f.run("L400BNDSRV", &raw).is_err());
    assert!(f.run("DSPBNDDIR", "BNDDIR(APP/BIND)").is_ok()); // stored snapshot only
    fs::write(&p, &saved).unwrap();
    f.run("L400BNDSRV", &raw).unwrap();
    let id = xattr::get(&p, object::L400_ID_ATTR).unwrap().unwrap();
    xattr::set(&p, object::L400_ID_ATTR, b"different-own-fixture-id").unwrap();
    assert!(f.run("L400BNDSRV", &raw).is_err());
    xattr::set(&p, object::L400_ID_ATTR, &id).unwrap();
    f.run("L400BNDSRV", &raw).unwrap();
    let dir = f.root.path().join("APP/BIND");
    fs::write(&dir, b"{}").unwrap();
    assert!(f.run("DSPBNDDIR", "BNDDIR(APP/BIND)").is_err());
    f.idle();
}
#[test]
fn binding_directory_uses_existing_command_library_service_and_directory_authorities() {
    for denied in ["QSYS/CRTBNDDIR", "APP", "APP/RPG"] {
        let f = Fixture::new();
        install(&f, "rpg");
        f.deny(&f.root.path().join(denied));
        assert!(
            f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG)")
                .is_err()
        );
        assert!(!f.root.path().join("APP/BIND").exists());
        f.idle();
    }
    for denied in ["QSYS/L400BNDSRV", "APP/BIND", "APP/RPG"] {
        let f = Fixture::new();
        install(&f, "rpg");
        f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG)")
            .unwrap();
        let raw = format!(
            "BNDDIR(APP/BIND) CONTRACT('{}')",
            directory(&f).digest().unwrap()
        );
        f.deny(&f.root.path().join(denied));
        assert!(f.run("L400BNDSRV", &raw).is_err());
        f.idle();
    }
    let f = Fixture::new();
    install(&f, "rpg");
    let _read = f.catalog.read().unwrap();
    assert!(
        f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG)")
            .is_err()
    );
    f.idle();
}
#[test]
fn language_recipes_reject_tampering_even_after_rehashing_outer_envelope() {
    let f = Fixture::new();
    for lang in ["cobol", "rpg"] {
        let (p, bytes) = install(&f, lang);
        assert!(Package::decode(&bytes[..bytes.len() - 1]).is_err());
        let artifact = binder::Artifact::decode(&bytes).unwrap();
        let data = p.registration_payload();
        let n = u32::from_le_bytes(data[9..13].try_into().unwrap()) as usize;
        let mut recipe: serde_json::Value = serde_json::from_slice(&data[13..13 + n]).unwrap();
        if lang == "cobol" {
            recipe["cobol"]["initial"]["TOTAL"] = "1.00".into();
        } else {
            recipe["rpg"]["steps"] = 12345.into();
        }
        let header = serde_json::to_vec(&recipe).unwrap();
        let prefix = artifact.payload().len() - data.len();
        let mut payload = artifact.payload()[..prefix].to_vec();
        payload.extend_from_slice(&data[..9]);
        payload.extend_from_slice(&(header.len() as u32).to_le_bytes());
        payload.extend(header);
        payload.extend_from_slice(&data[13 + n..]);
        let changed = binder::Artifact::encode(artifact.descriptor(), &payload).unwrap();
        assert!(Package::decode(&changed).is_err());
    }
}
#[test]
fn exact_prelinked_rpg_package_has_a3_e2_state_errors_and_revocation() {
    let f = Fixture::new();
    let (p, bytes) = install(&f, "rpg");
    assert_eq!(
        p.recipe().module_sha256,
        env!("L400_SERVICE_RPG_PACKAGE_LINKED_SHA256")
    );
    let d = p.descriptor().clone();
    let cfg = p.recipe().rpg.as_ref().unwrap();
    let reg = rpg::registry::<linked_rpg::Linked>(
        d.clone(),
        p.registration_payload().to_vec(),
        cfg.limits(),
    )
    .unwrap();
    assert_eq!(reg.artifact().unwrap(), bytes);
    if let Ok(dir) = std::env::var("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(std::path::Path::new(&dir).join(format!("exact-{}-package-registration.json", p.language())), serde_json::to_vec_pretty(&serde_json::json!({"language":p.language(),"recipe":p.recipe(),"artifact_sha256":crate::spool::digest(&bytes),"registry_artifact_byte_exact":true,"execution":"exact own object statically linked before tests; no catalog bytes loaded"})).unwrap()).unwrap();
    }
    let b = Binder::new(2, 2, vec![reg]).unwrap();
    f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/RPG)")
        .unwrap();
    let pins = directory(&f);
    f.run(
        "L400BNDSRV",
        &format!("BNDDIR(APP/BIND) CONTRACT('{}')", pins.digest().unwrap()),
    )
    .unwrap();
    assert_eq!(
        pins.entries[0].artifact_sha256,
        crate::spool::digest(&bytes)
    );
    let o = owner(&f, &f.session);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, &pins.entries[0].reference, &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    let read = bound.resolve(&d.exports[1]).unwrap();
    for total in ["9007199254740992.04", "9007199254740992.05"] {
        let r = invoke(&b, &o, &j, &post, &["0.01", "before  ", "0", "*OFF", "0"]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "POSTED  ".into()), (2, "8".into()), (3, "*ON".into())]
        );
    }
    let mut out = [165; 2048];
    assert!(
        b.invoke(
            &o,
            &j,
            &post,
            &["0.01", "before  ", "0", "*OFF", "1"],
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    // Native effects persist on provider errors; no false rollback promise.
    assert_eq!(
        invoke(&b, &o, &j, &read, &[]).result.as_deref(),
        Some("9007199254740992.06")
    );
    let next = Session::create(f.root.path(), f.session.peer, None).unwrap();
    let other = owner(&f, &next);
    let oj = b.open(&other).unwrap();
    let op = b
        .bind(&other, &oj, "APP/RPG", &d)
        .unwrap()
        .resolve(&d.exports[1])
        .unwrap();
    assert_eq!(
        invoke(&b, &other, &oj, &op, &[]).result.as_deref(),
        Some("9007199254740992.03")
    );
    f.deny(&f.root.path().join("APP/RPG"));
    assert!(
        b.invoke(
            &o,
            &j,
            &post,
            &["0.01", "before  ", "0", "*OFF", "0"],
            &mut out
        )
        .is_err()
    );
    assert!(out.iter().all(|b| *b == 165));
    drop(b.close(&o, &j).unwrap());
    drop(b.close(&other, &oj).unwrap());
    f.idle();
}
#[test]
fn exact_prelinked_cobol_package_has_owned_runtime_and_fresh_locals() {
    unsafe extern "C" {
        fn cob_is_initialized() -> i32;
        fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
        fn cob_tidy() -> i32;
        fn cob_post_v1(s: *mut std::ffi::c_void, c: *const c::Call) -> u32;
        fn cob_read_v1(s: *mut std::ffi::c_void, c: *const c::Call) -> u32;
    }
    let f = Fixture::new();
    let (p, bytes) = install(&f, "cobol");
    assert_eq!(
        p.recipe().module_sha256,
        env!("L400_SERVICE_COBOL_PACKAGE_LINKED_SHA256")
    );
    let d = p.descriptor().clone();
    let config = p.recipe().cobol.as_ref().unwrap();
    // SAFETY: same-thread owned existing libcob and exact generated project shims.
    let mut runtime = unsafe {
        cobol::Runtime::initialize(cobol::RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap();
    let definitions = d
        .exports
        .iter()
        .zip([cob_post_v1 as c::NativeEntry, cob_read_v1 as c::NativeEntry])
        .zip(&config.exports)
        .map(|((e, entry), m)| cobol::Definition {
            native: c::Definition {
                contract: e.clone(),
                entry,
            },
            module: m.module.clone(),
        })
        .collect();
    let reg = unsafe {
        cobol::registry(
            &runtime,
            d.clone(),
            p.registration_payload().to_vec(),
            config.state().unwrap(),
            definitions,
        )
    }
    .unwrap();
    assert_eq!(reg.artifact().unwrap(), bytes);
    if let Ok(dir) = std::env::var("L400_NATIVE_EVIDENCE_DIR") {
        fs::write(std::path::Path::new(&dir).join(format!("exact-{}-package-registration.json", p.language())), serde_json::to_vec_pretty(&serde_json::json!({"language":p.language(),"recipe":p.recipe(),"artifact_sha256":crate::spool::digest(&bytes),"registry_artifact_byte_exact":true,"execution":"exact own object statically linked before tests; no catalog bytes loaded"})).unwrap()).unwrap();
    }
    let b = Binder::new(2, 2, vec![reg]).unwrap();
    f.run("CRTBNDDIR", "BNDDIR(APP/BIND) ENTRY(APP/COBOL)")
        .unwrap();
    let pins = directory(&f);
    f.run(
        "L400BNDSRV",
        &format!("BNDDIR(APP/BIND) CONTRACT('{}')", pins.digest().unwrap()),
    )
    .unwrap();
    assert_eq!(
        pins.entries[0].artifact_sha256,
        crate::spool::digest(&bytes)
    );
    let o = owner(&f, &f.session);
    let j = b.open(&o).unwrap();
    let bound = b.bind(&o, &j, &pins.entries[0].reference, &d).unwrap();
    let post = bound.resolve(&d.exports[0]).unwrap();
    for (count, total) in [("1", "9007199254740992.04"), ("2", "9007199254740992.05")] {
        let r = invoke(&b, &o, &j, &post, &["0.01", "native  "]);
        assert_eq!(r.result.as_deref(), Some(total));
        assert_eq!(
            r.values,
            vec![(1, "NATIVE  ".into()), (2, count.into()), (3, "1".into())]
        );
    }
    let next = Session::create(f.root.path(), f.session.peer, None).unwrap();
    let other = owner(&f, &next);
    let oj = b.open(&other).unwrap();
    let op = b
        .bind(&other, &oj, "APP/COBOL", &d)
        .unwrap()
        .resolve(&d.exports[1])
        .unwrap();
    assert_eq!(
        invoke(&b, &other, &oj, &op, &[]).result.as_deref(),
        Some("9007199254740992.03")
    );
    drop(b.close(&o, &j).unwrap());
    drop(b.close(&other, &oj).unwrap());
    runtime.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    f.idle();
}
