//! Explicit synthetic admin/execution sessions, own reviewed C only; no installed
//! admission, daemon/worker, real engine, signals, history or host permissions.
use super::*;
use crate::{
    compiler::service::resources as producer,
    service::activation::binder::{
        image::resources as image,
        imports::resources::host::admission::{Candidate, Provisioner, Selected},
    },
};
fn own(f: &Fixture) -> (tempfile::TempDir, Provisioner) {
    let mut config = producer::tests::config();
    config.requirements = Requirements {
        cl: false,
        sql: true,
        display: None,
    };
    let e = config.profile.imports[0].export.clone();
    let req = config.requirements.clone();
    let rust = Candidate::rust(
        "APP/STEP".into(),
        config.profile.imports[0].object_id.clone(),
        move || {
            mixed::rust_registry(
                descriptor(
                    "STEP".into(),
                    "own-reviewed-linked-Rust".into(),
                    vec![e.clone()],
                ),
                profile(vec![]),
                req.clone(),
                include_bytes!("admission.rs").to_vec(),
                ed::leaf::<mixed::State>,
                || Ok(ed::state()),
            )
        },
    )
    .unwrap();
    config.profile.imports[0].artifact_sha256 = crate::spool::digest(rust.artifact());
    install(
        f,
        "STEP",
        &config.profile.imports[0].object_id,
        rust.artifact(),
    );
    let files = tempfile::tempdir().unwrap();
    for d in ["compile", "link"] {
        fs::create_dir(files.path().join(d)).unwrap();
    }
    fs::write(
        files.path().join("own.c"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/compiler/service/resources/fixture.c"
        )),
    )
    .unwrap();
    let package = producer::compile_c(
        &config,
        &files.path().join("own.c"),
        &[],
        &files.path().join("compile"),
    )
    .unwrap();
    let built = producer::native_image::build(&package, &files.path().join("link")).unwrap();
    // SAFETY: trusted test code reviewed this exact fixed project source and own
    // generated shim, compiler/output/ancestry and ABI3 cooperative contracts. A
    // fixture name, client request, passing test or hash does not create approval.
    let review = unsafe { image::Approval::reviewed_project_build(built.receipt.clone()) }.unwrap();
    let bundle = producer::native_image::Bundle::new(&package, built).unwrap();
    let c = Candidate::c(
        "APP/ROOT".into(),
        "own-admitted-C".into(),
        review,
        bundle,
        config,
    )
    .unwrap();
    install(f, "ROOT", "own-admitted-C", c.artifact());
    (
        files,
        Provisioner::new(f.session(0), vec![c, rust]).unwrap(),
    )
}
fn admit(f: &Fixture, p: &Provisioner, lock: &RwLock<()>) {
    f.rights("APP/ROOT", L400Authority::All);
    f.rights("APP/STEP", L400Authority::All);
    for reference in ["APP/ROOT", "APP/STEP"] {
        let r = p.admit(f.session(0), reference, lock).unwrap();
        assert_eq!(r.reference, reference);
        assert_eq!(r.epoch, 1);
        assert_eq!(r.administrator_uid, f.session(0).peer.uid);
        assert_eq!(r.artifact_sha256.len(), 64);
    }
}
#[test]
fn reviewed_candidate_is_not_admitted_and_known_denial_never_falls_back() {
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let o = f.owner(1);
    let calls = attach_port(f.session_mut(1), &o);
    let lock = Arc::new(RwLock::new(()));
    let ran = std::cell::Cell::new(false);
    assert!(matches!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/UNCONFIGURED", lock.clone(), |_| {
                ran.set(true);
                Ok(())
            })
            .unwrap_or_else(|e| panic!("{}", e.error)),
        Selected::Legacy
    ));
    assert!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/ROOT", lock, |_| {
                ran.set(true);
                Ok(())
            })
            .is_err()
    );
    assert!(!ran.get());
    assert!(calls.lock().unwrap().is_empty());
}
#[test]
fn administrative_authority_is_separate_from_execution_without_adopted_rights() {
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let lock = Arc::new(RwLock::new(()));
    assert!(p.admit(f.session(0), "APP/ROOT", &lock).is_err());
    admit(&f, &p, &lock);
    f.rights("APP/ROOT", L400Authority::Use);
    f.rights("APP/STEP", L400Authority::Use);
    assert!(p.admit(f.session(1), "APP/ROOT", &lock).is_err());
    let o = f.owner(1);
    let job = o.job().clone();
    let calls = attach_port(f.session_mut(1), &o);
    let done = f
        .session_mut(1)
        .with_selected_own_services(&p, "APP/ROOT", lock, |v| {
            let mut out = [165; 512];
            let n = v.invoke(
                0,
                "ROOT",
                &["0"],
                Limits {
                    work: 40,
                    calls: 8,
                    depth: 4,
                },
                &mut out,
                None,
            )?;
            let r: Reply = serde_json::from_slice(&out[..n]).unwrap();
            assert_eq!(r.values, vec![(1, "37.00".into())]);
            assert!(out[n..].iter().all(|b| *b == 165));
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    let Selected::Own(done) = done else {
        panic!("admitted source selected legacy")
    };
    assert!(done.value.is_ok(), "{:?}", done.value);
    assert!(done.teardown.succeeded());
    assert_eq!(done.teardown.images_attempted, 1);
    assert_eq!(done.teardown.states_attempted, 2);
    assert_eq!(f.owner(1).job(), &job);
    assert_eq!(calls.lock().unwrap().len(), 2);
}
#[test]
fn dependency_admission_and_current_execution_permissions_are_both_required() {
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let lock = Arc::new(RwLock::new(()));
    f.rights("APP/ROOT", L400Authority::All);
    p.admit(f.session(0), "APP/ROOT", &lock).unwrap();
    let o = f.owner(1);
    let calls = attach_port(f.session_mut(1), &o);
    assert!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/ROOT", lock.clone(), |_| Ok(()))
            .is_err()
    );
    assert!(calls.lock().unwrap().is_empty());
    f.rights("APP/STEP", L400Authority::All);
    p.admit(f.session(0), "APP/STEP", &lock).unwrap();
    f.rights("APP/ROOT", L400Authority::Exclude);
    assert!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/ROOT", lock, |_| Ok(()))
            .is_err()
    );
    assert!(calls.lock().unwrap().is_empty());
}
#[test]
fn stale_objid_or_modified_candidate_bytes_fail_before_mapping_or_sql() {
    for change_id in [false, true] {
        let mut f = Fixture::new();
        let (_files, p) = own(&f);
        let lock = Arc::new(RwLock::new(()));
        admit(&f, &p, &lock);
        if change_id {
            xattr::set(
                f.root.path().join("APP/ROOT"),
                object::L400_ID_ATTR,
                b"replacement",
            )
            .unwrap();
        } else {
            fs::write(f.root.path().join("APP/ROOT"), b"changed bytes").unwrap();
        }
        let o = f.owner(1);
        let calls = attach_port(f.session_mut(1), &o);
        assert!(
            f.session_mut(1)
                .with_selected_own_services(&p, "APP/ROOT", lock, |_| Ok(()))
                .is_err()
        );
        assert!(calls.lock().unwrap().is_empty());
    }
}
#[test]
fn explicit_revocation_and_readmission_change_epoch_without_granting_object_use() {
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let lock = Arc::new(RwLock::new(()));
    admit(&f, &p, &lock);
    let r = p.revoke(f.session(0), "APP/ROOT", &lock).unwrap();
    assert_eq!(r.epoch, 2);
    let o = f.owner(1);
    let calls = attach_port(f.session_mut(1), &o);
    assert!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/ROOT", lock.clone(), |_| Ok(()))
            .is_err()
    );
    assert!(calls.lock().unwrap().is_empty());
    assert_eq!(p.admit(f.session(0), "APP/ROOT", &lock).unwrap().epoch, 3);
    f.rights("APP/ROOT", L400Authority::Exclude);
    assert!(
        f.session_mut(1)
            .with_selected_own_services(&p, "APP/ROOT", lock, |_| Ok(()))
            .is_err()
    );
    assert!(calls.lock().unwrap().is_empty());
}
#[test]
fn revocation_during_callee_sql_withholds_copyout_and_never_replays_effects() {
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let p = Arc::new(p);
    let lock = Arc::new(RwLock::new(()));
    admit(&f, &p, &lock);
    let mut admin =
        crate::service::Session::create(f.root.path(), f.session(0).peer, None).unwrap();
    let o = f.owner(1);
    let mut port = Port::new(&o);
    let calls = port.exchanges.clone();
    let revoked = Arc::new(AtomicBool::new(false));
    let seen = revoked.clone();
    let q = p.clone();
    let l = lock.clone();
    port.backend.hook = Some(Box::new(move || {
        // The SQL callback is still inside the caller's authenticated job.
        // A different Session must use its own worker and its own QTEMP.
        assert!(matches!(
            q.revoke(&admin, "APP/ROOT", &l),
            Err(Error::OwnerChanged)
        ));
        std::thread::scope(|threads| {
            let admin = &mut admin;
            let (provider, catalog) = (&q, &l);
            threads
                .spawn(move || {
                    crate::storage::with_runtime_lifetime(&admin.lifetime, || {
                        crate::context::with_context(&admin.context, || {
                            provider.revoke(admin, "APP/ROOT", catalog).unwrap()
                        })
                    })
                    .unwrap()
                })
                .join()
                .unwrap();
        });
        seen.store(true, Ordering::Relaxed);
    }));
    f.session_mut(1).database = Some(Box::new(port));
    let done = f
        .session_mut(1)
        .with_selected_own_services(&p, "APP/ROOT", lock, |v| {
            let mut out = [165; 512];
            assert!(
                v.invoke(
                    0,
                    "ROOT",
                    &["0"],
                    Limits {
                        work: 40,
                        calls: 8,
                        depth: 4
                    },
                    &mut out,
                    None
                )
                .is_err()
            );
            assert_eq!(out, [165; 512]);
            assert!(
                v.invoke(
                    0,
                    "ROOT",
                    &["0"],
                    Limits {
                        work: 40,
                        calls: 8,
                        depth: 4
                    },
                    &mut out,
                    None
                )
                .is_err()
            );
            assert_eq!(calls.lock().unwrap().len(), 2);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    let Selected::Own(done) = done else {
        panic!("legacy fallback")
    };
    assert!(revoked.load(Ordering::Relaxed));
    assert!(done.value.is_ok(), "{:?}", done.value);
    assert!(done.teardown.succeeded());
    assert_eq!(calls.lock().unwrap().len(), 2);
}

// Production context/metadata units only. Never execute_request, serve_connection,
// call::execute, Worker, filesystem journal/recover, sockets or a real JobSession.
fn application(f: &Fixture) -> crate::service::own_services::Program {
    crate::service::own_services::Program::from_service(
        "APP/ROOT".into(),
        "own-admitted-C".into(),
        &fs::read(f.root.path().join("APP/ROOT")).unwrap(),
        "ROOT",
    )
    .unwrap()
}
#[test]
fn real_entry_context_keeps_native_state_and_one_sql_facade_between_requests() {
    use crate::service::own_services::Job;
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let lock = Arc::new(RwLock::new(()));
    admit(&f, &p, &lock);
    let p = Arc::new(p);
    f.session_mut(1).own_services = Some(p.clone());
    let o = f.owner(1);
    let calls = attach_port(f.session_mut(1), &o);
    let program = application(&f);
    let mut job = Job::default();
    for expected in ["1", "2"] {
        let output = job
            .invoke(f.session_mut(1), &program, &["0".into()], lock.clone())
            .unwrap();
        let r: Reply = serde_json::from_str(&output).unwrap();
        assert_eq!(r.result.as_deref(), Some(expected));
        assert_eq!(r.values, vec![(1, "37.00".into())]);
    }
    assert_eq!(calls.lock().unwrap().len(), 3); // STATUS once, two actual synthetic SQL calls.
    assert!(
        job.invoke(
            f.session_mut(1),
            &program,
            &["0".into()],
            Arc::new(RwLock::new(()))
        )
        .is_err()
    );
    assert_eq!(calls.lock().unwrap().len(), 3);
    let close = job.finish().unwrap();
    assert!(close.teardown.succeeded());
    assert_eq!(close.teardown.states_attempted, 2);
    assert_eq!(close.teardown.images_attempted, 1);
    assert!(job.finish().is_none());
    assert!(
        job.invoke(f.session_mut(1), &program, &["0".into()], lock.clone())
            .is_err()
    );
    assert_eq!(calls.lock().unwrap().len(), 3);
    f.session_mut(0).own_services = Some(p);
    let other = f.owner(0);
    let othercalls = attach_port(f.session_mut(0), &other);
    let mut second = Job::default();
    let output = second
        .invoke(f.session_mut(0), &program, &["0".into()], lock)
        .unwrap();
    let r: Reply = serde_json::from_str(&output).unwrap();
    assert_eq!(r.result.as_deref(), Some("1"));
    assert_eq!(othercalls.lock().unwrap().len(), 2);
    assert!(second.finish().unwrap().teardown.succeeded());
}
#[test]
fn application_contract_or_pin_mismatch_is_rejected_before_sql_or_factories() {
    use crate::service::own_services::Job;
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let lock = Arc::new(RwLock::new(()));
    admit(&f, &p, &lock);
    f.session_mut(1).own_services = Some(Arc::new(p));
    let o = f.owner(1);
    let calls = attach_port(f.session_mut(1), &o);
    let base = application(&f);
    for mode in 0..4 {
        let mut bad = base.clone();
        match mode {
            0 => bad.root.object_id = "other-object".into(),
            1 => bad.root.artifact_sha256 = "a".repeat(64),
            2 => bad.root.export.semantic_version += 1,
            _ => bad.root.export.parameters[0].name = "WRONG".into(),
        };
        let mut job = Job::default();
        assert!(
            job.invoke(f.session_mut(1), &bad, &["0".into()], lock.clone())
                .is_err()
        );
        assert!(!job.bound());
        assert!(calls.lock().unwrap().is_empty());
    }
}
#[test]
fn explicit_resource_program_selection_rejects_corruption_and_requires_current_authority() {
    use crate::service::own_services::{self, Program};
    let f = Fixture::new();
    let (_files, _p) = own(&f);
    let program = application(&f);
    let bytes = program.bytes().unwrap();
    install(&f, "ENTRY", "own-program", &bytes);
    let path = f.root.path().join("APP/ENTRY");
    xattr::set(&path, "user.l400.objtype", b"*PGM").unwrap();
    xattr::set(
        &path,
        object::L400_OBJATTR_ATTR,
        own_services::ATTRIBUTE.as_bytes(),
    )
    .unwrap();
    let args = vec!["PGM(APP/ENTRY)".into(), "PARM(0)".into()];
    let own_services::SelectedProgram {
        object_id: id,
        bytes: seen,
        program: p,
        values,
        ..
    } = own_services::select(f.session(1), &args).unwrap().unwrap();
    assert_eq!(id, "own-program");
    assert_eq!(seen, bytes);
    assert_eq!(p, program);
    assert_eq!(values, vec!["0"]);
    // Parsing and catalog selection do not approve/admit or open a SQL session.
    assert!(f.session(1).own_services.is_none());
    assert!(f.session(1).resource_job.is_none());
    f.rights("APP/ENTRY", L400Authority::Exclude);
    assert!(own_services::select(f.session(1), &args).is_err());
    f.rights("APP/ENTRY", L400Authority::Use);
    fs::write(&path, b"invalid").unwrap();
    assert!(own_services::select(f.session(1), &args).is_err());
    for mut bad in [bytes.clone(), bytes.clone()] {
        bad.push(b' ');
        assert!(Program::decode(&bad).is_err());
    }
    let mut bad = program;
    bad.depth = 9;
    assert!(bad.bytes().is_err());
}
#[test]
fn resource_catalog_data_is_explicit_and_not_an_abi2_package_or_review() {
    use crate::service::service_program::Construction;
    for (cmd, raw, expected) in [
        // Integrated data/context routes still validate the retained provider;
        // unsupported providers fail closed, never gain a second SQL path.
        ("RUNSQL", "SQL('select 1')", true),
        ("STRSQL", "", true),
        ("COMMIT", "", true),
        ("CRTSRVPGM", "", false),
        ("L400BNDSRV", "ACTION(*PGM)", false),
        ("L400BNDSRV", "ACTION(*ADMIT)", true),
        ("CALL", "PGM(APP/ENTRY)", true),
    ] {
        let request = crate::service::Request {
            version: crate::service::PROTOCOL_VERSION,
            command: cmd.into(),
            arguments: crate::cl::tokenize(raw).unwrap(),
            structured: false,
        };
        assert_eq!(
            crate::service::own_services::allowed_while_bound(&request),
            expected
        );
    }

    let f = Fixture::new();
    let (_files, _p) = own(&f);
    let bytes = fs::read(f.root.path().join("APP/ROOT")).unwrap();
    assert!(Construction::decode("SRVPKG", &bytes).is_err());
    assert!(Construction::decode("SRVIMG", &bytes).is_err());
    let c = Construction::decode("SRVRES3", &bytes).unwrap();
    assert!(matches!(c, Construction::Resource(_)));
    assert!(c.package().is_err());
    let mut corrupt = bytes;
    corrupt.push(0);
    assert!(Construction::decode("SRVRES3", &corrupt).is_err());
}
#[test]
fn real_admin_action_checks_contract_and_existing_object_admin_rights() {
    use crate::service::own_services;
    let mut f = Fixture::new();
    let (_files, p) = own(&f);
    let p = Arc::new(p);
    let lock = Arc::new(RwLock::new(()));
    f.session_mut(0).own_services = Some(p);
    f.session_mut(0).writer_catalog = Some(lock);
    let destination = f.root.path().join("APP/ROOT");
    let bytes = fs::read(&destination).unwrap();
    let m = mixed::Manifest::decode(&bytes).unwrap();
    let mut fields: std::collections::BTreeMap<String, String> = [
        ("SRVPGM".into(), "APP/ROOT".into()),
        ("CONTRACT".into(), "0".repeat(64)),
        ("ACTION".into(), "*ADMIT".into()),
    ]
    .into();
    assert!(
        own_services::command(
            f.session(0),
            "L400BNDSRV",
            &fields,
            &destination,
            &bytes,
            &m
        )
        .is_err()
    );
    fields.insert(
        "CONTRACT".into(),
        crate::compiler::service::contract_digest(&m.descriptor).unwrap(),
    );
    assert!(
        own_services::command(
            f.session(0),
            "L400BNDSRV",
            &fields,
            &destination,
            &bytes,
            &m
        )
        .is_err()
    );
    f.rights("APP/ROOT", L400Authority::All);
    let admitted = own_services::command(
        f.session(0),
        "L400BNDSRV",
        &fields,
        &destination,
        &bytes,
        &m,
    )
    .unwrap();
    assert_eq!(admitted.tables[0].rows[0][7].as_deref(), Some("1"));
    fields.insert("ACTION".into(), "*REVOKE".into());
    let revoked = own_services::command(
        f.session(0),
        "L400BNDSRV",
        &fields,
        &destination,
        &bytes,
        &m,
    )
    .unwrap();
    assert_eq!(revoked.tables[0].rows[0][7].as_deref(), Some("2"));
    assert!(f.session(0).resource_job.is_none());
}

#[test]
fn production_provider_configuration_is_metadata_only_and_starts_unadmitted() {
    use crate::service::own_services::ReviewedServices;
    use std::sync::atomic::AtomicUsize;
    let mut f = Fixture::new();
    let starts = Arc::new(AtomicUsize::new(0));
    let count = starts.clone();
    let candidate = Candidate::rust("APP/LINKED".into(), "linked-id".into(), move || {
        let counter = count.clone();
        mixed::rust_registry(
            descriptor(
                "LINKED".into(),
                "own-linked-provider".into(),
                vec![super::export()],
            ),
            profile(vec![]),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"own linked Rust source".to_vec(),
            ed::leaf::<mixed::State>,
            move || {
                counter.fetch_add(1, Ordering::Relaxed);
                Ok(ed::state())
            },
        )
    })
    .unwrap();
    install(&f, "LINKED", "linked-id", candidate.artifact());
    assert!(ReviewedServices::new(vec![]).is_err());
    let provider = ReviewedServices::new(vec![candidate])
        .unwrap()
        .bind(f.root.path(), &f.session(0).lifetime)
        .unwrap();
    let lock = Arc::new(RwLock::new(()));
    assert!(
        matches!(provider.start(f.session_mut(0),"APP/LINKED",lock.clone()),Err(e) if matches!(e.error,Error::Denied))
    );
    let mut other = Fixture::new();
    assert!(
        provider
            .start(other.session_mut(0), "APP/LINKED", lock.clone())
            .is_err()
    );
    f.rights("APP/LINKED", L400Authority::All);
    assert_eq!(
        provider
            .admit(f.session(0), "APP/LINKED", &lock)
            .unwrap()
            .epoch,
        1
    );
    assert_eq!(starts.load(Ordering::Relaxed), 0);
    assert!(f.session(0).resource_job.is_none());
}

#[test]
fn native_entry_never_adopts_host_uid_gid_or_supplementary_groups() {
    use crate::service::own_services::native_identity;
    let mut f = Fixture::new();
    assert!(native_identity(f.session(0)).is_ok());
    let peer = f.session(0).peer;
    f.session_mut(0).peer.uid = peer.uid.wrapping_add(1);
    assert!(native_identity(f.session(0)).is_err());
    f.session_mut(0).peer = peer;
    f.session_mut(0).peer.gid = peer.gid.wrapping_add(1);
    assert!(native_identity(f.session(0)).is_err());
    f.session_mut(0).peer = peer;
    let groups = f.session(0).context.identity.group_ids.clone();
    f.session_mut(0).context.identity.group_ids.push(u32::MAX);
    assert!(native_identity(f.session(0)).is_err());
    f.session_mut(0).context.identity.group_ids = groups;
    assert!(native_identity(f.session(0)).is_ok());
    assert!(f.session(0).resource_job.is_none());
}

#[test]
fn unsupported_display_requirement_in_dependency_stops_before_job_preparation() {
    use crate::service::own_services::{Job, Program, ReviewedServices};
    let mut f = Fixture::new();
    let e = super::export();
    let child = Candidate::rust("APP/RLEAF".into(), "leaf-resource".into(), move || {
        mixed::rust_registry(
            descriptor("RLEAF".into(), "own-linked".into(), vec![e.clone()]),
            profile(vec![]),
            Requirements {
                cl: false,
                sql: true,
                display: Some(
                    crate::service::activation::binder::imports::resources::DisplayContract {
                        alias: "SCREEN".into(),
                        reference: "APP/DISPLAY".into(),
                        object_id: "dspf-id".into(),
                        manifest_sha256: "b".repeat(64),
                    },
                ),
            },
            b"own display dependency".to_vec(),
            ed::leaf::<mixed::State>,
            || Ok(ed::state()),
        )
    })
    .unwrap();
    let import = Import {
        alias: "LEAF".into(),
        service: "APP/RLEAF".into(),
        object_id: "leaf-resource".into(),
        artifact_sha256: crate::spool::digest(child.artifact()),
        export: super::export(),
    };
    let root = Candidate::rust("APP/RROOT".into(), "root-resource".into(), move || {
        mixed::rust_registry(
            descriptor("RROOT".into(), "own-linked".into(), vec![super::export()]),
            profile(vec![import.clone()]),
            Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            b"own root".to_vec(),
            ed::leaf::<mixed::State>,
            || Ok(ed::state()),
        )
    })
    .unwrap();
    let program = Program::from_service(
        "APP/RROOT".into(),
        "root-resource".into(),
        root.artifact(),
        "RUN",
    )
    .unwrap();
    f.session_mut(0).own_services = Some(
        ReviewedServices::new(vec![root, child])
            .unwrap()
            .bind(f.root.path(), &f.session(0).lifetime)
            .unwrap(),
    );
    let mut job = Job::default();
    let error = job
        .invoke(
            f.session_mut(0),
            &program,
            &["0".into()],
            Arc::new(RwLock::new(())),
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("terminal resource handoff"),
        "{error}"
    );
    assert!(!job.bound());
    assert!(f.session(0).resource_job.is_none());
    assert!(f.session(0).database.is_none());
}
