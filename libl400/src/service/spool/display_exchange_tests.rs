//! Real catalog/authority handlers and program consumer, in private idle roots.
//! Never execute_request, recover, history, Worker/CALL, a writer or installed I/O.
use super::*;
use crate::display_exchange::{
    CatalogSession, CatalogedExchange, Completion, DisplayTransport, Error, ProgramData,
};
use l400_dspf::{DisplayPlan, Event, Frame, ScreenSize, Values};
use l400_format_bindings::response::exchange::{ExchangeError, Input};
use std::collections::VecDeque;
const SOURCE: &str = include_str!("../../../../format_bindings/tests/response_native/display.dds");
struct Fixture {
    root: tempfile::TempDir,
    manager: Manager,
    session: Session,
    catalog: RwLock<()>,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        crate::bootstrap_l400_root(root.path()).unwrap();
        for name in [
            ".jobs",
            ".catalog-pending",
            ".catalog-stage",
            ".catalog-audit",
        ] {
            super::super::private_directory(&root.path().join(name)).unwrap();
        }
        let session = Session::create(
            root.path(),
            super::super::PeerCredentials {
                pid: std::process::id() as i32,
                uid: unsafe { libc::geteuid() },
                gid: unsafe { libc::getegid() },
            },
            None,
        )
        .unwrap();
        let library = root.path().join("ORDAPP");
        std::fs::create_dir(&library).unwrap();
        let source = library.join("QDDSSRC");
        std::fs::create_dir(&source).unwrap();
        crate::context::with_context(&session.context, || {
            crate::catalog_object(&library, "*LIB", Some("LIB"), None).unwrap();
            crate::catalog_object(&source, "*FILE", Some("SRC"), None).unwrap();
        });
        std::fs::write(source.join("DISPLAY"), SOURCE).unwrap();
        let manager = Manager::new(root.path());
        manager
            .execute(
                &session,
                "CRTDSPF",
                "FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)",
                &RwLock::new(()),
                None,
            )
            .unwrap();
        let f = Self {
            root,
            manager,
            session,
            catalog: RwLock::new(()),
        };
        let (daemon, _) = crate::identity::named_account("DAEMON").unwrap().unwrap();
        assert_ne!(daemon, f.session.peer.uid);
        for name in ["QSYS", "QSYS/L400DSPDSP", "ORDAPP", "ORDAPP/DISPLAY"] {
            let p = f.root.path().join(name);
            xattr::set(&p, object::L400_OWNER_ATTR, b"DAEMON").unwrap();
            xattr::set(
                &p,
                object::L400_OWNER_UID_ATTR,
                daemon.to_string().as_bytes(),
            )
            .unwrap();
            auth::set_object_authorities(
                &p,
                &[
                    (
                        f.session.context.identity.profile.clone(),
                        L400Authority::Use,
                    ),
                    ("*PUBLIC".into(), L400Authority::Exclude),
                ]
                .into(),
            )
            .unwrap();
        }
        f
    }
    fn deny(&self, name: &str) {
        deny(
            self.root.path().join(name),
            self.session.context.identity.profile.clone(),
        );
    }
}
fn deny(path: PathBuf, profile: String) {
    auth::set_object_authorities(
        &path,
        &[
            (profile, L400Authority::Exclude),
            ("*PUBLIC".into(), L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
}
#[derive(Clone, Copy)]
enum Tamper {
    Version,
    MissingSession,
    Job,
    Uid,
    Profile,
    Shape,
    Hash,
    Name,
    Code,
    Remote,
}
struct Catalog<'a> {
    f: &'a Fixture,
    calls: usize,
    tamper: Option<(usize, Tamper)>,
    fail_at: Option<usize>,
}
impl<'a> Catalog<'a> {
    fn new(f: &'a Fixture) -> Self {
        Self {
            f,
            calls: 0,
            tamper: None,
            fail_at: None,
        }
    }
}
impl CatalogSession for Catalog<'_> {
    fn display_snapshot(&mut self, reference: &str) -> io::Result<Response> {
        self.calls += 1;
        if self.fail_at == Some(self.calls) {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "synthetic lost command channel",
            ));
        }
        // Same existing response-envelope error mapping as service/mod.rs, without
        // invoking its global dispatcher or history. Authorization is the real handler.
        let mut r = match self.f.manager.execute(
            &self.f.session,
            "L400DSPDSP",
            &format!("DSPF({})", crate::cl::quote_value(reference)),
            &self.f.catalog,
            None,
        ) {
            Ok(r) => r,
            Err(e) => Response::status("CPF0001", e),
        };
        r.session = Some(self.f.session.info());
        if let Some((at, kind)) = self.tamper
            && at == self.calls
        {
            match kind {
                Tamper::Version => r.version += 1,
                Tamper::MissingSession => r.session = None,
                Tamper::Job => {
                    let id = &mut r.session.as_mut().unwrap().job_id;
                    id.replace_range(0..1, if id.starts_with('a') { "b" } else { "a" });
                }
                Tamper::Uid => r.session.as_mut().unwrap().uid ^= 1,
                Tamper::Profile => r.session.as_mut().unwrap().profile = "OTHER".into(),
                Tamper::Shape => r.tables.clear(),
                Tamper::Hash => r.tables[0].rows[0][2] = Some("0".repeat(64)),
                Tamper::Name => r.tables[0].rows[0][0] = Some("ORDAPP/OTHER".into()),
                Tamper::Code => r.code = "not CPF".into(),
                Tamper::Remote => {
                    r.code = "CPF1234".into();
                    r.message =
                        "synthetic canonical remote failure, not inferred authority mapping".into();
                    r.tables.clear();
                }
            }
        }
        Ok(r)
    }
}
fn plan() -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "FORM".into(),
        subfile: None,
    }
}
fn data() -> ProgramData {
    ProgramData {
        values: Values::from([
            ("TITLE".into(), "Catalog".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        rows: vec![],
    }
}
fn prepare(c: &mut Catalog<'_>) -> CatalogedExchange {
    CatalogedExchange::prepare(c, "ORDAPP/DISPLAY", plan(), 8).unwrap()
}
#[derive(Default)]
struct Driver {
    events: VecDeque<Input>,
    frames: Vec<Frame>,
    reads: usize,
    on_present: Option<Box<dyn FnMut(usize)>>,
    on_read: Option<Box<dyn FnMut(usize)>>,
    fail_read: bool,
}
impl Driver {
    fn inputs(v: impl IntoIterator<Item = Input>) -> Self {
        Self {
            events: v.into_iter().collect(),
            ..Default::default()
        }
    }
}
impl DisplayTransport for Driver {
    fn present(&mut self, frame: &Frame, _: Option<&str>) -> Result<(), String> {
        self.frames.push(frame.clone());
        if let Some(f) = &mut self.on_present {
            f(self.frames.len());
        }
        Ok(())
    }
    fn read(&mut self) -> Result<Input, String> {
        self.reads += 1;
        if let Some(f) = &mut self.on_read {
            f(self.reads);
        }
        if self.fail_read {
            Err("synthetic display read unavailable".into())
        } else {
            Ok(self.events.pop_front().unwrap_or(Input::EndOfInput))
        }
    }
}
fn cf() -> Driver {
    Driver::inputs([
        Input::Event(Event::Replace("9007199254740992.03".into())),
        Input::Event(Event::Function(17)),
    ])
}
#[test]
fn cataloged_exchange_consumes_real_authority_snapshot_and_feeds_a_real_rpg_program() {
    let f = Fixture::new();
    let mut c = Catalog::new(&f);
    let prepared = prepare(&mut c);
    assert_eq!(prepared.owner().uid, f.session.peer.uid);
    assert_eq!(prepared.owner().session.as_str(), f.session.job_id);
    let program = l400_rpg_frontend::Program::compile(include_str!(
        "../../../../rpg_frontend/examples/dds_response.rpgle"
    ))
    .unwrap();
    let adapter = program
        .bind_response(prepared.binding(), "REPLY", "MAIN", None)
        .unwrap();
    let mut records = data();
    let mut driver = cf();
    let Completion::Function { wire, response } = prepared
        .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
        .unwrap()
    else {
        panic!("CF expected")
    };
    assert_eq!(c.calls, 6);
    assert_eq!(driver.frames.len(), 2);
    assert_eq!(driver.reads, 2);
    assert_eq!(response.data.unwrap().values, records.values);
    let result = program
        .execute_response(
            &adapter,
            &wire,
            l400_rpg_frontend::response::RowSelection::None,
        )
        .unwrap();
    assert_eq!(result.text("RESULT.VALUE").unwrap(), "9007199254740992.04");
}
#[test]
fn current_cmd_library_and_display_authority_are_required_even_after_preparation() {
    for name in ["QSYS/L400DSPDSP", "QSYS", "ORDAPP", "ORDAPP/DISPLAY"] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        f.deny(name);
        let mut records = data();
        let original = records.clone();
        let mut driver = cf();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
            .unwrap_err();
        assert_eq!(error.cpf(), Some("CPF0001"));
        assert!(driver.frames.is_empty());
        assert_eq!(driver.reads, 0);
        assert_eq!(records, original);
    }
}
#[test]
fn current_nss_context_mismatch_refuses_catalog_without_adopting_groups_or_new_identity() {
    let mut f = Fixture::new();
    f.session.context.identity.group_ids.push(u32::MAX);
    let mut c = Catalog::new(&f);
    let error = CatalogedExchange::prepare(&mut c, "ORDAPP/DISPLAY", plan(), 8)
        .err()
        .unwrap();
    assert_eq!(error.cpf(), Some("CPF0001"));
    assert_eq!(c.calls, 1);
}
#[test]
fn revocation_after_present_prevents_read_and_revocation_after_read_prevents_next_frame() {
    for at_present in [true, false] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        let mut driver = cf();
        let path = f.root.path().join("ORDAPP/DISPLAY");
        let profile = f.session.context.identity.profile.clone();
        let hook = Box::new(move |n: usize| {
            if n == 1 {
                deny(path.clone(), profile.clone());
            }
        });
        if at_present {
            driver.on_present = Some(hook)
        } else {
            driver.on_read = Some(hook)
        }
        let mut records = data();
        let original = records.clone();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
            .unwrap_err();
        assert_eq!(error.cpf(), Some("CPF0001"));
        assert_eq!(driver.frames.len(), 1);
        assert_eq!(driver.reads, usize::from(!at_present));
        assert_eq!(records, original);
    }
}
#[test]
fn final_reply_authority_failure_discards_successful_cf_staging_and_wire() {
    let f = Fixture::new();
    let mut c = Catalog::new(&f);
    let prepared = prepare(&mut c);
    let mut driver = cf();
    let path = f.root.path().join("ORDAPP/DISPLAY");
    let profile = f.session.context.identity.profile.clone();
    driver.on_read = Some(Box::new(move |n| {
        if n == 2 {
            deny(path.clone(), profile.clone());
        }
    }));
    let mut records = data();
    let original = records.clone();
    let error = prepared
        .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
        .unwrap_err();
    assert_eq!(error.cpf(), Some("CPF0001"));
    assert_eq!(c.calls, 6);
    assert_eq!(driver.frames.len(), 2);
    assert_eq!(records, original);
}
#[test]
fn changed_id_or_valid_content_is_local_definition_error_without_invented_cpf() {
    for identity in [true, false] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        let path = f.root.path().join("ORDAPP/DISPLAY");
        if identity {
            xattr::set(&path, object::L400_ID_ATTR, b"new-display-id").unwrap();
        } else {
            let model = l400_format_file::CompiledFile::compile(
                l400_format_file::FileName::new("ORDAPP", "DISPLAY").unwrap(),
                l400_format_file::Kind::Display,
                &SOURCE.replace("Use records", "Changed key"),
            )
            .unwrap();
            std::fs::write(&path, model.manifest()).unwrap();
        }
        let mut records = data();
        let original = records.clone();
        let mut driver = cf();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
            .unwrap_err();
        assert!(matches!(error, Error::DefinitionChanged));
        assert_eq!(error.cpf(), None);
        assert!(driver.frames.is_empty());
        assert_eq!(records, original);
    }
}
#[test]
fn changed_job_uid_or_profile_in_response_never_substitutes_the_prepared_owner() {
    for kind in [Tamper::Job, Tamper::Uid, Tamper::Profile] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        c.tamper = Some((2, kind));
        let mut driver = cf();
        let mut records = data();
        let original = records.clone();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
            .unwrap_err();
        assert!(matches!(error, Error::OwnerChanged));
        assert_eq!(error.cpf(), None);
        assert!(driver.frames.is_empty());
        assert_eq!(records, original);
    }
}
#[test]
fn malformed_snapshot_envelopes_fail_locally_and_actual_remote_cpf_is_preserved_exactly() {
    for kind in [
        Tamper::Version,
        Tamper::MissingSession,
        Tamper::Shape,
        Tamper::Hash,
        Tamper::Name,
        Tamper::Code,
        Tamper::Remote,
    ] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        c.tamper = Some((1, kind));
        let error = CatalogedExchange::prepare(&mut c, "ORDAPP/DISPLAY", plan(), 8)
            .err()
            .unwrap();
        if matches!(kind, Tamper::Remote) {
            assert_eq!(error.cpf(), Some("CPF1234"));
        } else {
            assert!(matches!(error, Error::Protocol(_)));
            assert_eq!(error.cpf(), None);
        }
        assert_eq!(c.calls, 1);
    }
}
#[test]
fn local_channel_or_display_failure_is_not_retried_or_assigned_a_remote_cpf() {
    for channel in [true, false] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        if channel {
            c.fail_at = Some(2);
        }
        let mut driver = cf();
        driver.fail_read = !channel;
        let mut records = data();
        let original = records.clone();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| Ok(vec![]))
            .unwrap_err();
        if channel {
            assert!(matches!(error, Error::Channel(_)));
            assert_eq!(c.calls, 2);
        } else {
            assert!(matches!(
                error,
                Error::Exchange(ExchangeError::Transport(_))
            ));
            assert_eq!(c.calls, 3);
        }
        assert_eq!(error.cpf(), None);
        assert_eq!(records, original);
    }
}
#[test]
fn attention_is_reauthorized_but_cancel_eof_and_drop_do_not_run_a_cleanup_command() {
    let f = Fixture::new();
    let mut c = Catalog::new(&f);
    let unused = prepare(&mut c);
    drop(unused);
    assert_eq!(c.calls, 1);
    for input in [
        Input::Event(Event::Function(12)),
        Input::Cancel,
        Input::EndOfInput,
    ] {
        let prepared = prepare(&mut c);
        let before = c.calls;
        let mut records = data();
        let original = records.clone();
        let mut driver = Driver::inputs([input.clone()]);
        let result = prepared
            .run(&mut c, &mut records, &mut driver, |_| {
                panic!("not a data reply")
            })
            .unwrap();
        assert_eq!(records, original);
        assert_eq!(
            c.calls - before,
            if matches!(input, Input::Event(_)) {
                3
            } else {
                2
            }
        );
        match input {
            Input::Event(_) => assert!(
                matches!(result,Completion::Function{ref response,ref wire} if response.data.is_none() && wire.len()==28)
            ),
            Input::Cancel => assert_eq!(result, Completion::Cancelled),
            Input::EndOfInput => assert_eq!(result, Completion::EndOfInput),
        }
    }
}
#[test]
fn unsupported_reference_is_a_local_configuration_error_before_any_command() {
    let f = Fixture::new();
    let mut c = Catalog::new(&f);
    for reference in ["DISPLAY", "*LIBL/DISPLAY", "QTEMP/DISPLAY"] {
        let error = CatalogedExchange::prepare(&mut c, reference, plan(), 8)
            .err()
            .unwrap();
        assert!(matches!(error, Error::Configuration(_)));
        assert_eq!(error.cpf(), None);
    }
    assert_eq!(c.calls, 0);
}
#[test]
fn enter_copies_only_after_final_authority_check_just_like_a_data_function_reply() {
    for revoked in [false, true] {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = prepare(&mut c);
        let mut driver = Driver::inputs([
            Input::Event(Event::Replace("2.25".into())),
            Input::Event(Event::Enter),
        ]);
        if revoked {
            let path = f.root.path().join("ORDAPP/DISPLAY");
            let profile = f.session.context.identity.profile.clone();
            driver.on_read = Some(Box::new(move |n| {
                if n == 2 {
                    deny(path.clone(), profile.clone());
                }
            }));
        }
        let mut records = data();
        let original = records.clone();
        let result = prepared.run(&mut c, &mut records, &mut driver, |_| Ok(vec![]));
        if revoked {
            assert_eq!(result.unwrap_err().cpf(), Some("CPF0001"));
            assert_eq!(records, original);
        } else {
            assert!(matches!(result.unwrap(), Completion::Enter(_)));
            assert_eq!(records.values["AMOUNT"], "2.25");
        }
        assert_eq!(c.calls, 6);
    }
}
#[test]
fn local_component_errors_keep_their_class_and_never_manufacture_command_cpf() {
    for mode in 0..3 {
        let f = Fixture::new();
        let mut c = Catalog::new(&f);
        let prepared = CatalogedExchange::prepare(
            &mut c,
            "ORDAPP/DISPLAY",
            plan(),
            if mode == 2 { 1 } else { 8 },
        )
        .unwrap();
        let mut records = data();
        if mode == 0 {
            records.values.insert("AMOUNT".into(), "bad".into());
        }
        let original = records.clone();
        let mut driver = cf();
        let error = prepared
            .run(&mut c, &mut records, &mut driver, |_| {
                Err(l400_dspf::DisplayError(
                    "synthetic pure validator failure".into(),
                ))
            })
            .unwrap_err();
        assert_eq!(error.cpf(), None);
        assert_eq!(records, original);
        match mode {
            0 => {
                assert!(matches!(error, Error::Exchange(ExchangeError::Binding(_))));
                assert_eq!(c.calls, 1);
                assert!(driver.frames.is_empty());
            }
            1 => {
                assert!(matches!(error, Error::Exchange(ExchangeError::Session(_))));
                assert_eq!(c.calls, 5);
            }
            _ => {
                assert!(matches!(error, Error::Exchange(ExchangeError::EventLimit)));
                assert_eq!(c.calls, 3);
            }
        }
    }
}
