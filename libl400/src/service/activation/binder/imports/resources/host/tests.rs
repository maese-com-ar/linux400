//! Finite in-process host/real Session tests. JobSession is a synthetic protocol
//! fixture, never Database::open_job, installed worker, history or recovery.
use super::super::{job::JobLoan, tests as ed};
use super::*;
use crate::{
    auth::L400Authority,
    data::{self, ResourceBinding, ResourceDialect},
    embedded_sql::{self, wire},
    object,
    service::activation::{
        binder::{Export, Mode, Parameter, Reply, Scalar},
        tests::Fixture,
    },
};
use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
fn export() -> Export {
    Export {
        name: "RUN".into(),
        native_symbol: "own_resource_host_run".into(),
        semantic_version: 1,
        parameters: vec![
            Parameter {
                name: "MODE".into(),
                mode: Mode::Value,
                scalar: Scalar::Int16,
            },
            Parameter {
                name: "AMOUNT".into(),
                mode: Mode::CopyOut,
                scalar: Scalar::Decimal {
                    precision: 18,
                    scale: 2,
                },
            },
        ],
        result: Some(Scalar::Int16),
        context: CONTEXT.into(),
    }
}
fn linked(
    _: &mut ed::State,
    a: &mut Arguments<'_>,
    c: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let mode = a.get(0)?.to_string();
    let mut response = None;
    c.invoke("LEAF", &[&mode], |r| response = Some(r))?;
    let r = response.ok_or("No accepted response")?;
    for (i, v) in r.values {
        a.set(i as usize, v)?;
    }
    Ok(r.result)
}
fn reg(name: &str, imports: Vec<Import>, generation: u8, root: bool) -> Registry<mixed::State> {
    mixed::rust_registry(
        descriptor(
            name.into(),
            "own-Rust-resource-host-fixture".into(),
            vec![export()],
        ),
        profile(imports),
        Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        vec![generation],
        if root {
            linked
        } else {
            ed::leaf::<mixed::State>
        },
        || Ok(ed::state()),
    )
    .unwrap()
}
fn install(f: &Fixture, name: &str, id: &str, bytes: &[u8]) {
    let base = f.root.path().join("APP/COUNTER");
    let target = f.root.path().join("APP").join(name);
    fs::write(&target, bytes).unwrap();
    for attr in xattr::list(&base).unwrap() {
        xattr::set(&target, &attr, &xattr::get(&base, &attr).unwrap().unwrap()).unwrap();
    }
    xattr::set(target, object::L400_ID_ATTR, id.as_bytes()).unwrap();
}
fn host(f: &Fixture) -> Host {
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
    Host::new(
        4,
        8,
        vec![
            Admission::new("APP/ROOT".into(), "root-id".into(), root).unwrap(),
            Admission::new("APP/LEAF".into(), "leaf-id".into(), leaf).unwrap(),
        ],
    )
    .unwrap()
}
fn invoke<D: Driver>(c: &mut Caller<'_, '_, D>, root: &Root, mode: &str) -> Result<Reply, Error> {
    let mut out = [165; 512];
    let n = c.invoke(
        root,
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
fn caller_nested_transactions_cursors_and_explicit_retirement_share_one_session() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let (d, trace) = ed::Synthetic::new();
    let mut sql = Session::new(d);
    let mut c = h.borrow(&o, &mut sql).unwrap();
    c.session().transaction(sql::Transaction::Begin).unwrap();
    assert_eq!(
        invoke(&mut c, &h.roots()[0], "0").unwrap().values,
        vec![(1, "37.00".into())]
    );
    assert_eq!(
        invoke(&mut c, &h.roots()[0], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("2")
    );
    invoke(&mut c, &h.roots()[0], "5").unwrap();
    invoke(&mut c, &h.roots()[0], "6").unwrap();
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Active
    );
    invoke(&mut c, &h.roots()[0], "1").unwrap();
    assert_eq!(c.session().transaction_state(), sql::TransactionState::Idle);
    c.session().transaction(sql::Transaction::Begin).unwrap();
    invoke(&mut c, &h.roots()[0], "2").unwrap();
    let before = ed::event_count(&trace);
    let states = c.close().unwrap();
    assert_eq!(states.len(), 2);
    assert!(c.close().is_err());
    assert!(invoke(&mut c, &h.roots()[0], "0").is_err());
    for s in states {
        assert_eq!(s.language(), mixed::Language::Rust);
        s.dispose().unwrap();
    }
    assert_eq!(ed::event_count(&trace), before);
}
#[test]
fn caller_jobs_and_versions_are_isolated_and_catalog_pins_precede_constructors() {
    let f = Fixture::new();
    let h = host(&f);
    let a = f.owner(0);
    let b = f.owner(1);
    let (d, _) = ed::Synthetic::new();
    let (e, _) = ed::Synthetic::new();
    let mut x = Session::new(d);
    let mut y = Session::new(e);
    let mut ca = h.borrow(&a, &mut x).unwrap();
    let mut cb = h.borrow(&b, &mut y).unwrap();
    assert_eq!(
        invoke(&mut ca, &h.roots()[0], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        invoke(&mut cb, &h.roots()[0], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("1")
    );
    let newer = reg("ROOT", vec![], 2, false);
    install(&f, "ROOT", "replacement-id", &newer.artifact().unwrap());
    assert!(invoke(&mut ca, &h.roots()[0], "0").is_err());
    let states = ca.close().unwrap();
    assert_eq!(states.len(), 2);
    for s in states {
        s.dispose().unwrap();
    }
    for s in cb.close().unwrap() {
        s.dispose().unwrap();
    }
}
#[test]
fn foreign_root_missing_export_and_revoked_entry_leave_output_untouched() {
    let f = Fixture::new();
    let h = host(&f);
    let foreign = host(&f);
    let o = f.owner(0);
    let (d, _) = ed::Synthetic::new();
    let mut sql = Session::new(d);
    let mut c = h.borrow(&o, &mut sql).unwrap();
    let mut out = [165; 512];
    assert!(
        c.invoke(
            &foreign.roots()[0],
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
    assert!(
        c.invoke(
            &h.roots()[0],
            "MISSING",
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
    f.rights("APP/LEAF", L400Authority::Exclude);
    assert!(
        c.invoke(
            &h.roots()[0],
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
    assert!(c.close().unwrap().is_empty()); // No constructor on any preflight rejection.
}
#[test]
fn late_revocation_rejects_acceptance_without_replay_or_transaction_cleanup() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let (mut d, trace) = ed::Synthetic::new();
    let path = f.root.path().join("APP/LEAF");
    let profile = f.session(0).context.identity.profile.clone();
    d.hook = Some(Box::new(move || {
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
    let mut sql = Session::new(d);
    let mut c = h.borrow(&o, &mut sql).unwrap();
    c.session().transaction(sql::Transaction::Begin).unwrap();
    let mut out = [165; 512];
    assert!(
        c.invoke(
            &h.roots()[0],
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
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Active
    );
    assert_eq!(ed::event_count(&trace), 2);
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
    assert_eq!(ed::event_count(&trace), 2);
}
#[test]
fn caught_unknown_stays_unusable_across_entries_and_close_never_replays() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let (mut d, trace) = ed::Synthetic::new();
    d.uncertain = true;
    let mut sql = Session::new(d);
    let mut c = h.borrow(&o, &mut sql).unwrap();
    assert!(invoke(&mut c, &h.roots()[0], "4").is_err());
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Unknown
    );
    assert!(invoke(&mut c, &h.roots()[0], "0").is_err());
    assert_eq!(ed::event_count(&trace), 1);
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
    assert_eq!(ed::event_count(&trace), 1);
}
#[test]
fn abi3_carrier_manifest_is_data_and_rejects_mutation_and_abi2() {
    let r = reg("LEAF", vec![], 1, false);
    let a = r.artifact().unwrap();
    let m = mixed::Manifest::decode(&a).unwrap();
    assert_eq!(m.language, mixed::Language::Rust);
    assert_eq!(m.descriptor.descriptor_version, 3);
    let mut broken = a.clone();
    broken.pop();
    assert!(mixed::Manifest::decode(&broken).is_err());
    let d = crate::service::activation::binder::imports::descriptor(
        "OLD".into(),
        "ABI2".into(),
        vec![],
    );
    assert!(
        crate::service::activation::binder::Artifact::encode(&d, b"old").is_err()
            || mixed::Manifest::decode(
                &crate::service::activation::binder::Artifact::encode(&d, b"old").unwrap()
            )
            .is_err()
    );
}
// Synthetic JobSession implementing only the typed SQL protocol; any accidental
// installed command/CALL path panics. Server is the real finite wire state machine.
struct Backend {
    hook: Option<Box<dyn FnMut() + Send>>,
    tx: wire::Tx,
    log: Arc<Mutex<Vec<String>>>,
    unknown: Arc<AtomicBool>,
}
impl embedded_sql::Backend for Backend {
    fn transaction_state(&mut self) -> Result<wire::Tx, wire::Fault> {
        Ok(self.tx)
    }
    fn usable(&self) -> bool {
        self.tx != wire::Tx::Unknown
    }
    fn execute(&mut self, q: &wire::Query) -> Result<wire::Reply, wire::Fault> {
        self.log.lock().unwrap().push(format!("sql:{}", q.sql));
        if let Some(hook) = &mut self.hook {
            hook();
        }
        if self.unknown.load(Ordering::Relaxed) {
            self.tx = wire::Tx::Unknown;
            return Err(wire::Fault::unknown("synthetic unknown; never replay"));
        }
        Ok(wire::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("37".into())]],
        })
    }
    fn transaction(&mut self, c: wire::Control) -> Result<(), wire::Fault> {
        self.log.lock().unwrap().push(format!("{c:?}"));
        self.tx = if c == wire::Control::Begin {
            wire::Tx::Active
        } else {
            wire::Tx::Idle
        };
        Ok(())
    }
    fn open(&mut self, n: &str, _: &wire::Query) -> Result<usize, wire::Fault> {
        self.log.lock().unwrap().push(format!("open:{n}"));
        Ok(1)
    }
    fn fetch(&mut self, n: &str, _: usize, _: &wire::Bounds) -> Result<wire::Reply, wire::Fault> {
        self.log.lock().unwrap().push(format!("fetch:{n}"));
        Ok(wire::Reply::Rows {
            columns: 1,
            rows: vec![vec![Some("41".into())]],
        })
    }
    fn close(&mut self, n: &str) -> Result<(), wire::Fault> {
        self.log.lock().unwrap().push(format!("close:{n}"));
        Ok(())
    }
}
struct Port {
    binding: Option<ResourceBinding>,
    label: &'static str,
    server: embedded_sql::Server,
    backend: Backend,
    exchanges: Arc<Mutex<Vec<(wire::Request, String)>>>,
    changed: Arc<AtomicBool>,
    malformed: Arc<AtomicBool>,
    health: data::ResourceHealth,
}
pub(in crate::service::activation::binder) fn attach_port(
    session: &mut crate::service::Session,
    owner: &Owner,
) -> Arc<Mutex<Vec<(wire::Request, String)>>> {
    assert!(
        session.database.is_none() && session.interactive_log.is_none() && session.batch.is_none()
    );
    let port = Port::new(owner);
    let trace = port.exchanges.clone();
    session.database = Some(Box::new(port));
    trace
}
impl Port {
    fn new(o: &Owner) -> Self {
        Self {
            binding: Some(ResourceBinding {
                uid: o.uid,
                job_id: o.job().as_str().into(),
                dialect: ResourceDialect::PostgreSqlJobV1,
            }),
            label: "postgresql",
            server: Default::default(),
            backend: Backend {
                hook: None,
                tx: wire::Tx::Idle,
                log: Default::default(),
                unknown: Default::default(),
            },
            exchanges: Default::default(),
            changed: Default::default(),
            malformed: Default::default(),
            health: data::ResourceHealth::new(),
        }
    }
}
impl data::CatalogLookup for Port {
    fn contains_file(&self, _: &str, _: &str) -> data::Result<bool> {
        panic!("No installed catalog query")
    }
}
impl data::JobSession for Port {
    fn resource_binding(&self) -> Option<ResourceBinding> {
        let mut b = self.binding.clone()?;
        if self.changed.load(Ordering::Relaxed) {
            b.job_id = "different-job".into();
        }
        Some(b)
    }
    fn resource_health(&self) -> Option<data::ResourceHealth> {
        Some(self.health.clone())
    }
    fn catalog_backend(&self) -> &'static str {
        self.label
    }
    fn embedded_exchange(&mut self, r: wire::Request, l: &str) -> wire::Envelope {
        self.exchanges.lock().unwrap().push((r.clone(), l.into()));
        let status = matches!(r.operation, wire::Op::Status);
        let mut envelope = self.server.dispatch(&mut self.backend, r);
        if self.malformed.load(Ordering::Relaxed) && !status {
            envelope.backend = "invalid-envelope".into();
        }
        envelope
    }
    fn execute_command(
        &mut self,
        _: &str,
        _: &str,
        _: &str,
    ) -> data::Result<crate::service::CommandOutput> {
        panic!("No commands")
    }
    fn manages_authority(&self, _: &str) -> data::Result<bool> {
        panic!("No command routing")
    }
    fn catalog_rows(&self, _: &str, _: &str) -> data::Result<Vec<data::CatalogRow>> {
        panic!("No installed catalog")
    }
    fn change_catalog(&mut self, _: &str, _: &str, _: i64, _: &str, _: &str) -> data::Result<()> {
        panic!("No mutations")
    }
    fn copy_file(&mut self, _: &str, _: &str, _: i64, _: data::CopyTarget<'_>) -> data::Result<()> {
        panic!("No copies")
    }
    fn check_integrity(
        &mut self,
        _: &str,
        _: &str,
        _: Option<&str>,
    ) -> data::Result<crate::service::CommandOutput> {
        panic!("No installed integrity")
    }
    fn enter_call(&mut self) {
        panic!("No installed CALL")
    }
    fn leave_call(&mut self) {
        panic!("No installed CALL")
    }
}
#[test]
fn borrowed_job_rejects_uid_job_dialect_or_library_before_status_exchange() {
    let f = Fixture::new();
    let o = f.owner(0);
    for case in 0..5 {
        let mut p = Port::new(&o);
        match case {
            0 => p.binding = None,
            1 => p.binding.as_mut().unwrap().uid += 1,
            2 => p.binding.as_mut().unwrap().job_id = "other".into(),
            3 => p.label = "unsupported-db2-not-implemented",
            _ => (),
        };
        let calls = p.exchanges.clone();
        assert!(JobLoan::borrow(&o, &mut p, if case == 4 { "bad/lib" } else { "APP" }).is_err());
        assert!(calls.lock().unwrap().is_empty());
    }
}
#[test]
fn authenticated_job_loan_reuses_one_scope_and_allows_callee_explicit_commit() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let mut port = Port::new(&o);
    let calls = port.exchanges.clone();
    let log = port.backend.log.clone();
    {
        let mut loan = JobLoan::borrow(&o, &mut port, "APP").unwrap();
        assert!(loan.session(&f.owner(1)).is_err());
        let mut c = h.borrow_job(&o, &mut loan).unwrap();
        c.session().transaction(sql::Transaction::Begin).unwrap();
        invoke(&mut c, &h.roots()[0], "0").unwrap();
        invoke(&mut c, &h.roots()[0], "5").unwrap();
        assert_eq!(
            invoke(&mut c, &h.roots()[0], "6").unwrap().values,
            vec![(1, "41.00".into())]
        );
        invoke(&mut c, &h.roots()[0], "1").unwrap();
        assert_eq!(c.session().transaction_state(), sql::TransactionState::Idle);
        for s in c.close().unwrap() {
            s.dispose().unwrap();
        }
    }
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls
            .iter()
            .filter(|(r, _)| matches!(r.operation, wire::Op::Status))
            .count(),
        1
    );
    assert!(calls.iter().all(|(_, l)| l == "APP"));
    assert!(calls.iter().skip(1).all(|(r, _)| r.scope == 1));
    assert_eq!(log.lock().unwrap().last().unwrap(), "Commit");
}
#[test]
fn borrowed_job_changed_identity_is_fail_closed_and_never_retried() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let mut port = Port::new(&o);
    let changed = port.changed.clone();
    let calls = port.exchanges.clone();
    let mut loan = JobLoan::borrow(&o, &mut port, "APP").unwrap();
    let mut c = h.borrow_job(&o, &mut loan).unwrap();
    changed.store(true, Ordering::Relaxed);
    assert!(invoke(&mut c, &h.roots()[0], "0").is_err());
    assert!(invoke(&mut c, &h.roots()[0], "0").is_err());
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Unknown
    );
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}
#[test]
fn borrowed_job_unknown_is_sticky_without_cleanup_on_close_or_drop() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let mut port = Port::new(&o);
    let unknown = port.backend.unknown.clone();
    let calls = port.exchanges.clone();
    {
        let mut loan = JobLoan::borrow(&o, &mut port, "APP").unwrap();
        let mut c = h.borrow_job(&o, &mut loan).unwrap();
        c.session().transaction(sql::Transaction::Begin).unwrap();
        unknown.store(true, Ordering::Relaxed);
        assert!(invoke(&mut c, &h.roots()[0], "4").is_err());
        assert!(invoke(&mut c, &h.roots()[0], "0").is_err());
        assert_eq!(
            c.session().transaction_state(),
            sql::TransactionState::Unknown
        );
        for s in c.close().unwrap() {
            s.dispose().unwrap();
        }
    }
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert!(JobLoan::borrow(&o, &mut port, "APP").is_err());
    assert_eq!(calls.lock().unwrap().len(), 3); // poisoned job refuses even a new STATUS
}
#[cfg(feature = "native-service-resource-image-tests")]
#[test]
fn approved_own_c_carrier_calls_rust_through_host_with_real_finite_display() {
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
        let operation = ed::prepared(&mut catalog);
        let mut screen = ed::Screen {
            events: [
                Input::Event(Event::Replace("9007199254740992.03".into())),
                key.map_or(Input::Cancel, |k| Input::Event(Event::Function(k))),
            ]
            .into(),
            ..Default::default()
        };
        let mut display =
            DisplayLoan::new("SCREEN".into(), operation, &mut catalog, &mut screen).unwrap();
        let mut config = producer::tests::config();
        config.requirements = Requirements {
            cl: false,
            sql: true,
            display: Some(display.contract().clone()),
        };
        let e = config.profile.imports[0].export.clone();
        let rust = mixed::rust_registry(
            descriptor("STEP".into(), "own-host-Rust-source".into(), vec![e]),
            profile(vec![]),
            config.requirements.clone(),
            include_bytes!("tests.rs").to_vec(),
            ed::leaf::<mixed::State>,
            || Ok(ed::state()),
        )
        .unwrap();
        config.profile.imports[0].artifact_sha256 = crate::spool::digest(&rust.artifact().unwrap());
        install(
            &f,
            "STEP",
            &config.profile.imports[0].object_id,
            &rust.artifact().unwrap(),
        );
        let files = tempfile::tempdir().unwrap();
        for dir in ["compile", "link"] {
            fs::create_dir(files.path().join(dir)).unwrap();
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
            &config,
            &files.path().join("fixture.c"),
            &[],
            &files.path().join("compile"),
        )
        .unwrap();
        let built = producer::native_image::build(&package, &files.path().join("link")).unwrap();
        // SAFETY: exact fixed project fixture.c plus reviewed image-shim.inc,
        // compiled above in private fixture ancestry. Hash alone is not approval.
        let approval =
            unsafe { image::Approval::reviewed_project_build(built.receipt.clone()) }.unwrap();
        let bundle = producer::native_image::Bundle::new(&package, built).unwrap();
        let stage = tempfile::tempdir_in(files.path()).unwrap();
        let native = image::Image::open(&approval, &bundle, &config, stage.path()).unwrap();
        let mixed = native.mixed_registry().unwrap();
        assert_eq!(
            mixed::Manifest::decode(&mixed.artifact().unwrap())
                .unwrap()
                .language,
            mixed::Language::C
        );
        install(&f, "ROOT", "c-root-id", &mixed.artifact().unwrap());
        let h = Host::new(
            2,
            8,
            vec![
                Admission::new("APP/ROOT".into(), "c-root-id".into(), mixed).unwrap(),
                Admission::new(
                    "APP/STEP".into(),
                    config.profile.imports[0].object_id.clone(),
                    rust,
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let o = f.owner(0);
        let (d, trace) = ed::Synthetic::new();
        let mut sql = Session::new(d);
        let mut c = h.borrow(&o, &mut sql).unwrap();
        c.session().transaction(sql::Transaction::Begin).unwrap();
        let mut out = [165; 512];
        let n = c
            .invoke(
                &h.roots()[0],
                &config.descriptor.exports[0].name,
                &["9"],
                Limits {
                    work: 40,
                    calls: 8,
                    depth: 4,
                },
                &mut out,
                Some(&mut display),
            )
            .unwrap();
        let response: Reply = serde_json::from_slice(&out[..n]).unwrap();
        assert_eq!(response.values, vec![(1, amount.into())]);
        assert_eq!(response.result.as_deref(), Some(result));
        assert_eq!(
            c.session().transaction_state(),
            sql::TransactionState::Active
        );
        assert_eq!(ed::event_count(&trace), 2);
        for state in c.close().unwrap() {
            state.dispose().unwrap();
        }
        native.close().unwrap();
        drop(display);
        assert_eq!(screen.reads, 2);
        assert!(screen.events.is_empty());
    }
}

#[test]
fn session_field_bridge_borrows_the_exact_fixture_port_and_rejects_foreign_owner() {
    let mut f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let foreign = f.owner(1);
    assert!(f.session_mut(0).borrow_resource_sql(&o).is_err());
    let port = Port::new(&o);
    let calls = port.exchanges.clone();
    f.session_mut(0).database = Some(Box::new(port));
    assert!(f.session_mut(0).borrow_resource_sql(&foreign).is_err());
    assert!(calls.lock().unwrap().is_empty());
    {
        let mut loan = f.session_mut(0).borrow_resource_sql(&o).unwrap();
        let mut c = h.borrow_job(&o, &mut loan).unwrap();
        assert_eq!(
            invoke(&mut c, &h.roots()[0], "0").unwrap().values,
            vec![(1, "37.00".into())]
        );
        for state in c.close().unwrap() {
            state.dispose().unwrap();
        }
    }
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert!(f.session(0).database.is_some());
}

#[test]
fn two_admitted_root_versions_keep_private_state_and_require_explicit_catalog_version() {
    let f = Fixture::new();
    let a = reg("ROOT", vec![], 1, false);
    let b = reg("ROOT", vec![], 2, false);
    let first = a.artifact().unwrap();
    let second = b.artifact().unwrap();
    install(&f, "ROOT", "v1", &first);
    let h = Host::new(
        2,
        8,
        vec![
            Admission::new("APP/ROOT".into(), "v1".into(), a).unwrap(),
            Admission::new("APP/ROOT".into(), "v2".into(), b).unwrap(),
        ],
    )
    .unwrap();
    let o = f.owner(0);
    let (d, _) = ed::Synthetic::new();
    let mut sql = Session::new(d);
    let mut caller = h.borrow(&o, &mut sql).unwrap();
    assert_eq!(
        invoke(&mut caller, &h.roots()[0], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        invoke(&mut caller, &h.roots()[0], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("2")
    );
    assert!(invoke(&mut caller, &h.roots()[1], "0").is_err());
    {
        let _catalog = h.catalog().write().unwrap();
        install(&f, "ROOT", "v2", &second);
    }
    assert_eq!(
        invoke(&mut caller, &h.roots()[1], "0")
            .unwrap()
            .result
            .as_deref(),
        Some("1")
    );
    assert!(invoke(&mut caller, &h.roots()[0], "0").is_err());
    let states = caller.close().unwrap();
    assert_eq!(states.len(), 2);
    for s in states {
        s.dispose().unwrap();
    }
}

#[test]
fn poison_survives_facade_drop_even_if_backend_metadata_remains_active() {
    let f = Fixture::new();
    let h = host(&f);
    let o = f.owner(0);
    let mut port = Port::new(&o);
    let malformed = port.malformed.clone();
    let calls = port.exchanges.clone();
    {
        let mut loan = JobLoan::borrow(&o, &mut port, "APP").unwrap();
        let mut caller = h.borrow_job(&o, &mut loan).unwrap();
        caller
            .session()
            .transaction(sql::Transaction::Begin)
            .unwrap();
        malformed.store(true, Ordering::Relaxed);
        assert!(invoke(&mut caller, &h.roots()[0], "4").is_err());
        assert_eq!(
            caller.session().transaction_state(),
            sql::TransactionState::Unknown
        );
        for s in caller.close().unwrap() {
            s.dispose().unwrap();
        }
    }
    assert_eq!(port.backend.tx, wire::Tx::Active);
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert!(JobLoan::borrow(&o, &mut port, "APP").is_err());
    assert_eq!(calls.lock().unwrap().len(), 3); // no fresh STATUS can reset uncertainty
}

#[path = "tests/lifecycle.rs"]
mod lifecycle;

#[cfg(feature = "native-service-resource-image-tests")]
#[path = "tests/admission.rs"]
mod admission;

mod shared_channel;

#[cfg(feature = "native-service-resource-cobol-image-tests")]
mod embedding;

mod shared_data;

mod record_application;
