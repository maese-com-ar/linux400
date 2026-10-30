//! Source -> real object -> managed image -> C ABI3 -> own Rust resources.
//! No statically linked generated RPG Service is used by this test module.
use super::*;
use crate::compiler::service::{image::RpgImageTools, resources::rpg as compiler};
use crate::service::activation::binder::imports::{Graph, Import, Limits};
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use l400_dspf::Event;
use l400_format_bindings::response::exchange::Input;
use l400_rpg_frontend::{
    native::{
        Kind,
        service::{Passing, Signature},
    },
    service_producer::BorrowedProgram,
};
use l400_sql_session::{Session, Transaction, TransactionState};
use res::{Display, DisplayLoan, Scope, tests as ed};
use std::{fs, path::PathBuf, sync::RwLock};
type Node = Provider<ed::State>;
pub(in crate::service::activation::binder) const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/service/activation/binder/rpg/resources/program.rpgle"
));
fn scalar(k: Kind) -> Scalar {
    match k {
        Kind::Character(n) => Scalar::Character { length: n as u32 },
        Kind::Packed(precision, scale) => Scalar::Decimal { precision, scale },
        Kind::Indicator => Scalar::Indicator,
        Kind::Integer16 => Scalar::Int16,
    }
}
fn export(s: &Signature) -> Export {
    Export {
        name: s.name.clone(),
        native_symbol: format!("own_rpg_resource_{}", s.name.to_ascii_lowercase()),
        semantic_version: 1,
        parameters: s
            .parameters
            .iter()
            .map(|p| Parameter {
                name: p.name.clone(),
                scalar: scalar(p.kind),
                mode: if p.passing == Passing::Reference {
                    Mode::CopyInOut
                } else {
                    Mode::Value
                },
            })
            .collect(),
        result: s.result.map(scalar),
        context: res::CONTEXT.into(),
    }
}
pub(in crate::service::activation::binder) fn config(req: res::Requirements) -> RpgConfig {
    let p = BorrowedProgram::compile(SOURCE).unwrap();
    RpgConfig {
        config_version: 1,
        language: "rpg".into(),
        descriptor: res::descriptor(
            "RPGIMAGEROOT3".into(),
            "own-rpg-image-resource-v1".into(),
            p.signatures(&["RUN", "COUNT"])
                .unwrap()
                .iter()
                .map(export)
                .collect(),
        ),
        profile: res::profile(
            p.imports()
                .iter()
                .map(|s| Import {
                    alias: s.name.clone(),
                    service: "APP/STEP".into(),
                    object_id: "own-rpg-image-step".into(),
                    artifact_sha256: "a".repeat(64),
                    export: export(s),
                })
                .collect(),
        ),
        requirements: req,
    }
}
fn tools() -> (PathBuf, PathBuf, String) {
    let rustc = PathBuf::from(std::env::var_os("RUSTC").unwrap());
    let frontend = PathBuf::from(
        std::env::var_os("L400_RESOURCE_RPG_FRONTEND")
            .expect("exact Cargo compiler-artifact frontend required"),
    );
    let sha = crate::storage::file_checksum(&frontend).unwrap();
    (rustc, frontend, sha)
}
pub(in crate::service::activation::binder) fn runtime(
    bundle: &producer::Bundle,
) -> runtime::Approval {
    let names = bundle
        .receipt()
        .manifest
        .runtime
        .needed
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let modules = runtime::capture_closure(&names).unwrap();
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
    }
    unsafe { runtime::Approval::reviewed_resident_modules(modules) }.unwrap()
}
fn leaf(
    p: &mut Node,
    a: &mut Arguments<'_>,
    c: &mut res::Context<'_, '_, Node>,
) -> Result<Option<String>, String> {
    ed::leaf(p.host_mut()?, a, c)
}
fn rust(c: &RpgConfig) -> Registry<Node> {
    let e = c.profile.imports[0].export.clone();
    res::registry(
        res::descriptor(
            "STEP".into(),
            "own-Rust-resource-for-loaded-RPG".into(),
            vec![e.clone()],
        ),
        res::profile(vec![]),
        c.requirements.clone(),
        include_bytes!("tests.rs").to_vec(),
        vec![res::LinkedExport {
            contract: e,
            entry: leaf,
        }],
        || Ok(Provider::host(ed::state())),
    )
    .unwrap()
}
fn put(f: &Fixture, name: &str, bytes: &[u8], id: &str) {
    let from = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, bytes).unwrap();
    for a in xattr::list(&from).unwrap() {
        xattr::set(&path, &a, &xattr::get(&from, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
struct Own {
    files: tempfile::TempDir,
    bundle: producer::Bundle,
    runtime: runtime::Approval,
    image: Image,
}
fn own(c: &RpgConfig, source: &str) -> Own {
    let files = tempfile::tempdir().unwrap();
    for n in ["compile", "image"] {
        fs::create_dir(files.path().join(n)).unwrap();
    }
    fs::write(files.path().join("own.rpgle"), source).unwrap();
    let (rustc, frontend, sha) = tools();
    let tools = RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: frontend.parent().unwrap(),
        frontend_sha256: &sha,
    };
    let package = compiler::compile(
        c,
        &files.path().join("own.rpgle"),
        &files.path().join("compile"),
        &tools,
    )
    .unwrap();
    let built = producer::build(&package, &files.path().join("image"), &tools).unwrap();
    let bundle = producer::Bundle::new(&package, built).unwrap();
    let runtime = runtime(&bundle);
    if let Some(path) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        let digest = crate::spool::digest(&bundle.bytes().unwrap());
        fs::write(
            PathBuf::from(path).join(format!("rpg-resource-image-{}.json", &digest[..16])),
            serde_json::to_vec_pretty(&serde_json::json!({
                "source_sha256": crate::spool::digest(source.as_bytes()),
                "receipt": bundle.receipt(),
                "bundle_sha256": digest,
                "module_bytes": bundle.package().module().len(),
                "image_bytes": bundle.image().len(),
                "reviewed_resident_modules": runtime.modules(),
                "runtime_sha256": runtime.digest().unwrap(),
                "own_source_only": true,
                "process_resident": true
            }))
            .unwrap(),
        )
        .unwrap();
    }
    // SAFETY: exact source above is our reviewed fixed RPG fixture (or the
    // explicit initializer revision below), generated bridge and own compiler.
    let approval = unsafe { Approval::reviewed_project_build(bundle.receipt().clone()) }.unwrap();
    let private = tempfile::tempdir_in(files.path()).unwrap();
    let image = Image::open(&approval, &runtime, &bundle, c, private.path()).unwrap();
    let _ = private.keep();
    Own {
        files,
        bundle,
        runtime,
        image,
    }
}
fn setup(f: &Fixture, req: res::Requirements) -> (Own, Binder<Node>, RpgConfig) {
    for n in 0..2 {
        let s = f.session(n);
        assert!(
            s.database.is_none()
                && s.interactive_log.is_none()
                && s.batch.is_none()
                && s.messages.is_none()
                && s.toolchain.is_none()
                && s.writer_channel.is_none()
        );
        assert!(s.directory.starts_with(f.root.path()));
    }
    let mut c = config(req);
    let leaf = rust(&c);
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&leaf.artifact().unwrap());
    let own = own(&c, SOURCE);
    let root = own.image.registry().unwrap();
    assert_eq!(root.artifact().unwrap(), own.image.artifact().unwrap());
    put(
        f,
        "STEP",
        &leaf.artifact().unwrap(),
        &c.profile.imports[0].object_id,
    );
    put(
        f,
        "ROOT",
        &own.image.artifact().unwrap(),
        "own-rpg-image-root",
    );
    (own, Binder::new(2, 8, vec![root, leaf]).unwrap(), c)
}
fn limits() -> Limits {
    Limits {
        work: 120,
        calls: 10,
        depth: 8,
    }
}
fn invoke(
    g: &Graph<'_, Node>,
    scope: &mut Scope<'_, ed::Synthetic>,
    e: &Export,
    args: &[&str],
) -> Reply {
    let mut out = [165; 1024];
    let n = g
        .invoke_with_resources(scope, e, args, limits(), &mut out)
        .unwrap();
    assert!(out[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
fn reject(g: &Graph<'_, Node>, scope: &mut Scope<'_, ed::Synthetic>, e: &Export, args: &[&str]) {
    let mut out = [165; 1024];
    assert!(
        g.invoke_with_resources(scope, e, args, limits(), &mut out)
            .is_err()
    );
    assert_eq!(out, [165; 1024]);
}
fn retire(b: &Binder<Node>, o: &Owner, j: &Job<Node>) {
    for p in b.close(o, j).unwrap() {
        p.dispose().unwrap();
    }
}
#[test]
fn loaded_rpg_object_runs_sql_and_finite_dspf_cf_ca_cancel_with_exact_types() {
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
        let own;
        {
            let mut loan =
                DisplayLoan::new("SCREEN".into(), prepared, &mut catalog, &mut screen).unwrap();
            let (built, b, c) = setup(
                &f,
                res::Requirements {
                    cl: false,
                    sql: true,
                    display: Some(loan.contract().clone()),
                },
            );
            own = built;
            let o = f.owner(0);
            let j = b.open(&o).unwrap();
            let lock = RwLock::new(());
            {
                let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
                let (driver, trace) = ed::Synthetic::new();
                let mut sql = Session::new(driver);
                sql.transaction(Transaction::Begin).unwrap();
                let mut scope = Scope::new(&b, &o, &j, &mut sql, Some(&mut loan)).unwrap();
                let r = invoke(
                    &g,
                    &mut scope,
                    &c.descriptor.exports[0],
                    &["9", "0.00", "*OFF", "before  "],
                );
                assert_eq!(r.values, vec![(1, amount.into()), (2, "*ON".into())]);
                assert_eq!(r.result.as_deref(), Some(result));
                assert_eq!(ed::event_count(&trace), 2);
                assert_eq!(
                    scope.session().transaction_state(),
                    TransactionState::Active
                );
                scope.session().transaction(Transaction::Commit).unwrap();
                assert_eq!(trace.borrow().events.last().unwrap(), "Commit");
            }
            retire(&b, &o, &j);
        }
        assert_eq!(screen.reads, 2);
        assert!(screen.events.is_empty());
        assert!(own.image.process_resident());
        own.image.close().unwrap();
        assert_eq!(own.image.status().unwrap().phase, Phase::Closed);
    }
}
#[test]
fn changed_rpg_source_proves_loaded_body_and_versions_have_private_lifecycle() {
    let f = Fixture::new();
    let (first, b_unused, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    drop(b_unused);
    let mut newer = c.clone();
    newer.descriptor.producer.push_str("-revision2");
    let source = SOURCE.replace("Calls int(5) inz(0)", "Calls int(5) inz(20)");
    assert_ne!(source, SOURCE);
    let second = own(&newer, &source);
    let b = Binder::new(
        2,
        8,
        vec![
            first.image.registry().unwrap(),
            second.image.registry().unwrap(),
            rust(&c),
        ],
    )
    .unwrap();
    let o = f.owner(0);
    let other = f.owner(1);
    let j = b.open(&o).unwrap();
    let jj = b.open(&other).unwrap();
    let lock = RwLock::new(());
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
    {
        let old = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
        assert_eq!(
            invoke(&old, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
        invoke(
            &old,
            &mut scope,
            &c.descriptor.exports[0],
            &["0", "0.00", "*OFF", "before  "],
        );
        assert_eq!(
            invoke(&old, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("1".into())
        );
        put(
            &f,
            "ROOT",
            &second.image.artifact().unwrap(),
            "own-rpg-image-root",
        );
        reject(&old, &mut scope, &c.descriptor.exports[1], &[]);
    }
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &newer.descriptor).unwrap();
        assert_eq!(
            invoke(&g, &mut scope, &newer.descriptor.exports[1], &[]).result,
            Some("20".into())
        );
        invoke(
            &g,
            &mut scope,
            &newer.descriptor.exports[0],
            &["0", "0.00", "*OFF", "before  "],
        );
        assert_eq!(
            invoke(&g, &mut scope, &newer.descriptor.exports[1], &[]).result,
            Some("21".into())
        );
    }
    drop(scope);
    {
        let g = Graph::link(&b, &other, &jj, &lock, "APP/ROOT", &newer.descriptor).unwrap();
        let (driver, _) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&b, &other, &jj, &mut sql, None).unwrap();
        assert_eq!(
            invoke(&g, &mut scope, &newer.descriptor.exports[1], &[]).result,
            Some("20".into())
        );
    }
    assert_eq!(ed::event_count(&trace), 2);
    assert!(matches!(second.image.close(), Err(Error::Busy)));
    assert_eq!(second.image.status().unwrap().phase, Phase::Draining);
    retire(&b, &o, &j);
    retire(&b, &other, &jj);
    first.image.close().unwrap();
    second.image.close().unwrap();
    assert_eq!(
        second.image.status().unwrap(),
        Status {
            phase: Phase::Closed,
            instances: 0,
            active: 0
        }
    );
}
#[test]
fn loaded_rpg_types_budget_and_foreign_scope_fail_without_output() {
    let f = Fixture::new();
    let (own, b, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let o = f.owner(0);
    let other = f.owner(1);
    let j = b.open(&o).unwrap();
    let jj = b.open(&other).unwrap();
    let lock = RwLock::new(());
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        {
            let mut wrong = Scope::new(&b, &other, &jj, &mut sql, None).unwrap();
            reject(
                &g,
                &mut wrong,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
            );
        }
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        reject(
            &g,
            &mut scope,
            &c.descriptor.exports[0],
            &["0", "0.00", "*BAD", "before  "],
        );
        let mut out = [165; 1024];
        assert!(
            g.invoke_with_resources(
                &mut scope,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
                Limits {
                    work: 1,
                    calls: 1,
                    depth: 1
                },
                &mut out
            )
            .is_err()
        );
        assert_eq!(out, [165; 1024]);
        assert_eq!(ed::event_count(&trace), 0);
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
    }
    retire(&b, &o, &j);
    retire(&b, &other, &jj);
    own.image.close().unwrap();
}
#[test]
fn loaded_rpg_late_a3_and_caught_sql_uncertainty_withhold_output_without_replay() {
    for uncertain in [false, true] {
        let f = Fixture::new();
        let (own, b, c) = setup(
            &f,
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
        );
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        {
            let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
            let (mut driver, trace) = ed::Synthetic::new();
            driver.uncertain = uncertain;
            if !uncertain {
                let path = f.root.path().join("APP/ROOT");
                let profile = f.session(0).context.identity.profile.clone();
                driver.hook = Some(Box::new(move || {
                    crate::auth::set_object_authorities(
                        &path,
                        &[
                            (profile.clone(), L400Authority::Exclude),
                            ("*PUBLIC".into(), L400Authority::Exclude),
                        ]
                        .into(),
                    )
                    .unwrap()
                }));
            }
            let mut sql = Session::new(driver);
            let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
            reject(
                &g,
                &mut scope,
                &c.descriptor.exports[0],
                &[
                    if uncertain { "4" } else { "0" },
                    "0.00",
                    "*OFF",
                    "before  ",
                ],
            );
            assert_eq!(ed::event_count(&trace), 1);
            if uncertain {
                assert_eq!(
                    scope.session().transaction_state(),
                    TransactionState::Unknown
                );
                reject(
                    &g,
                    &mut scope,
                    &c.descriptor.exports[0],
                    &["0", "0.00", "*OFF", "before  "],
                );
                assert_eq!(ed::event_count(&trace), 1);
            } else {
                f.rights("APP/ROOT", L400Authority::Use);
                assert_eq!(
                    invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
                    Some("1".into())
                );
            }
        }
        f.rights("APP/ROOT", L400Authority::Use);
        retire(&b, &o, &j);
        own.image.close().unwrap();
    }
}
#[test]
fn image_bundle_pins_abi_runtime_and_metadata_reject_before_mapping() {
    let f = Fixture::new();
    let (own, b, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let bytes = own.bundle.bytes().unwrap();
    let decoded = producer::Bundle::decode(&bytes).unwrap();
    assert_eq!(decoded.bytes().unwrap(), bytes);
    assert!(super::super::build::Bundle::decode(&bytes).is_err());
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(producer::Bundle::decode(&bad).is_err());
    let workspace = tempfile::tempdir_in(own.files.path()).unwrap();
    let approval =
        unsafe { Approval::reviewed_project_build(own.bundle.receipt().clone()) }.unwrap();
    let mut wrong = c.clone();
    wrong.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(Image::open(&approval, &own.runtime, &decoded, &wrong, workspace.path()).is_err());
    let mut receipt = own.bundle.receipt().clone();
    receipt.image_sha256 = "0".repeat(64);
    let approval = unsafe { Approval::reviewed_project_build(receipt) }.unwrap();
    assert!(Image::open(&approval, &own.runtime, &decoded, &c, workspace.path()).is_err());
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
    let mut receipt = own.bundle.receipt().clone();
    receipt.manifest.abi = "l400-rpg-borrowed-image-v1".into();
    assert!(receipt.validate().is_err());
    drop(b);
    own.image.close().unwrap();
}

#[test]
fn mixed_host_invokes_own_rpg_carrier_and_rust_dependency() {
    use res::{
        host::{Admission, Host},
        mixed,
    };
    let f = Fixture::new();
    let mut c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let e = c.profile.imports[0].export.clone();
    let rust = mixed::rust_registry(
        res::descriptor("STEP".into(), "own-mixed-Rust-dependency".into(), vec![e]),
        res::profile(vec![]),
        c.requirements.clone(),
        include_bytes!("tests.rs").to_vec(),
        ed::leaf::<mixed::State>,
        || Ok(ed::state()),
    )
    .unwrap();
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&rust.artifact().unwrap());
    let built = own(&c, SOURCE);
    let registry = built.image.mixed_registry().unwrap();
    assert_eq!(
        mixed::Manifest::decode(&registry.artifact().unwrap())
            .unwrap()
            .language,
        mixed::Language::Rpg
    );
    put(&f, "ROOT", &registry.artifact().unwrap(), "own-mixed-root");
    put(
        &f,
        "STEP",
        &rust.artifact().unwrap(),
        &c.profile.imports[0].object_id,
    );
    let h = Host::new(
        2,
        8,
        vec![
            Admission::new("APP/ROOT".into(), "own-mixed-root".into(), registry).unwrap(),
            Admission::new(
                "APP/STEP".into(),
                c.profile.imports[0].object_id.clone(),
                rust,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    let o = f.owner(0);
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    let mut caller = h.borrow(&o, &mut sql).unwrap();
    caller.session().transaction(Transaction::Begin).unwrap();
    let mut out = [165; 1024];
    let n = caller
        .invoke(
            &h.roots()[0],
            "RUN",
            &["0", "0.00", "*OFF", "before  "],
            limits(),
            &mut out,
            None,
        )
        .unwrap();
    let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(reply.values, vec![(1, "37.00".into()), (2, "*ON".into())]);
    assert_eq!(reply.result.as_deref(), Some("1"));
    assert!(out[n..].iter().all(|b| *b == 165));
    assert_eq!(
        caller.session().transaction_state(),
        TransactionState::Active
    );
    let n = caller
        .invoke(&h.roots()[0], "COUNT", &[], limits(), &mut out, None)
        .unwrap();
    let reply: Reply = serde_json::from_slice(&out[..n]).unwrap();
    assert_eq!(reply.result.as_deref(), Some("1"));
    for state in caller.close().unwrap() {
        state.dispose().unwrap();
    }
    assert_eq!(ed::event_count(&trace), 2); // BEGIN + one synthetic SQL, no cleanup.
    assert!(built.image.process_resident());
    built.image.close().unwrap();
}

#[test]
fn job_lifecycle_owns_rpg_image_and_disposes_state_before_logical_close() {
    use res::{
        host::{lifecycle::Registration, tests::attach_port},
        mixed,
    };

    let mut f = Fixture::new();
    let mut c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let e = c.profile.imports[0].export.clone();
    let rust = mixed::rust_registry(
        res::descriptor(
            "STEP".into(),
            "own-lifecycle-Rust-dependency".into(),
            vec![e],
        ),
        res::profile(vec![]),
        c.requirements.clone(),
        include_bytes!("tests.rs").to_vec(),
        ed::leaf::<mixed::State>,
        || Ok(ed::state()),
    )
    .unwrap();
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&rust.artifact().unwrap());
    let own = own(&c, SOURCE);
    let artifact = own.image.mixed_registry().unwrap().artifact().unwrap();
    put(&f, "ROOT", &artifact, "own-lifecycle-root");
    put(
        &f,
        "STEP",
        &rust.artifact().unwrap(),
        &c.profile.imports[0].object_id,
    );
    let o = f.owner(0);
    let trace = attach_port(f.session_mut(0), &o);
    let registrations = vec![
        Registration::rpg("APP/ROOT".into(), "own-lifecycle-root".into(), own.image).unwrap(),
        Registration::rust(
            "APP/STEP".into(),
            c.profile.imports[0].object_id.clone(),
            rust,
        )
        .unwrap(),
    ];
    let result = f
        .session_mut(0)
        .with_resource_host(registrations, std::sync::Arc::new(RwLock::new(())), |v| {
            v.with_sql(|s| {
                s.transaction(Transaction::Begin)
                    .map(|_| ())
                    .map_err(|e| Error::Provider(e.to_string()))
            })?;
            let mut out = [165; 1024];
            let n = v.invoke(
                0,
                "RUN",
                &["0", "0.00", "*OFF", "before  "],
                limits(),
                &mut out,
                None,
            )?;
            let r: Reply = serde_json::from_slice(&out[..n]).unwrap();
            assert_eq!(r.values, vec![(1, "37.00".into()), (2, "*ON".into())]);
            let n = v.invoke(0, "COUNT", &[], limits(), &mut out, None)?;
            let r: Reply = serde_json::from_slice(&out[..n]).unwrap();
            assert_eq!(r.result.as_deref(), Some("1"));
            assert_eq!(
                v.with_sql(|s| Ok(s.transaction_state()))?,
                TransactionState::Active
            );
            Ok(())
        })
        .unwrap_or_else(|e| panic!("{}", e.error));
    assert!(result.value.is_ok());
    assert!(result.teardown.succeeded());
    assert_eq!(result.teardown.states_attempted, 2);
    assert_eq!(result.teardown.images_attempted, 1);
    assert!(result.retained.is_none());
    assert_eq!(trace.lock().unwrap().len(), 3);
}
