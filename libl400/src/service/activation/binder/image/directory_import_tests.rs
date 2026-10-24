//! Real compiled RPG client and reviewed own COBOL/RPG providers, private catalog.
//! No installed entry, history, service activation or host policy changes.
use super::*;
use crate::service::activation::binder::rpg::directory::{DirectoryImports, Link, Selection};
use l400_rpg_frontend::{
    ExecutionLimits, native::service::NativeClient, service_client::ClientProgram,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};
mod compiled_client {
    include!("directory_client_native.inc");
}
enum Effect {
    Identity(PathBuf),
    Revoke(PathBuf, String),
}
struct Watched {
    inner: Provider,
    effect: Arc<Mutex<Option<Effect>>>,
}
fn watched(provider: &mut Watched, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    let result = super::super::invoke(&mut provider.inner, args);
    if args.export.name == "POST" {
        match provider.effect.try_lock().unwrap().take() {
            Some(Effect::Identity(path)) => {
                xattr::set(
                    path,
                    crate::object::L400_ID_ATTR,
                    b"changed-private-directory-id",
                )
                .unwrap();
            }
            Some(Effect::Revoke(path, profile)) => {
                crate::auth::set_object_authorities(
                    &path,
                    &[
                        (profile, crate::auth::L400Authority::Exclude),
                        ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
                    ]
                    .into(),
                )
                .unwrap();
            }
            None => {}
        }
    }
    result
}
fn registry(image: &Image, effect: Arc<Mutex<Option<Effect>>>) -> Registry<Watched> {
    let base = image.registry().unwrap();
    let exports = base
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.contract.clone(),
            entry: watched as Entry<Watched>,
        })
        .collect();
    Registry::new(
        base.descriptor.clone(),
        base.payload.clone(),
        exports,
        move || {
            Ok(Watched {
                inner: (base.factory)()?,
                effect: effect.clone(),
            })
        },
    )
    .unwrap()
}
struct Circuit {
    _cobol: Language,
    _rpg: Language,
    _runtimes: runtime::Approval,
    _private: tempfile::TempDir,
    runtime: cobol::Runtime,
    c: Image,
    r: Image,
    f: Catalog,
    owner: Owner,
    binder: Binder<Watched>,
    link: Link,
    effect: Arc<Mutex<Option<Effect>>>,
}
impl Circuit {
    fn new() -> Self {
        let cobol = Language::new(true);
        let rpg = Language::new(false);
        let runtimes = reviewed_runtime();
        let runtime = scope();
        let private = tempfile::tempdir().unwrap();
        let c = cobol.open(private.path(), &runtimes, Some(&runtime));
        let r = rpg.open(private.path(), &runtimes, None);
        let f = Catalog::new();
        for (name, image) in [("COBOL", &c), ("RPG", &r)] {
            f.source(&image.artifact().unwrap());
            f.run(
                "CRTSRVPGM",
                &format!("SRVPGM(APP/{name}) FROMFILE(APP/IMAGE)"),
            )
            .unwrap();
        }
        let directory = f
            .run(
                "CRTBNDDIR",
                "BNDDIR(APP/SERVICES) ENTRY('APP/COBOL APP/RPG')",
            )
            .unwrap();
        let link = Link {
            link_version: 1,
            directory: "APP/SERVICES".into(),
            directory_sha256: directory.tables[0].rows[0][1].clone().unwrap(),
            imports: vec![
                Selection {
                    service: "APP/RPG".into(),
                    export: rpg_descriptor().exports[0].clone(),
                },
                Selection {
                    service: "APP/COBOL".into(),
                    export: cobol_descriptor().exports[1].clone(),
                },
                Selection {
                    service: "APP/RPG".into(),
                    export: rpg_descriptor().exports[2].clone(),
                },
            ],
        };
        // Existing modeled authority data on this private fixture, not OS uid/perms.
        let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        let path = f.root.path().join("APP/SERVICES");
        xattr::set(&path, crate::object::L400_OWNER_ATTR, b"DAEMON").unwrap();
        xattr::set(
            &path,
            crate::object::L400_OWNER_UID_ATTR,
            daemon.to_string().as_bytes(),
        )
        .unwrap();
        crate::auth::set_object_authorities(
            &path,
            &[
                (
                    f.session.context.identity.profile.clone(),
                    crate::auth::L400Authority::Use,
                ),
                ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let owner = f.owner();
        let effect = Arc::new(Mutex::new(None));
        let binder = Binder::new(
            3,
            2,
            vec![registry(&c, effect.clone()), registry(&r, effect.clone())],
        )
        .unwrap();
        Self {
            _cobol: cobol,
            _rpg: rpg,
            _runtimes: runtimes,
            _private: private,
            runtime,
            c,
            r,
            f,
            owner,
            binder,
            link,
            effect,
        }
    }
    fn imports<'a>(
        &'a self,
        job: &'a Job<Watched>,
        client: &NativeClient,
        link: &Link,
    ) -> Result<DirectoryImports<'a, Watched>, Error> {
        DirectoryImports::link(
            &self.binder,
            &self.owner,
            job,
            &self.f.lock,
            link,
            client.imports(),
        )
    }
    fn finish(mut self, jobs: Vec<Job<Watched>>) {
        for job in jobs {
            for provider in self.binder.close(&self.owner, &job).unwrap() {
                provider.inner.dispose().unwrap();
            }
        }
        self.runtime.close().unwrap();
        self.c.close().unwrap();
        self.r.close().unwrap();
        self.f.idle();
    }
    fn restore_authority(&self) {
        crate::auth::set_object_authorities(
            &self.f.root.path().join("APP/SERVICES"),
            &[
                (
                    self.f.session.context.identity.profile.clone(),
                    crate::auth::L400Authority::Use,
                ),
                ("*PUBLIC".into(), crate::auth::L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }
}
fn post_outputs(frame: &l400_rpg_frontend::native::service::ClientFrame) -> Vec<String> {
    ["UPDATED", "NOTE", "RECEIPT", "FLAG", "CALLS"]
        .iter()
        .map(|s| frame.text(s).unwrap())
        .collect()
}
#[test]
fn compiled_rpg_client_links_multiple_own_services_from_exact_directory_selections() {
    let source = include_str!("directory_client.rpgle");
    assert_eq!(
        ClientProgram::compile(source)
            .unwrap()
            .emit_rust_module()
            .unwrap(),
        include_str!("directory_client_native.inc")
    );
    let c = Circuit::new();
    let client = compiled_client::program().unwrap();
    let job = c.binder.open(&c.owner).unwrap();
    let roundtrip = Link::decode(&c.link.bytes().unwrap()).unwrap();
    let mut imports = c.imports(&job, &client, &roundtrip).unwrap();
    for (total, count) in [("9007199254740992.04", "1"), ("9007199254740992.05", "2")] {
        let mut frame = client
            .frame(&BTreeMap::new(), ExecutionLimits::default())
            .unwrap();
        client.execute_frame(&mut frame, &mut imports).unwrap();
        assert_eq!(frame.text("BASE").unwrap(), "9007199254740992.03"); // COBOL READ
        assert_eq!(frame.text("UPDATED").unwrap(), total); // RPG POST
        assert_eq!(frame.text("CALLS").unwrap(), count); // RPG COUNTER
        assert_eq!(&post_outputs(&frame)[1..4], &["POSTED  ", "8", "*ON"]);
    }
    let mut blocked = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let before = post_outputs(&blocked);
    {
        let _write = c.f.lock.write().unwrap();
        assert!(client.execute_frame(&mut blocked, &mut imports).is_err());
    }
    assert_eq!(post_outputs(&blocked), before);
    assert_eq!(blocked.text("BASE").unwrap(), "0.00");
    drop(imports);
    // A separate authenticated fixture job gets private provider state.
    let other = crate::service::Session::create(c.f.root.path(), c.f.session.peer, None).unwrap();
    let owner = Owner::from_authenticated_parts(
        c.f.root.path().into(),
        crate::scheduler::SessionId::try_from(other.job_id.clone()).unwrap(),
        other.peer,
        other.context.identity.clone(),
    )
    .unwrap();
    let other_job = c.binder.open(&owner).unwrap();
    let mut other_imports = DirectoryImports::link(
        &c.binder,
        &owner,
        &other_job,
        &c.f.lock,
        &c.link,
        client.imports(),
    )
    .unwrap();
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    client
        .execute_frame(&mut frame, &mut other_imports)
        .unwrap();
    assert_eq!(frame.text("UPDATED").unwrap(), "9007199254740992.04");
    assert_eq!(frame.text("CALLS").unwrap(), "1");
    drop(other_imports);
    for provider in c.binder.close(&owner, &other_job).unwrap() {
        provider.inner.dispose().unwrap();
    }
    c.finish(vec![job]);
}
#[test]
fn invalid_plans_signatures_registrations_and_owner_never_start_provider_construction() {
    let c = Circuit::new();
    let client = compiled_client::program().unwrap();
    let job = c.binder.open(&c.owner).unwrap();
    for which in 0..7 {
        let mut link = c.link.clone();
        match which {
            0 => link.link_version = 2,
            1 => link.directory_sha256 = "0".repeat(64),
            2 => link.imports[2].export.semantic_version += 1,
            3 => link.imports[2].service = "APP/OTHER".into(),
            4 => link.imports[0].export.parameters.swap(1, 2),
            5 => link.imports.push(link.imports[0].clone()),
            _ => link.imports[2].export.native_symbol = "other_symbol".into(),
        }
        assert!(c.imports(&job, &client, &link).is_err());
        assert_eq!(c.c.status().unwrap().instances, 0);
        assert_eq!(c.r.status().unwrap().instances, 0);
    }
    let bytes = c.link.bytes().unwrap();
    assert!(Link::decode(&[]).is_err());
    assert!(Link::decode(&vec![0; 128 * 1024 + 1]).is_err());
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value["unknown"] = true.into();
    assert!(Link::decode(&serde_json::to_vec(&value).unwrap()).is_err());
    let missing = Binder::new(1, 2, vec![registry(&c.r, c.effect.clone())]).unwrap();
    let missing_job = missing.open(&c.owner).unwrap();
    assert!(
        DirectoryImports::link(
            &missing,
            &c.owner,
            &missing_job,
            &c.f.lock,
            &c.link,
            client.imports()
        )
        .is_err()
    );
    assert!(missing.close(&c.owner, &missing_job).unwrap().is_empty());
    let foreign = Catalog::new();
    let owner = foreign.owner();
    let foreign_job = c.binder.open(&owner).unwrap();
    assert!(
        DirectoryImports::link(
            &c.binder,
            &owner,
            &foreign_job,
            &c.f.lock,
            &c.link,
            client.imports()
        )
        .is_err()
    );
    assert!(c.binder.close(&owner, &foreign_job).unwrap().is_empty());
    assert_eq!(c.c.status().unwrap().instances, 0);
    assert_eq!(c.r.status().unwrap().instances, 0);
    c.finish(vec![job]);
}
#[test]
fn directory_identity_change_withholds_native_reply_and_requires_explicit_relink() {
    let c = Circuit::new();
    let client = compiled_client::program().unwrap();
    let job = c.binder.open(&c.owner).unwrap();
    let path = c.f.root.path().join("APP/SERVICES");
    let id = xattr::get(&path, crate::object::L400_ID_ATTR)
        .unwrap()
        .unwrap();
    let mut imports = c.imports(&job, &client, &c.link).unwrap();
    *c.effect.lock().unwrap() = Some(Effect::Identity(path.clone()));
    let mut frame = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    let before = post_outputs(&frame);
    assert!(client.execute_frame(&mut frame, &mut imports).is_err());
    assert_eq!(post_outputs(&frame), before);
    assert_eq!(frame.text("BASE").unwrap(), "9007199254740992.03"); // Earlier consumer effect remains.
    xattr::set(&path, crate::object::L400_ID_ATTR, &id).unwrap();
    let mut again = client
        .frame(&BTreeMap::new(), ExecutionLimits::default())
        .unwrap();
    assert!(client.execute_frame(&mut again, &mut imports).is_err());
    assert_eq!(again.text("BASE").unwrap(), "0.00");
    drop(imports);
    let mut linked = c.imports(&job, &client, &c.link).unwrap();
    client.execute_frame(&mut again, &mut linked).unwrap();
    assert_eq!(again.text("UPDATED").unwrap(), "9007199254740992.05");
    assert_eq!(again.text("CALLS").unwrap(), "2");
    drop(linked);
    c.finish(vec![job]);
}
#[test]
fn late_directory_revocation_suppresses_success_and_private_error_without_native_rollback() {
    for policy in ["0", "1"] {
        let c = Circuit::new();
        let client = compiled_client::program().unwrap();
        let job = c.binder.open(&c.owner).unwrap();
        let mut imports = c.imports(&job, &client, &c.link).unwrap();
        *c.effect.lock().unwrap() = Some(Effect::Revoke(
            c.f.root.path().join("APP/SERVICES"),
            c.f.session.context.identity.profile.clone(),
        ));
        let mut frame = client
            .frame(
                &[("POLICY".into(), policy.into())].into(),
                ExecutionLimits::default(),
            )
            .unwrap();
        let before = post_outputs(&frame);
        let error = client.execute_frame(&mut frame, &mut imports).unwrap_err();
        assert!(error.message.contains("authority denied"), "{error}");
        assert_eq!(post_outputs(&frame), before);
        assert_eq!(frame.text("BASE").unwrap(), "9007199254740992.03");
        c.restore_authority();
        let mut next = client
            .frame(&BTreeMap::new(), ExecutionLimits::default())
            .unwrap();
        client.execute_frame(&mut next, &mut imports).unwrap();
        assert_eq!(next.text("UPDATED").unwrap(), "9007199254740992.05");
        assert_eq!(next.text("CALLS").unwrap(), "2");
        drop(imports);
        c.finish(vec![job]);
    }
}
