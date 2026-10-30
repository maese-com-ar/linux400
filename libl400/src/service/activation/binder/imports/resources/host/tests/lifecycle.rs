//! Same private fixture sessions/ports, no installed data engine or dispatcher.
use super::*;
use crate::service::activation::binder::imports::resources::host::lifecycle::{
    JobView, Registration,
};
fn registrations(f: &Fixture) -> Vec<Registration> {
    let leaf = reg("LEAF", vec![], 1, false);
    let pin = Import {
        alias: "LEAF".into(),
        service: "APP/LEAF".into(),
        object_id: "leaf-id".into(),
        artifact_sha256: crate::spool::digest(&leaf.artifact().unwrap()),
        export: export(),
    };
    let root = reg("ROOT", vec![pin], 1, true);
    install(f, "ROOT", "root-id", &root.artifact().unwrap());
    install(f, "LEAF", "leaf-id", &leaf.artifact().unwrap());
    vec![
        Registration::rust("APP/ROOT".into(), "root-id".into(), root).unwrap(),
        Registration::rust("APP/LEAF".into(), "leaf-id".into(), leaf).unwrap(),
    ]
}
fn run(v: &mut JobView<'_>, mode: &str) -> Result<Reply, Error> {
    let mut out = [165; 512];
    let n = v.invoke(
        0,
        "RUN",
        &[mode],
        Limits {
            work: 40,
            calls: 8,
            depth: 4,
        },
        &mut out,
        None,
    )?;
    assert!(out[n..].iter().all(|b| *b == 165));
    Ok(serde_json::from_slice(&out[..n]).unwrap())
}
#[test]
fn parked_facade_retains_cursors_scope_state_and_callee_commit_through_job_end() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let lock = Arc::new(RwLock::new(()));
    let shared = lock.clone();
    let done = f
        .session_mut(0)
        .with_resource_host(regs, lock, |v| {
            assert!(Arc::ptr_eq(v.catalog(), &shared));
            assert_eq!(v.roots()[0].object_id(), "root-id");
            v.with_sql(|s| {
                s.transaction(sql::Transaction::Begin)
                    .map(|_| ())
                    .map_err(|e| Error::Provider(e.to_string()))
            })?;
            assert_eq!(run(v, "0")?.result.as_deref(), Some("1"));
            assert_eq!(run(v, "0")?.result.as_deref(), Some("2"));
            run(v, "5")?;
            assert_eq!(run(v, "6")?.values, vec![(1, "41.00".into())]);
            assert_eq!(
                v.with_sql(|s| Ok(s.transaction_state()))?,
                sql::TransactionState::Active
            );
            run(v, "1")?;
            assert_eq!(
                v.with_sql(|s| Ok(s.transaction_state()))?,
                sql::TransactionState::Idle
            );
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert!(done.teardown.succeeded());
    assert_eq!(done.teardown.states_attempted, 2);
    assert!(done.retained.is_none());
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 8);
    assert_eq!(
        calls
            .iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    assert!(calls.iter().skip(1).all(|(r, _)| r.scope == 1));
}
#[test]
fn body_error_still_closes_once_without_sql_cleanup_and_host_cannot_be_recreated() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let done = f
        .session_mut(0)
        .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
            v.with_sql(|s| {
                s.transaction(sql::Transaction::Begin)
                    .map(|_| ())
                    .map_err(|e| Error::Provider(e.to_string()))
            })?;
            run(v, "0")?;
            Err::<(), _>(Error::Provider("finite application error".into()))
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_err());
    assert!(done.teardown.succeeded());
    assert_eq!(done.teardown.states_attempted, 2);
    assert_eq!(calls.lock().unwrap().len(), 3);
    let regs = registrations(&f);
    assert!(
        f.session_mut(0)
            .with_resource_host(regs, Arc::new(RwLock::new(())), |_| Ok(()))
            .is_err()
    );
    assert_eq!(calls.lock().unwrap().len(), 3);
}
#[test]
fn absent_registration_or_changed_catalog_rejects_before_status_and_factories() {
    for absent in [false, true] {
        let mut f = Fixture::new();
        let mut regs = registrations(&f);
        let o = f.owner(0);
        let port = Port::new(&o);
        let calls = port.exchanges.clone();
        f.session_mut(0).database = Some(Box::new(port));
        if absent {
            regs.pop();
        } else {
            xattr::set(
                f.root.path().join("APP/ROOT"),
                object::L400_ID_ATTR,
                b"new-id",
            )
            .unwrap();
        }
        assert!(
            f.session_mut(0)
                .with_resource_host(regs, Arc::new(RwLock::new(())), |_| Ok(()))
                .is_err()
        );
        assert!(calls.lock().unwrap().is_empty());
    }
}
#[test]
fn shared_catalog_contention_and_revocation_leave_output_and_sql_untouched() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let lock = Arc::new(RwLock::new(()));
    let shared = lock.clone();
    let path = f.root.path().join("APP/LEAF");
    let profile = f.session(0).context.identity.profile.clone();
    let done = f
        .session_mut(0)
        .with_resource_host(regs, lock, |v| {
            {
                let _write = shared.write().unwrap();
                assert!(run(v, "0").is_err());
            }
            assert_eq!(calls.lock().unwrap().len(), 1);
            run(v, "0")?;
            crate::auth::set_object_authorities(
                &path,
                &[
                    (profile, L400Authority::Exclude),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
            let mut out = [165; 512];
            assert!(
                v.invoke(
                    0,
                    "RUN",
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
            assert_eq!(calls.lock().unwrap().len(), 2);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert!(done.teardown.succeeded());
}
#[test]
fn uncertainty_survives_parking_and_new_host_attempt_without_another_status() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let malformed = port.malformed.clone();
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let done = f
        .session_mut(0)
        .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
            v.with_sql(|s| {
                s.transaction(sql::Transaction::Begin)
                    .map(|_| ())
                    .map_err(|e| Error::Provider(e.to_string()))
            })?;
            malformed.store(true, Ordering::Relaxed);
            assert!(run(v, "4").is_err());
            assert!(run(v, "0").is_err());
            assert_eq!(calls.lock().unwrap().len(), 3);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert!(done.teardown.succeeded());
    let regs = registrations(&f);
    assert!(
        f.session_mut(0)
            .with_resource_host(regs, Arc::new(RwLock::new(())), |_| Ok(()))
            .is_err()
    );
    assert_eq!(calls.lock().unwrap().len(), 3);
}
#[test]
fn changed_physical_job_association_rejects_without_a_new_exchange() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let changed = port.changed.clone();
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let done = f
        .session_mut(0)
        .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
            changed.store(true, Ordering::Relaxed);
            assert!(run(v, "0").is_err());
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert_eq!(calls.lock().unwrap().len(), 1);
}
#[test]
fn send_session_keeps_only_marker_and_each_job_has_private_native_residence() {
    fn send<T: Send>() {}
    send::<crate::service::Session>();
    let mut f = Fixture::new();
    for index in 0..2 {
        let regs = registrations(&f);
        let o = f.owner(index);
        let port = Port::new(&o);
        let calls = port.exchanges.clone();
        f.session_mut(index).database = Some(Box::new(port));
        let done = f
            .session_mut(index)
            .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
                assert_eq!(run(v, "0")?.result.as_deref(), Some("1"));
                Ok(())
            })
            .unwrap_or_else(|e| panic!("{}", e.error));
        assert!(done.value.is_ok());
        assert!(done.teardown.succeeded());
        assert_eq!(calls.lock().unwrap().len(), 2);
    }
}

#[cfg(feature = "native-service-resource-image-tests")]
#[test]
fn job_lifecycle_owns_c_image_and_forwards_single_use_display_cf_ca_cancel() {
    use crate::{
        compiler::service::resources as producer,
        service::activation::binder::image::resources as image,
    };
    use l400_dspf::Event;
    use l400_format_bindings::response::exchange::Input;
    for (key, amount, result) in [
        (Some(17), "9007199254740992.03", "1"),
        (Some(12), "37.00", "1"),
        (None, "37.00", "3"),
    ] {
        let f = Fixture::new();
        let mut catalog = ed::catalog(&f, 0);
        let prepared = ed::prepared(&mut catalog);
        let mut screen = ed::Screen {
            events: [
                Input::Event(Event::Replace("9007199254740992.03".into())),
                key.map_or(Input::Cancel, |k| Input::Event(Event::Function(k))),
            ]
            .into(),
            ..Default::default()
        };
        let mut loan =
            DisplayLoan::new("SCREEN".into(), prepared, &mut catalog, &mut screen).unwrap();
        let mut c = producer::tests::config();
        c.requirements = Requirements {
            cl: false,
            sql: true,
            display: Some(loan.contract().clone()),
        };
        let e = c.profile.imports[0].export.clone();
        let rust = mixed::rust_registry(
            descriptor("STEP".into(), "own-C-job-lifecycle-Rust".into(), vec![e]),
            profile(vec![]),
            c.requirements.clone(),
            include_bytes!("lifecycle.rs").to_vec(),
            ed::leaf::<mixed::State>,
            || Ok(ed::state()),
        )
        .unwrap();
        c.profile.imports[0].artifact_sha256 = crate::spool::digest(&rust.artifact().unwrap());
        install(
            &f,
            "STEP",
            &c.profile.imports[0].object_id,
            &rust.artifact().unwrap(),
        );
        let files = tempfile::tempdir().unwrap();
        for d in ["compile", "link"] {
            fs::create_dir(files.path().join(d)).unwrap();
        }
        fs::write(
            files.path().join("fixture.c"),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/compiler/service/resources/fixture.c"
            )),
        )
        .unwrap();
        let package = producer::compile_c(
            &c,
            &files.path().join("fixture.c"),
            &[],
            &files.path().join("compile"),
        )
        .unwrap();
        let built = producer::native_image::build(&package, &files.path().join("link")).unwrap();
        // SAFETY: only the fixed reviewed project fixture.c plus own generated shim,
        // built above in private ancestry; no catalog/client bytes confer approval.
        let approved =
            unsafe { image::Approval::reviewed_project_build(built.receipt.clone()) }.unwrap();
        let bundle = producer::native_image::Bundle::new(&package, built).unwrap();
        let staging = tempfile::tempdir_in(files.path()).unwrap();
        let native = image::Image::open(&approved, &bundle, &c, staging.path()).unwrap();
        let registry = native.mixed_registry().unwrap();
        assert!(Registration::rust("APP/ROOT".into(), "own-C-lifecycle".into(), registry).is_err());
        let artifact = native.mixed_registry().unwrap().artifact().unwrap();
        install(&f, "ROOT", "own-C-lifecycle", &artifact);
        // Independent private fixture view of the same synthetic authenticated job;
        // no real engine/credentials/channel is opened. Catalog retains its read view.
        let o = f.owner(0);
        let original = f.session(0);
        let mut session =
            crate::service::Session::create(f.root.path(), original.peer, None).unwrap();
        session.job_id = original.job_id.clone();
        session.context = original.context.clone();
        let trace = attach_port(&mut session, &o);
        let regs = vec![
            Registration::c("APP/ROOT".into(), "own-C-lifecycle".into(), native).unwrap(),
            Registration::rust(
                "APP/STEP".into(),
                c.profile.imports[0].object_id.clone(),
                rust,
            )
            .unwrap(),
        ];
        let done = session
            .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
                let mut out = [165; 512];
                let n = v.invoke(
                    0,
                    &c.descriptor.exports[0].name,
                    &["9"],
                    Limits {
                        work: 40,
                        calls: 8,
                        depth: 4,
                    },
                    &mut out,
                    Some(&mut loan),
                )?;
                let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
                assert_eq!(reply.values, vec![(1, amount.into())]);
                assert_eq!(reply.result.as_deref(), Some(result));
                Ok(())
            })
            .unwrap_or_else(|e| panic!("{}", e.error));
        assert!(done.value.is_ok());
        assert!(done.teardown.succeeded());
        assert_eq!(done.teardown.images_attempted, 1);
        assert_eq!(done.teardown.states_attempted, 2);
        assert_eq!(trace.lock().unwrap().len(), 2);
        drop(loan);
        assert_eq!(screen.reads, 2);
    }
}

