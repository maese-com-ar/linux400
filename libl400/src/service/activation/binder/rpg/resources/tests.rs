//! Actual emitted RPG compiled by Cargo/Rustc, plus real object construction.
//! Synthetic SQL driver and finite DSPF only. No installed host or image loading.
use super::*;
use crate::service::activation::binder::imports::{Graph, Import, Limits};
use crate::{auth::L400Authority, object, service::activation::tests::Fixture};
use l400_dspf::Event;
use l400_format_bindings::response::exchange::Input;
use l400_rpg_frontend::native::service::BorrowedService;
use l400_sql_session::{Session, Transaction, TransactionState};
use res::{Display, DisplayLoan, Scope, tests as ed};
use std::{fs, path::PathBuf, sync::RwLock};
mod native {
    include!("native.inc");
}
const SOURCE: &str = include_str!("program.rpgle");
const EMITTED: &str = include_str!("native.inc");
type Node = Provider<ed::State>;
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
                scalar: super::super::scalar(p.kind),
                mode: match p.passing {
                    Passing::Reference => Mode::CopyInOut,
                    _ => Mode::Value,
                },
            })
            .collect(),
        result: s.result.map(super::super::scalar),
        context: res::CONTEXT.into(),
    }
}
fn config(req: res::Requirements) -> producer::Config {
    let imports = native::Service::imports();
    producer::Config {
        config_version: 1,
        language: "rpg".into(),
        descriptor: res::descriptor(
            "RPGROOT".into(),
            "own-rpg-resources-static-v1".into(),
            native::Service::signatures().iter().map(export).collect(),
        ),
        profile: res::profile(
            imports
                .iter()
                .map(|s| Import {
                    alias: s.name.clone(),
                    service: "APP/STEP".into(),
                    object_id: "own-rpg-resource-step".into(),
                    artifact_sha256: "a".repeat(64),
                    export: export(s),
                })
                .collect(),
        ),
        requirements: req,
    }
}
fn tools() -> (PathBuf, PathBuf, PathBuf, String) {
    let local = std::env::current_exe().unwrap();
    let selected = std::env::var_os("L400_RESOURCE_RPG_FRONTEND").map(PathBuf::from);
    // Cargo may separate each crate's outputs. In that case the driver
    // exposes the test graph in a fresh dependency directory and checks
    // the Rust type against the exact runtime before passing the digest.
    let deps = selected
        .as_deref()
        .unwrap_or(&local)
        .parent()
        .unwrap()
        .to_path_buf();
    let pinned = std::env::var("L400_RESOURCE_RPG_FRONTEND_SHA256").ok();
    if pinned.is_none() {
        assert_eq!(Some(deps.as_path()), local.parent());
    }
    let paths = fs::read_dir(&deps)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("libl400_rpg_frontend-")
                && p.extension().is_some_and(|x| x == "rlib")
        })
        .collect::<Vec<_>>();
    let frontend = if let Some(path) = selected {
        assert!(path.is_absolute() && path.is_file());
        assert!(
            paths.contains(&path),
            "explicit Cargo-selected frontend rlib required"
        );
        path
    } else {
        assert_eq!(
            paths.len(),
            1,
            "set L400_RESOURCE_RPG_FRONTEND to the exact Cargo compiler-artifact .rlib when multiple variants exist"
        );
        paths[0].clone()
    };
    let hash = crate::storage::file_checksum(&frontend).unwrap();
    if let Some(pinned) = pinned {
        assert_eq!(hash, pinned);
    }
    (
        PathBuf::from(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into())),
        frontend,
        deps,
        hash,
    )
}
fn package(c: &producer::Config, source: &str) -> producer::Package {
    let r = tempfile::tempdir().unwrap();
    let input = r.path().join("own.rpgle");
    fs::write(&input, source).unwrap();
    let work = r.path().join("compile");
    fs::create_dir(&work).unwrap();
    let (rustc, frontend, deps, hash) = tools();
    let t = crate::compiler::service::image::RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: &deps,
        frontend_sha256: &hash,
    };
    let b = producer::compile(c, &input, &work, &t).unwrap();
    producer::Package::decode(&b).unwrap()
}
fn leaf(
    p: &mut Node,
    a: &mut Arguments<'_>,
    c: &mut res::Context<'_, '_, Node>,
) -> Result<Option<String>, String> {
    ed::leaf(p.host_mut()?, a, c)
}
fn rust(c: &producer::Config) -> Registry<Node> {
    let e = c.profile.imports[0].export.clone();
    res::registry(
        res::descriptor(
            "STEP".into(),
            "own-Rust-resource-provider-for-RPG".into(),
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
fn put(f: &Fixture, name: &str, r: &Registry<Node>, id: &str) {
    let source = f.root.path().join("APP/COUNTER");
    let path = f.root.path().join("APP").join(name);
    fs::write(&path, r.artifact().unwrap()).unwrap();
    for a in xattr::list(&source).unwrap() {
        xattr::set(&path, &a, &xattr::get(&source, &a).unwrap().unwrap()).unwrap();
    }
    xattr::set(path, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn setup(f: &Fixture, req: res::Requirements) -> (Binder<Node>, producer::Config) {
    for n in 0..2 {
        let s = f.session(n);
        assert!(
            s.database.is_none()
                && s.interactive_log.is_none()
                && s.batch.is_none()
                && s.messages.is_none()
                && s.writer_channel.is_none()
        );
        assert!(s.directory.starts_with(f.root.path()));
    }
    let mut c = config(req);
    let leaf = rust(&c);
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&leaf.artifact().unwrap());
    let p = package(&c, SOURCE);
    let root = registry::<native::Service, ed::State>(&p, SOURCE, EMITTED).unwrap();
    put(f, "STEP", &leaf, &c.profile.imports[0].object_id);
    put(f, "ROOT", &root, "own-rpg-resource-root");
    (Binder::new(2, 8, vec![root, leaf]).unwrap(), c)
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
    inputs: &[&str],
) -> Reply {
    let mut out = [165; 1024];
    let n = g
        .invoke_with_resources(scope, e, inputs, limits(), &mut out)
        .unwrap();
    assert!(out[n..].iter().all(|v| *v == 165));
    serde_json::from_slice(&out[..n]).unwrap()
}
fn reject(g: &Graph<'_, Node>, scope: &mut Scope<'_, ed::Synthetic>, e: &Export, input: &[&str]) {
    let mut out = [165; 1024];
    assert!(
        g.invoke_with_resources(scope, e, input, limits(), &mut out)
            .is_err()
    );
    assert_eq!(out, [165; 1024]);
}
#[test]
fn actual_rpg_emission_native_object_and_static_service_are_exactly_associated() {
    let c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let e = producer::prepare(&c, SOURCE).unwrap();
    assert_eq!(e.rust, EMITTED);
    assert!(!e.rust.contains("ControlBudget::new"));
    assert!(!e.rust.contains("Program::execute"));
    let p = package(&c, SOURCE);
    p.verify_source(SOURCE, EMITTED).unwrap();
    p.validate_against(&c).unwrap();
    assert_eq!(
        p.tables().passing[0],
        vec!["value", "reference", "reference", "const"]
    );
    assert_eq!(p.report()["module_executed"], false);
    assert_eq!(p.report()["C_ABI3_entry"], false);
    assert_eq!(&p.module()[..4], b"\x7fELF");
    assert!(producer::Package::decode(p.bytes()).is_ok());
    assert!(crate::compiler::service::resources::Package::decode(p.bytes()).is_err());
    assert!(crate::compiler::service::borrowed::native::Package::decode(p.bytes()).is_err());
    registry::<native::Service, ()>(&p, SOURCE, EMITTED).unwrap();
    assert!(
        p.verify_source(&SOURCE.replace("Calls += 1", "Calls += 2"), EMITTED)
            .is_err()
    );
}
#[test]
fn config_types_profiles_aliases_and_native_const_modes_reject_incompatibilities() {
    let c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    for case in 0..7 {
        let mut bad = c.clone();
        match case {
            0 => bad.config_version = 2,
            1 => bad.language = "cobol".into(),
            2 => bad.profile.profile_version = 1,
            3 => bad.descriptor.descriptor_version = 2,
            4 => bad.descriptor.exports[0].parameters[1].mode = Mode::CopyOut,
            5 => bad.profile.imports[0].alias = "OTHER".into(),
            _ => bad.profile.imports[0].export.parameters[1].scalar = Scalar::Int16,
        };
        assert!(producer::prepare(&bad, SOURCE).is_err());
    }
    let e = producer::prepare(&c, SOURCE).unwrap();
    assert!(
        e.tables
            .signatures(&crate::compiler::service::borrowed::native::Plan {
                descriptor: c.descriptor.clone(),
                profile: c.profile.clone()
            })
            .is_err()
    );
    let mut old = c.descriptor.clone();
    old.descriptor_version = 2;
    old.abi = crate::service::activation::binder::imports::ABI.into();
    for export in &mut old.exports {
        export.context = crate::service::activation::binder::imports::CONTEXT.into();
    }
    assert!(
        borrowed::validate_tables(
            &old,
            &res::profile(vec![]),
            &native::Service::signatures(),
            &[]
        )
        .is_err()
    );
    let legacy = Profile {
        profile_version: 1,
        context: crate::service::activation::binder::imports::CONTEXT.into(),
        imports: vec![],
    };
    assert!(borrowed::validate_tables(&old, &legacy, &native::Service::signatures(), &[]).is_ok());
    let source = SOURCE.replace("Note char(8) const", "Note char(8) value");
    let p = package(&c, &source);
    let emitted = producer::prepare(&c, &source).unwrap().rust;
    assert!(registry::<native::Service, ()>(&p, &source, &emitted).is_err());
    let mut value = serde_json::to_value(c).unwrap();
    value["install"] = true.into();
    assert!(producer::Config::decode(&serde_json::to_vec(&value).unwrap()).is_err());
}
#[test]
fn native_rpg_calls_sql_and_finite_display_preserving_cf_ca_cancel_and_decimal_types() {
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
        {
            let mut loan =
                DisplayLoan::new("SCREEN".into(), prepared, &mut catalog, &mut screen).unwrap();
            let (b, c) = setup(
                &f,
                res::Requirements {
                    cl: false,
                    sql: true,
                    display: Some(loan.contract().clone()),
                },
            );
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
            b.close(&o, &j).unwrap();
        }
        assert_eq!(screen.reads, 2);
        assert!(screen.events.is_empty());
        assert_eq!(screen.frames.len(), 2);
    }
}
#[test]
fn native_rpg_state_is_private_per_job_and_reclaimed_on_close() {
    let f = Fixture::new();
    let (b, c) = setup(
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
    for (owner, job, n) in [(&o, &j, 2), (&other, &jj, 1)] {
        let g = Graph::link(&b, owner, job, &lock, "APP/ROOT", &c.descriptor).unwrap();
        let (driver, _) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&b, owner, job, &mut sql, None).unwrap();
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
        for _ in 0..n {
            invoke(
                &g,
                &mut scope,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
            );
        }
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some(n.to_string())
        );
    }
    b.close(&o, &j).unwrap();
    b.close(&other, &jj).unwrap();
    let j = b.open(&o).unwrap();
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
        let (driver, _) = ed::Synthetic::new();
        let mut sql = Session::new(driver);
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("0".into())
        );
    }
    b.close(&o, &j).unwrap();
}
#[test]
fn root_types_scope_and_shared_budget_fail_without_partial_outputs() {
    let f = Fixture::new();
    let (b, c) = setup(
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
            let mut foreign = Scope::new(&b, &other, &jj, &mut sql, None).unwrap();
            reject(
                &g,
                &mut foreign,
                &c.descriptor.exports[0],
                &["0", "0.00", "*OFF", "before  "],
            );
        }
        let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
        for input in [
            ["0", "10000000000000000.00", "*OFF", "before  "],
            ["0", "0.00", "*BAD", "before  "],
            ["0", "0.00", "*OFF", "too-long-9"],
        ] {
            reject(&g, &mut scope, &c.descriptor.exports[0], &input);
        }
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
    b.close(&o, &j).unwrap();
    b.close(&other, &jj).unwrap();
}
#[test]
fn late_a3_and_caught_uncertain_sql_withhold_outputs_without_replay() {
    for uncertain in [false, true] {
        let f = Fixture::new();
        let (b, c) = setup(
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
        b.close(&o, &j).unwrap();
    }
}
#[test]
fn module_hash_canonical_form_expected_resources_and_frontend_pin_are_checked() {
    let c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let p = package(&c, SOURCE);
    let mut bytes = p.bytes().to_vec();
    *bytes.last_mut().unwrap() ^= 1;
    assert!(producer::Package::decode(&bytes).is_err());
    assert!(producer::Package::decode(&p.bytes()[..p.bytes().len() - 1]).is_err());
    let mut changed = c.clone();
    changed.profile.imports[0].artifact_sha256 = "0".repeat(64);
    assert!(p.validate_against(&changed).is_err());
    let artifact = Artifact::decode(p.bytes()).unwrap();
    let data = artifact.payload();
    let magic = b"L400RPGRPKG1";
    let start = magic.len() + 4;
    let n = u32::from_le_bytes(data[magic.len()..start].try_into().unwrap()) as usize;
    let recipe: serde_json::Value = serde_json::from_slice(&data[start..start + n]).unwrap();
    let pretty = serde_json::to_vec_pretty(&recipe).unwrap();
    let mut payload = magic.to_vec();
    payload.extend((pretty.len() as u32).to_le_bytes());
    payload.extend(pretty);
    payload.extend(&data[start + n..]);
    let noncanonical = Artifact::encode(&c.descriptor, &payload).unwrap();
    assert!(producer::Package::decode(&noncanonical).is_err());
    let r = tempfile::tempdir().unwrap();
    let input = r.path().join("own.rpgle");
    fs::write(&input, SOURCE).unwrap();
    let work = r.path().join("build");
    fs::create_dir(&work).unwrap();
    let (rustc, frontend, deps, _) = tools();
    let bad = crate::compiler::service::image::RpgImageTools {
        rustc: &rustc,
        frontend: &frontend,
        dependencies: &deps,
        frontend_sha256: &"0".repeat(64),
    };
    assert!(producer::compile(&c, &input, &work, &bad).is_err());
    assert!(fs::read_dir(&work).unwrap().next().is_none());
}
#[test]
fn native_rpg_versions_get_distinct_state_and_stale_reference_is_rejected() {
    let f = Fixture::new();
    let mut c = config(res::Requirements {
        cl: false,
        sql: true,
        display: None,
    });
    let leaf = rust(&c);
    c.profile.imports[0].artifact_sha256 = crate::spool::digest(&leaf.artifact().unwrap());
    let old =
        registry::<native::Service, ed::State>(&package(&c, SOURCE), SOURCE, EMITTED).unwrap();
    let mut newer = c.clone();
    newer.descriptor.producer.push_str("-revision2");
    let new =
        registry::<native::Service, ed::State>(&package(&newer, SOURCE), SOURCE, EMITTED).unwrap();
    put(&f, "STEP", &leaf, &c.profile.imports[0].object_id);
    put(&f, "ROOT", &old, "own-rpg-resource-root");
    let replacement = new.artifact().unwrap();
    let b = Binder::new(2, 8, vec![old, new, leaf]).unwrap();
    let o = f.owner(0);
    let j = b.open(&o).unwrap();
    let lock = RwLock::new(());
    let (driver, trace) = ed::Synthetic::new();
    let mut sql = Session::new(driver);
    let mut scope = Scope::new(&b, &o, &j, &mut sql, None).unwrap();
    {
        let g = Graph::link(&b, &o, &j, &lock, "APP/ROOT", &c.descriptor).unwrap();
        invoke(
            &g,
            &mut scope,
            &c.descriptor.exports[0],
            &["0", "0.00", "*OFF", "before  "],
        );
        assert_eq!(
            invoke(&g, &mut scope, &c.descriptor.exports[1], &[]).result,
            Some("1".into())
        );
        fs::write(f.root.path().join("APP/ROOT"), replacement).unwrap();
        reject(&g, &mut scope, &c.descriptor.exports[1], &[]);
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
            Some("1".into())
        );
    }
    assert_eq!(ed::event_count(&trace), 2);
    drop(scope);
    b.close(&o, &j).unwrap();
}
