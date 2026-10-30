//! Reviewed COBOL source -> GnuCOBOL object -> image -> typed ABI3 resources.
//! No statically linked COBOL module or mocked language result is used.
use super::*;
use crate::compiler::service::{CobolBindings, CobolExport, resources::cobol as compiler};
use crate::service::activation::binder::imports::{Graph, Import, Limits};
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use l400_dspf::Event;
use l400_format_bindings::response::exchange::Input;
use l400_sql_session::{Session, Transaction, TransactionState};
use res::{Display, DisplayLoan, Scope, tests as ed};
use std::{fs, path::PathBuf, sync::RwLock};
type Node = Provider<ed::State>;
pub(in crate::service::activation::binder) const SOURCE: &str = include_str!("program.cob");
unsafe extern "C" {
    fn cob_is_initialized() -> i32;
    fn cob_init(argc: i32, argv: *mut *mut std::ffi::c_char);
    fn cob_tidy() -> i32;
}
fn scope() -> language::Runtime {
    // SAFETY: same existing linked libcob, exclusive owning thread, explicit close.
    unsafe {
        language::Runtime::initialize(language::RuntimeOps {
            initialized: cob_is_initialized,
            init: cob_init,
            tidy: cob_tidy,
        })
    }
    .unwrap()
}
pub(in crate::service::activation::binder) fn config(req: res::Requirements) -> compiler::Config {
    let amount = Scalar::Decimal {
        precision: 18,
        scale: 2,
    };
    let step = Export {
        name: "STEP".into(),
        native_symbol: "own_cob_resource_step".into(),
        semantic_version: 1,
        context: res::CONTEXT.into(),
        parameters: vec![
            Parameter {
                name: "MODE".into(),
                scalar: Scalar::Int16,
                mode: Mode::Value,
            },
            Parameter {
                name: "AMOUNT".into(),
                scalar: amount.clone(),
                mode: Mode::CopyInOut,
            },
        ],
        result: Some(Scalar::Int16),
    };
    let run = Export {
        name: "RUN".into(),
        native_symbol: "own_cob_resource_run".into(),
        parameters: vec![
            step.parameters[0].clone(),
            step.parameters[1].clone(),
            Parameter {
                name: "FLAG".into(),
                scalar: Scalar::Indicator,
                mode: Mode::CopyInOut,
            },
            Parameter {
                name: "NOTE".into(),
                scalar: Scalar::Character { length: 8 },
                mode: Mode::Value,
            },
        ],
        ..step.clone()
    };
    let count = Export {
        name: "COUNT".into(),
        native_symbol: "own_cob_resource_count".into(),
        parameters: vec![],
        ..step.clone()
    };
    let mut field = vec![b' '; 44];
    field[5] = b'A';
    field[18..23].copy_from_slice(b"COUNT");
    field[29..34].copy_from_slice(b"    5");
    field[34] = b'S';
    field[35..37].copy_from_slice(b" 0");
    field[37] = b'O';
    field[38..41].copy_from_slice(b"  1");
    field[41..44].copy_from_slice(b"  1");
    compiler::Config {
        config_version: 1,
        language: "cobol".into(),
        requirements: req,
        descriptor: res::descriptor(
            "COBIMAGEROOT3".into(),
            "own-cobol-image-resource-v1".into(),
            vec![run, count],
        ),
        profile: res::profile(vec![Import {
            alias: "STEP".into(),
            service: "APP/STEP".into(),
            object_id: "own-cob-image-step".into(),
            artifact_sha256: "a".repeat(64),
            export: step,
        }]),
        bindings: CobolBindings {
            state_source: format!(
                "     A          R STATE\n{}\n",
                String::from_utf8(field).unwrap()
            ),
            state_format: "STATE".into(),
            state_prefix: "SSTATE".into(),
            initial: [("COUNT".into(), "0".into())].into(),
            exports: vec![
                CobolExport {
                    name: "RUN".into(),
                    prefix: "CRUN".into(),
                    module: "RESRUN".into(),
                },
                CobolExport {
                    name: "COUNT".into(),
                    prefix: "CCOUNT".into(),
                    module: "RESCOUNT".into(),
                },
            ],
        },
        imports: vec![compiler::ImportBinding {
            alias: "STEP".into(),
            prefix: "ISTEP".into(),
        }],
    }
}
pub(in crate::service::activation::binder) fn runtime(
    bundle: &compiler::Bundle,
) -> runtime::Approval {
    let mut names = bundle
        .receipt()
        .manifest
        .requirements
        .needed
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    names.push("libcob.so.4");
    names.sort();
    names.dedup();
    let modules = runtime::capture_closure(&names).unwrap();
    for m in &modules {
        assert!(
            m.path.starts_with("/usr/lib")
                || m.path
                    .starts_with("/workspace/.linux400-env/sysroot/usr/lib")
        );
    }
    unsafe {
        runtime::Approval::reviewed_resident_modules(modules)
            .unwrap()
            .with_reviewed_cobol_host()
    }
}
fn leaf(
    p: &mut Node,
    a: &mut Arguments<'_>,
    c: &mut res::Context<'_, '_, Node>,
) -> Result<Option<String>, String> {
    ed::leaf(p.host_mut()?, a, c)
}
fn rust(c: &compiler::Config) -> Registry<Node> {
    let e = c.profile.imports[0].export.clone();
    res::registry(
        res::descriptor(
            "STEP".into(),
            "own-Rust-resource-for-loaded-COBOL".into(),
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
    bundle: compiler::Bundle,
    runtime: runtime::Approval,
    image: Image,
}
pub(in crate::service::activation::binder) fn construct(
    c: &compiler::Config,
    source: &str,
) -> (tempfile::TempDir, compiler::Bundle) {
    let files = tempfile::tempdir().unwrap();
    for n in ["compile", "image"] {
        fs::create_dir(files.path().join(n)).unwrap();
    }
    fs::write(files.path().join("own.cob"), source).unwrap();
    fs::write(
        files.path().join("config.json"),
        serde_json::to_vec(c).unwrap(),
    )
    .unwrap();
    let cobc = PathBuf::from(std::env::var_os("COBC").unwrap());
    let package = compiler::compile(
        &files.path().join("own.cob"),
        &files.path().join("config.json"),
        &files.path().join("compile"),
        &cobc,
        &[],
    )
    .unwrap();
    let built = compiler::build(&package, &files.path().join("image")).unwrap();
    let bundle = compiler::Bundle::new(&package, built).unwrap();
    (files, bundle)
}
fn own(c: &compiler::Config, source: &str, scope: &language::Runtime) -> Own {
    let (files, bundle) = construct(c, source);
    let runtime = runtime(&bundle);
    if let Some(path) = std::env::var_os("L400_NATIVE_EVIDENCE_DIR") {
        let digest = crate::spool::digest(&bundle.bytes().unwrap());
        fs::write(
            PathBuf::from(path).join(format!("cobol-resource-image-{}.json", &digest[..16])),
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
    // SAFETY: exact source above is our reviewed fixed COBOL fixture (or the
    // explicit add20 body revision below), generated bridge and own compiler.
    let approval = unsafe { Approval::reviewed_project_build(bundle.receipt().clone()) }.unwrap();
    let private = tempfile::tempdir_in(files.path()).unwrap();
    let image = Image::open(&approval, &runtime, scope, &bundle, c, private.path()).unwrap();
    let _ = private.keep();
    Own {
        files,
        bundle,
        runtime,
        image,
    }
}
fn setup(
    f: &Fixture,
    req: res::Requirements,
    scope: &language::Runtime,
) -> (Own, Binder<Node>, compiler::Config) {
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
    let own = own(&c, SOURCE, scope);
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
        "own-cobol-image-root",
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
fn loaded_cobol_object_runs_sql_and_finite_dspf_cf_ca_cancel_with_exact_types() {
    for (key, amount, result) in [
        (Some(17), "9007199254740992.03", "1"),
        (Some(12), "37.00", "1"),
        (None, "37.00", "3"),
    ] {
        let mut rt = scope();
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
                &rt,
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
        rt.close().unwrap();
        assert_eq!(unsafe { cob_is_initialized() }, 0);
        assert_eq!(own.image.status().unwrap().phase, Phase::Closed);
    }
}
#[test]
fn changed_cobol_source_proves_loaded_body_and_versions_have_private_lifecycle() {
    let mut rt = scope();
    let f = Fixture::new();
    let (first, b_unused, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        &rt,
    );
    drop(b_unused);
    let mut newer = c.clone();
    newer.descriptor.producer.push_str("-revision2");
    let source = SOURCE.replace("add 1 to count-value", "add 20 to count-value");
    assert_ne!(source, SOURCE);
    let second = own(&newer, &source, &rt);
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
            "own-cobol-image-root",
        );
        reject(&old, &mut scope, &c.descriptor.exports[1], &[]);
    }
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &newer.descriptor).unwrap();
        assert_eq!(
            invoke(&g, &mut scope, &newer.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
        invoke(
            &g,
            &mut scope,
            &newer.descriptor.exports[0],
            &["0", "0.00", "*OFF", "before  "],
        );
        assert_eq!(
            invoke(&g, &mut scope, &newer.descriptor.exports[1], &[]).result,
            Some("20".into())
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
            Some("0".into())
        );
    }
    assert_eq!(ed::event_count(&trace), 2);
    assert!(matches!(second.image.close(), Err(Error::Busy)));
    assert_eq!(second.image.status().unwrap().phase, Phase::Draining);
    retire(&b, &o, &j);
    retire(&b, &other, &jj);
    first.image.close().unwrap();
    second.image.close().unwrap();
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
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
fn loaded_cobol_types_budget_and_foreign_scope_fail_without_output() {
    let mut rt = scope();
    let f = Fixture::new();
    let (own, b, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        &rt,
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
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn loaded_cobol_late_a3_and_caught_sql_uncertainty_withhold_output_without_replay() {
    for uncertain in [false, true] {
        let mut rt = scope();
        let f = Fixture::new();
        let (own, b, c) = setup(
            &f,
            res::Requirements {
                cl: false,
                sql: true,
                display: None,
            },
            &rt,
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
        rt.close().unwrap();
        assert_eq!(unsafe { cob_is_initialized() }, 0);
    }
}
#[test]
fn image_bundle_pins_abi_runtime_and_metadata_reject_before_mapping() {
    let mut rt = scope();
    let f = Fixture::new();
    let (own, b, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        &rt,
    );
    let bytes = own.bundle.bytes().unwrap();
    let decoded = compiler::Bundle::decode(&bytes).unwrap();
    assert_eq!(decoded.bytes().unwrap(), bytes);
    assert!(super::super::build::Bundle::decode(&bytes).is_err());
    let mut bad = bytes.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(compiler::Bundle::decode(&bad).is_err());
    let workspace = tempfile::tempdir_in(own.files.path()).unwrap();
    let approval =
        unsafe { Approval::reviewed_project_build(own.bundle.receipt().clone()) }.unwrap();
    let mut wrong = c.clone();
    wrong.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(
        Image::open(
            &approval,
            &own.runtime,
            &rt,
            &decoded,
            &wrong,
            workspace.path()
        )
        .is_err()
    );
    let mut receipt = own.bundle.receipt().clone();
    receipt.image_sha256 = "0".repeat(64);
    let approval = unsafe { Approval::reviewed_project_build(receipt) }.unwrap();
    assert!(Image::open(&approval, &own.runtime, &rt, &decoded, &c, workspace.path()).is_err());
    assert_eq!(fs::read_dir(workspace.path()).unwrap().count(), 0);
    let mut receipt = own.bundle.receipt().clone();
    receipt.manifest.abi = "l400-cobol-borrowed-image-v1".into();
    assert!(receipt.validate().is_err());
    drop(b);
    own.image.close().unwrap();
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}

#[test]
fn construction_is_inactive_and_config_frames_and_modules_reject_mismatches() {
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    let c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let (_files, bundle) = construct(&c, SOURCE);
    assert_eq!(unsafe { cob_is_initialized() }, 0);
    assert!(
        crate::compiler::service::borrowed::cobol::Bundle::decode(&bundle.bytes().unwrap())
            .is_err()
    );
    let mut bad = c.clone();
    bad.profile.profile_version = 1;
    assert!(bad.state().is_err());
    let mut bad = c.clone();
    bad.descriptor.descriptor_version = 2;
    assert!(bad.state().is_err());
    let mut bad = c.clone();
    bad.imports[0].alias = "OTHER".into();
    assert!(bad.state().is_err());
    let mut bad = c.clone();
    bad.bindings.exports[1].module = bad.bindings.exports[0].module.clone();
    assert!(bad.state().is_err());
    let mut bad = c.clone();
    bad.bindings.exports[1].prefix = bad.bindings.exports[0].prefix.clone();
    assert!(bad.state().is_err());
    let mut bad = c.clone();
    bad.descriptor.exports[0].parameters[3].scalar = Scalar::Character { length: 256 };
    assert!(bad.state().is_err());
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn module_and_runtime_leases_reject_nested_entry_and_drain_without_effects() {
    let mut rt = scope();
    let f = Fixture::new();
    let (own, b, c) = setup(
        &f,
        res::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        &rt,
    );
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
        let (driver, trace) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        rt.run("RESRUN", || {
            reject(
                &g,
                &mut scope,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
            )
        })
        .unwrap();
        assert_eq!(ed::event_count(&trace), 0);
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
    }
    assert!(matches!(own.image.close(), Err(Error::Busy)));
    assert!(matches!(rt.close(), Err(Error::Busy)));
    retire(&b, &o, &j);
    own.image.close().unwrap();
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
#[test]
fn runtime_generation_pins_change_and_next_owned_scope_starts_with_private_state() {
    let mut c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let leaf = rust(&c);
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&leaf.artifact().unwrap());
    let (_files, bundle) = construct(&c, SOURCE);
    let approved = unsafe { Approval::reviewed_project_build(bundle.receipt().clone()) }.unwrap();
    let mut previous = None;
    for _ in 0..2 {
        let mut rt = scope();
        let reviewed = runtime(&bundle);
        let workspace = tempfile::tempdir().unwrap();
        let image = Image::open(&approved, &reviewed, &rt, &bundle, &c, workspace.path()).unwrap();
        let artifact = image.artifact().unwrap();
        if let Some(old) = previous.take() {
            assert_ne!(old, artifact);
        }
        previous = Some(artifact.clone());
        let f = Fixture::new();
        put(&f, "ROOT", &artifact, "own-cobol-image-root");
        put(
            &f,
            "STEP",
            &leaf.artifact().unwrap(),
            &c.profile.imports[0].object_id,
        );
        let b = Binder::new(1, 4, vec![image.registry::<ed::State>().unwrap(), rust(&c)]).unwrap();
        let o = f.owner(0);
        let j = b.open(&o).unwrap();
        let lock = RwLock::new(());
        {
            let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
            let (driver, trace) = ed::Synthetic::new();
            let mut sql = Session::new(driver);
            let mut loan = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
            assert_eq!(
                invoke(&g, &mut loan, &c.descriptor.exports[1], &[]).result,
                Some("0".into())
            );
            invoke(
                &g,
                &mut loan,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
            );
            assert_eq!(ed::event_count(&trace), 1);
        }
        retire(&b, &o, &j);
        image.close().unwrap();
        rt.close().unwrap();
        assert_eq!(unsafe { cob_is_initialized() }, 0);
        assert!(Image::open(&approved, &reviewed, &rt, &bundle, &c, workspace.path()).is_err());
    }
}

#[test]
fn mixed_host_invokes_own_cobol_carrier_and_rust_dependency() {
    use res::{
        host::{Admission, Host},
        mixed,
    };
    let mut rt = scope();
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
    let built = own(&c, SOURCE, &rt);
    let registry = built.image.mixed_registry().unwrap();
    assert_eq!(
        mixed::Manifest::decode(&registry.artifact().unwrap())
            .unwrap()
            .language,
        mixed::Language::Cobol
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
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}

#[test]
fn job_lifecycle_owns_cobol_image_and_disposes_state_before_logical_close() {
    use res::{
        host::{lifecycle::Registration, tests::attach_port},
        mixed,
    };
    let mut rt = scope();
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
    let own = own(&c, SOURCE, &rt);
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
        Registration::cobol("APP/ROOT".into(), "own-lifecycle-root".into(), own.image).unwrap(),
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
    rt.close().unwrap();
    assert_eq!(unsafe { cob_is_initialized() }, 0);
}