#[test]
fn late_revocation_blocks_copyout_without_replaying_sql_or_undoing_prior_effects() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let mut port = Port::new(&o);
    let calls = port.exchanges.clone();
    let path = f.root.path().join("APP/LEAF");
    let profile = f.session(0).context.identity.profile.clone();
    port.backend.hook = Some(Box::new(move || {
        crate::auth::set_object_authorities(
            &path,
            &[
                (profile.clone(), L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }));
    f.session_mut(0).database = Some(Box::new(port));
    let done = f
        .session_mut(0)
        .with_resource_host(regs, Arc::new(RwLock::new(())), |v| {
            let mut out = [165; 512];
            assert!(
                v.invoke(
                    0,
                    "RUN",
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
            assert!(run(v, "0").is_err());
            assert_eq!(calls.lock().unwrap().len(), 2);
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert!(done.teardown.succeeded());
    assert_eq!(calls.lock().unwrap().len(), 2);
}

#[test]
fn installed_catalog_lock_association_is_checked_before_sql_or_state_creation() {
    let mut f = Fixture::new();
    let regs = registrations(&f);
    let o = f.owner(0);
    let port = Port::new(&o);
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    let actual = Arc::new(RwLock::new(()));
    f.session_mut(0).writer_catalog = Some(actual.clone());
    assert!(
        f.session_mut(0)
            .with_resource_host(regs, Arc::new(RwLock::new(())), |_| Ok(()))
            .is_err()
    );
    assert!(calls.lock().unwrap().is_empty());
    let regs = registrations(&f);
    let done = f
        .session_mut(0)
        .with_resource_host(regs, actual, |v| {
            run(v, "0")?;
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(done.value.is_ok());
    assert!(done.teardown.succeeded());
    assert_eq!(calls.lock().unwrap().len(), 2);
}
