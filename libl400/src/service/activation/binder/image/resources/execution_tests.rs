//! Fresh own C images only. Finite SQL protocol driver and DSPF event queue;
//! private catalog/session roots, no installed host, JobSession, Worker/CALL,
//! sockets, history, signals, induced crashes, recovery or replay.
use super::*;
use crate::compiler::service::resources as producer;
use crate::service::activation::binder::imports::{Graph, Limits};
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use l400_dspf::Event;
use l400_format_bindings::response::exchange::Input;
use l400_sql_session::{Session, Transaction, TransactionState};
use res::{Display, DisplayLoan, Scope, tests as ed};
use std::sync::RwLock;
type Node = Provider<ed::State>;
const OWN_C: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/compiler/service/resources/fixture.c"
));
struct Own {
    files: tempfile::TempDir,
    bundle: build::Bundle,
    image: Image,
    binder: Binder<Node>,
    config: Config,
}
fn leaf(
    s: &mut Node,
    a: &mut Arguments<'_>,
    c: &mut res::Context<'_, '_, Node>,
) -> Result<Option<String>, String> {
    ed::leaf(s.host_mut()?, a, c)
}
fn rust_provider(config: &Config) -> Registry<Node> {
    let export = config.profile.imports[0].export.clone();
    res::registry(
        res::descriptor(
            "STEP".into(),
            "own-reviewed-Rust-resource-fixture".into(),
            vec![export.clone()],
        ),
        res::profile(vec![]),
        config.requirements.clone(),
        include_bytes!("execution_tests.rs").to_vec(),
        vec![res::LinkedExport {
            contract: export,
            entry: leaf,
        }],
        || Ok(Provider::host(ed::state())),
    )
    .unwrap()
}
fn put(f: &Fixture, name: &str, bytes: &[u8], id: &str) {
    let source = f.root.path().join("APP/COUNTER");
    let p = f.root.path().join("APP").join(name);
    fs::write(&p, bytes).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&p, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(p, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(f: &Fixture, requirements: res::Requirements) -> Own {
    // These are local fixture sessions, not an installed data::JobSession or
    // service connection. No message/history/batch/runtime manager is attached.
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
    let mut config = producer::tests::config();
    config.requirements = requirements;
    let rust = rust_provider(&config);
    let bytes = rust.artifact().unwrap();
    config.profile.imports[0].artifact_sha256 = crate::spool::digest(&bytes);
    put(f, "STEP", &bytes, &config.profile.imports[0].object_id);
    let files = tempfile::tempdir().unwrap();
    let root = files.path();
    for d in ["compile", "link", "load"] {
        fs::create_dir(root.join(d)).unwrap();
    }
    // Loader staging must already be private; no permission change to a host
    // path. tempfile's newly created root is0700; nested staging uses TempDir.
    let load = tempfile::tempdir_in(root.join("load")).unwrap();
    fs::write(root.join("own.c"), OWN_C).unwrap();
    let package =
        producer::compile_c(&config, &root.join("own.c"), &[], &root.join("compile")).unwrap();
    let built = build::build(&package, &root.join("link")).unwrap();
    // SAFETY: receipt comes directly from the compilation above, whose source
    // is the fixed reviewed project fixture and generated own image shim.
    let approval = unsafe { Approval::reviewed_project_build(built.receipt.clone()) }.unwrap();
    let bundle = build::Bundle::new(&package, built).unwrap();
    let image = Image::open(&approval, &bundle, &config, load.path()).unwrap();
    // The mapper owns its inner TempDir; retain its private ancestry as well.
    let _ = load.keep();
    let native = image.registry().unwrap();
    assert_eq!(native.artifact().unwrap(), image.artifact().unwrap());
    put(
        f,
        "ROOT",
        &image.artifact().unwrap(),
        "own-resource-image-root",
    );
    let binder = Binder::new(2, 8, vec![native, rust]).unwrap();
    Own {
        files,
        bundle,
        image,
        binder,
        config,
    }
}
#[test]
fn new_native_image_version_invalidates_old_graph_and_gets_its_own_state() {
    let f = Fixture::new();
    let own = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let revision = tempfile::tempdir_in(own.files.path()).unwrap();
    for d in ["compile", "link"] {
        fs::create_dir(revision.path().join(d)).unwrap();
    }
    fs::write(revision.path().join("own.c"), OWN_C).unwrap();
    let mut config = own.config.clone();
    config.descriptor.producer.push_str("-revision2");
    let package = producer::compile_c(
        &config,
        &revision.path().join("own.c"),
        &[],
        &revision.path().join("compile"),
    )
    .unwrap();
    let built = build::build(&package, &revision.path().join("link")).unwrap();
    // SAFETY: second image compiled only from the same reviewed OWN_C and shim;
    // the explicit producer revision changes its pinned artifact identity.
    let approval = unsafe { Approval::reviewed_project_build(built.receipt.clone()) }.unwrap();
    let bundle = build::Bundle::new(&package, built).unwrap();
    let staging = tempfile::tempdir_in(revision.path()).unwrap();
    let newer = Image::open(&approval, &bundle, &config, staging.path()).unwrap();
    let rust = rust_provider(&config);
    assert_eq!(
        crate::spool::digest(&rust.artifact().unwrap()),
        config.profile.imports[0].artifact_sha256
    );
    let b = Binder::new(
        2,
        8,
        vec![
            own.image.registry().unwrap(),
            newer.registry().unwrap(),
            rust,
        ],
    )
    .unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
    {
        let old = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &own.config.descriptor).unwrap();
        assert_eq!(
            call(&old, &mut scope, &own.config.descriptor.exports[0], "0").result,
            Some("1".into())
        );
        put(
            &f,
            "ROOT",
            &newer.artifact().unwrap(),
            "own-resource-image-root",
        );
        rejected(&old, &mut scope, &own.config.descriptor.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 1);
    }
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &config.descriptor).unwrap();
        assert_eq!(
            call(&g, &mut scope, &config.descriptor.exports[0], "0").result,
            Some("2".into())
        );
    }
    assert_eq!(ed::event_count(&trace), 2);
    drop(scope);
    assert_eq!(own.image.status().unwrap().instances, 1);
    assert_eq!(newer.status().unwrap().instances, 1);
    let mut counts = retire(&b, &o, &j);
    counts.sort_unstable();
    assert_eq!(counts, [1, 1]);
    own.image.close().unwrap();
    newer.close().unwrap();
}
fn limits() -> Limits {
    Limits {
        work: 60,
        calls: 8,
        depth: 8,
    }
}
fn call(
    g: &Graph<'_, Node>,
    scope: &mut Scope<'_, ed::Synthetic>,
    e: &Export,
    mode: &str,
) -> Reply {
    let mut output = [165; 256];
    let n = g
        .invoke_with_resources(scope, e, &[mode], limits(), &mut output)
        .unwrap();
    assert!(output[n..].iter().all(|b| *b == 165));
    serde_json::from_slice(&output[..n]).unwrap()
}
fn rejected(g: &Graph<'_, Node>, scope: &mut Scope<'_, ed::Synthetic>, e: &Export, mode: &str) {
    let mut output = [165; 256];
    assert!(
        g.invoke_with_resources(scope, e, &[mode], limits(), &mut output)
            .is_err()
    );
    assert_eq!(output, [165; 256]);
}
fn count(p: &Node) -> u32 {
    let Carrier::Native(p) = &p.carrier else {
        panic!("expected native state")
    };
    u32::from_ne_bytes(p.state_ref().record().unwrap().try_into().unwrap())
}
fn retire(b: &Binder<Node>, o: &Owner, j: &Job<Node>) -> Vec<u32> {
    b.close(o, j)
        .unwrap()
        .into_iter()
        .filter_map(|p| {
            let count = match &p.carrier {
                Carrier::Native(_) => Some(count(&p)),
                Carrier::Host(_) => None,
            };
            p.dispose().unwrap();
            count
        })
        .collect()
}
#[test]
fn own_image_executes_finite_sql_and_dspf_cf_ca_cancel_without_installed_runtime() {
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
            let mut display =
                DisplayLoan::new("SCREEN".into(), prepared, &mut catalog, &mut screen).unwrap();
            own = setup(
                &f,
                res::Requirements {
                    cl: false,
                    sql: true,
                    display: Some(display.contract().clone()),
                },
            );
            let o = f.owner(0);
            let j = own.binder.open(&o).unwrap();
            let lock = RwLock::new(());
            {
                let g = Graph::link(
                    &own.binder,
                    &o,
                    &j,
                    &lock,
                    "APP/ROOT",
                    &own.config.descriptor,
                )
                .unwrap();
                let (driver, trace) = ed::Synthetic::new();
                let mut sql = Session::new(driver);
                sql.transaction(Transaction::Begin).unwrap();
                let mut scope =
                    Scope::new(&own.binder, &o, &j, &mut sql, Some(&mut display)).unwrap();
                let r = call(&g, &mut scope, &own.config.descriptor.exports[0], "9");
                assert_eq!(r.values, vec![(1, amount.into())]);
                assert_eq!(r.result.as_deref(), Some(result));
                assert_eq!(ed::event_count(&trace), 2);
                assert_eq!(
                    scope.session().transaction_state(),
                    TransactionState::Active
                );
                scope.session().transaction(Transaction::Commit).unwrap();
                assert_eq!(trace.borrow().events.last().unwrap(), "Commit");
            }
            assert_eq!(retire(&own.binder, &o, &j), [1]);
        }
        assert_eq!(screen.reads, 2);
        assert_eq!(screen.frames.len(), 2);
        assert!(screen.events.is_empty());
        own.image.close().unwrap();
        assert_eq!(own.image.status().unwrap().phase, Phase::Closed);
    }
}
#[test]
fn native_state_is_private_per_job_and_explicit_drain_dispose_unload_are_coherent() {
    let f = Fixture::new();
    let own = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    assert_eq!(own.image.status().unwrap().instances, 0);
    let o = f.owner(0);
    let other = f.owner(1);
    let j = own.binder.open(&o).unwrap();
    let jj = own.binder.open(&other).unwrap();
    let lock = RwLock::new(());
    for (owner, job, times) in [(&o, &j, 2), (&other, &jj, 1)] {
        let g = Graph::link(
            &own.binder,
            owner,
            job,
            &lock,
            "APP/ROOT",
            &own.config.descriptor,
        )
        .unwrap();
        let (driver, _) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&own.binder, owner, job, &mut sql, None).unwrap();
        for n in 1..=times {
            assert_eq!(
                call(&g, &mut scope, &own.config.descriptor.exports[0], "0").result,
                Some(n.to_string())
            );
        }
    }
    assert_eq!(own.image.status().unwrap().instances, 2);
    assert!(matches!(own.image.close(), Err(Error::Busy)));
    assert_eq!(own.image.status().unwrap().phase, Phase::Draining);
    {
        let g = Graph::link(
            &own.binder,
            &o,
            &j,
            &lock,
            "APP/ROOT",
            &own.config.descriptor,
        )
        .unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&own.binder, &o, &j, &mut sql, None).unwrap();
        rejected(&g, &mut scope, &own.config.descriptor.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 0);
    }
    assert_eq!(retire(&own.binder, &o, &j), [2]);
    assert_eq!(retire(&own.binder, &other, &jj), [1]);
    own.image.close().unwrap();
    assert_eq!(
        own.image.status().unwrap(),
        Status {
            phase: Phase::Closed,
            instances: 0,
            active: 0
        }
    );
    let j = own.binder.open(&o).unwrap();
    assert!(
        Graph::link(
            &own.binder,
            &o,
            &j,
            &lock,
            "APP/ROOT",
            &own.config.descriptor
        )
        .is_err()
    );
    assert!(retire(&own.binder, &o, &j).is_empty());
}
#[test]
fn late_authority_or_uncertain_sql_does_not_copy_outputs_replay_or_undo_prior_effects() {
    for uncertain in [false, true] {
        let f = Fixture::new();
        let own = setup(
            &f,
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
        );
        let o = f.owner(0);
        let j = own.binder.open(&o).unwrap();
        let lock = RwLock::new(());
        {
            let g = Graph::link(
                &own.binder,
                &o,
                &j,
                &lock,
                "APP/ROOT",
                &own.config.descriptor,
            )
            .unwrap();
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
            let mut scope = Scope::new(&own.binder, &o, &j, &mut sql, None).unwrap();
            rejected(&g, &mut scope, &own.config.descriptor.exports[0], "0");
            assert_eq!(ed::event_count(&trace), 1);
            assert_eq!(
                scope.session().transaction_state(),
                if uncertain {
                    TransactionState::Unknown
                } else {
                    TransactionState::Idle
                }
            );
        }
        f.rights("APP/ROOT", L400Authority::Use);
        assert_eq!(retire(&own.binder, &o, &j), [1]);
        own.image.close().unwrap();
    }
}
#[test]
fn incompatible_approval_config_or_private_staging_is_rejected_before_mapping() {
    let f = Fixture::new();
    let own = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let workspace = tempfile::tempdir_in(own.files.path()).unwrap();
    let receipt = own.bundle.receipt().clone();
    // SAFETY: same freshly compiled reviewed own fixture; invalid expectations
    // below must be rejected before any mapping or callback.
    let approval = unsafe { Approval::reviewed_project_build(receipt.clone()) }.unwrap();
    let mut config = own.config.clone();
    config.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(Image::open(&approval, &own.bundle, &config, workspace.path()).is_err());
    let mut wrong = receipt;
    wrong.image_sha256 = "0".repeat(64);
    let approval = unsafe { Approval::reviewed_project_build(wrong) }.unwrap();
    assert!(Image::open(&approval, &own.bundle, &own.config, workspace.path()).is_err());
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
    assert_eq!(own.image.status().unwrap().instances, 0);
    let link = own.files.path().join("staging-link");
    std::os::unix::fs::symlink(workspace.path(), &link).unwrap();
    let approval =
        unsafe { Approval::reviewed_project_build(own.bundle.receipt().clone()) }.unwrap();
    assert!(Image::open(&approval, &own.bundle, &own.config, &link).is_err());
    assert!(link.is_symlink());
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
    own.image.close().unwrap();
}
#[test]
fn foreign_job_resource_scope_is_rejected_without_native_or_sql_effects() {
    let f = Fixture::new();
    let own = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let o = f.owner(0);
    let other = f.owner(1);
    let j = own.binder.open(&o).unwrap();
    let jj = own.binder.open(&other).unwrap();
    let lock = RwLock::new(());
    {
        let g = Graph::link(
            &own.binder,
            &o,
            &j,
            &lock,
            "APP/ROOT",
            &own.config.descriptor,
        )
        .unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&own.binder, &other, &jj, &mut sql, None).unwrap();
        rejected(&g, &mut scope, &own.config.descriptor.exports[0], "0");
        assert_eq!(ed::event_count(&trace), 0);
    }
    assert_eq!(retire(&own.binder, &o, &j), [0]);
    assert!(retire(&own.binder, &other, &jj).is_empty());
    own.image.close().unwrap();
}
#[test]
fn invalid_arguments_and_shared_budget_exhaustion_do_not_publish_partial_output() {
    let f = Fixture::new();
    let own = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
    );
    let o = f.owner(0);
    let j = own.binder.open(&o).unwrap();
    let lock = RwLock::new(());
    {
        let g = Graph::link(
            &own.binder,
            &o,
            &j,
            &lock,
            "APP/ROOT",
            &own.config.descriptor,
        )
        .unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&own.binder, &o, &j, &mut sql, None).unwrap();
        rejected(
            &g,
            &mut scope,
            &own.config.descriptor.exports[0],
            "not-int16",
        );
        let mut out = [165; 256];
        assert!(
            g.invoke_with_resources(
                &mut scope,
                &own.config.descriptor.exports[0],
                &["0"],
                Limits {
                    work: 1,
                    calls: 1,
                    depth: 1
                },
                &mut out
            )
            .is_err()
        );
        assert_eq!(out, [165; 256]);
        assert_eq!(ed::event_count(&trace), 0);
    }
    assert_eq!(retire(&own.binder, &o, &j), [0]);
    own.image.close().unwrap();
}
