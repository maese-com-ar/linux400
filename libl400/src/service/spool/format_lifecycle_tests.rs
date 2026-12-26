//! Normal catalog creation/query/consumption only. No recovery/global dispatcher.
use super::*;
use crate::report_spool::{CatalogedPrinter, CompiledFile, PreparedReport};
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
            let outq = root.path().join("QGPL/REPORTQ");
            std::fs::write(&outq, []).unwrap();
            crate::catalog_object(&outq, "*OUTQ", Some("OUTQ"), None).unwrap();
        });
        let manager = Manager::new(root.path());
        Self {
            root,
            manager,
            session,
            catalog: RwLock::new(()),
        }
    }
    fn source(&self, member: &str, content: &str) {
        std::fs::write(
            self.root.path().join("ORDAPP/QDDSSRC").join(member),
            content,
        )
        .unwrap();
    }
    fn run(&self, command: &str, raw: &str) -> io::Result<Response> {
        self.manager
            .execute(&self.session, command, raw, &self.catalog, None)
    }
    fn create(&self, display: bool) -> Response {
        self.source(
            "INPUT",
            if display {
                include_str!("../../../../examples/order_entry_memory/display.dds")
            } else {
                include_str!("../../../../examples/order_entry_memory/report.dds")
            },
        );
        self.run(
            if display { "CRTDSPF" } else { "CRTPRTF" },
            "FILE(ORDAPP/OUTPUT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT) TEXT('DDS fixture')",
        )
        .unwrap()
    }
    fn query_catalog(&self, attribute: &str) {
        let result = crate::context::with_context(&self.session.context, || {
            super::super::catalog::execute(None, "DSPOBJD", "OBJ(ORDAPP/OUTPUT) OBJTYPE(*FILE)")
        })
        .unwrap();
        let table = &result.tables[0];
        assert_eq!(table.rows.len(), 1);
        assert_eq!(
            table.rows[0][table.columns.iter().position(|v| v == "ATTRIBUTE").unwrap()].as_deref(),
            Some(attribute)
        );
    }
    fn assert_idle(&self) {
        for name in [".catalog-pending", ".catalog-stage"] {
            assert_eq!(
                std::fs::read_dir(self.root.path().join(name))
                    .unwrap()
                    .count(),
                0
            );
        }
        assert!(self.manager.workers.lock().unwrap().is_empty());
        assert!(self.manager.joining.lock().unwrap().is_empty());
    }
}
#[test]
fn create_printer_query_render_admit_and_read_spool() {
    let f = Fixture::new();
    let created = f.create(false);
    assert!(created.succeeded());
    f.query_catalog("PRTF");
    assert_eq!(created.tables[0].rows[0][1].as_deref(), Some("PRTF"));
    let path = f.root.path().join("ORDAPP/OUTPUT");
    assert_eq!(
        auth::get_object_authorities(&path).unwrap().get("*PUBLIC"),
        Some(&L400Authority::Exclude)
    );
    let printer = CatalogedPrinter::resolve_with("ORDAPP/OUTPUT", |args| {
        f.run("L400DSPPRT", &args.join(" "))
    })
    .unwrap();
    let data = crate::report_spool::tests::fixture();
    let mut report = PreparedReport::prepare(
        printer.model(),
        &data.plan,
        Some(&data.header),
        &data.records,
    )
    .unwrap();
    let expected = report.text().to_string();
    assert_eq!(report.page_count(), 2);
    assert_eq!(report.totals()["NETSUM"], "9007199254740992.20");
    let receipt = report
        .submit_cataloged_with(
            &printer,
            "QGPL/REPORTQ",
            "created-report",
            "CREATED",
            |args| f.run("L400PRTF", &args.join(" ")),
        )
        .unwrap();
    let view = f
        .run("DSPSPLF", &format!("SPLF({})", receipt.number))
        .unwrap();
    assert_eq!(
        view.tables[0].rows[0][1].as_deref(),
        Some(expected.as_str())
    );
    assert_eq!(
        std::fs::read_dir(f.root.path().join(".catalog-audit"))
            .unwrap()
            .count(),
        1
    );
    f.assert_idle();
}
#[test]
fn create_display_query_decode_and_consume_real_display_session() {
    use l400_dspf::{DisplayPlan, Event, Outcome, ScreenSize, Target};
    let f = Fixture::new();
    f.create(true);
    f.query_catalog("DSPF");
    let response = f.run("L400DSPDSP", "DSPF(ORDAPP/OUTPUT)").unwrap();
    assert_eq!(
        response.tables[0].columns,
        ["DSPF", "OBJID", "SHA256", "MANIFEST"]
    );
    let row = &response.tables[0].rows[0];
    let bytes = row[3].as_deref().unwrap().as_bytes();
    assert_eq!(Some(spool::digest(bytes).as_str()), row[2].as_deref());
    let model = CompiledFile::from_manifest(bytes).unwrap();
    let values = [("NAME".into(), "Synthetic".into())].into();
    let record = &model.records()["QUERY"];
    assert_eq!(
        record.decode(&record.encode(&values).unwrap()).unwrap(),
        values
    );
    let mut screen = l400_dspf::Session::new(
        model.display().unwrap(),
        DisplayPlan {
            size: ScreenSize::new(27, 132).unwrap(),
            format: "QUERY".into(),
            subfile: None,
        },
        values,
        vec![],
    )
    .unwrap();
    assert!(screen.render().lines.join("\n").contains("Synthetic"));
    screen
        .replace_input(&Target::Field("NAME".into()), "Updated")
        .unwrap();
    let Outcome::Submit(result) = screen.event(Event::Enter).unwrap() else {
        panic!("expected submission")
    };
    assert_eq!(result.values["NAME"], "Updated");
    assert!(f.run("L400DSPPRT", "PRTF(ORDAPP/OUTPUT)").is_err());
    assert!(!f.root.path().join(".spool").exists());
    f.assert_idle();
}
#[test]
fn invalid_sources_and_unsupported_parameters_never_publish_or_stage() {
    let f = Fixture::new();
    let args = "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)";
    for bad in [
        "",
        "unsupported DDS",
        "     A          R R1\n     A                                      SFLCTL(OTHER)\n",
        "\0",
        &"x".repeat(65537),
    ] {
        f.source("INPUT", bad);
        for command in ["CRTDSPF", "CRTPRTF"] {
            assert!(
                f.run(command, args).is_err(),
                "{command} unexpectedly accepted source"
            );
            assert!(!f.root.path().join("ORDAPP/BAD").exists());
            f.assert_idle();
        }
    }
    f.source(
        "INPUT",
        include_str!("../../../../examples/order_entry_memory/report.dds"),
    );
    for suffix in [
        " REPLACE(*YES)",
        " OWNER(QSYS)",
        " UNKNOWN(1)",
        " POSITIONAL",
    ] {
        assert!(f.run("CRTPRTF", &format!("{args}{suffix}")).is_err());
    }
    for args in [
        "FILE(BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)",
        "FILE(ORDAPP/BAD) SRCFILE(../QDDSSRC) SRCMBR(INPUT)",
        "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(../INPUT)",
        "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC)",
        "FILE(QTEMP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)",
    ] {
        assert!(f.run("CRTPRTF", args).is_err());
    }
    assert!(!f.root.path().join("ORDAPP/BAD").exists());
    assert!(!f.root.path().join("QTEMP/BAD").exists());
    f.assert_idle();
}
#[test]
fn collisions_and_source_edits_do_not_replace_compiled_snapshot() {
    let f = Fixture::new();
    f.create(false);
    let path = f.root.path().join("ORDAPP/OUTPUT");
    let bytes = std::fs::read(&path).unwrap();
    let id = super::super::filesystem::object_id(&path).unwrap();
    f.source("INPUT", "invalid after compilation");
    assert!(
        f.run(
            "CRTPRTF",
            "FILE(ORDAPP/OUTPUT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)"
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(super::super::filesystem::object_id(&path).unwrap(), id);
    assert!(
        f.run("L400DSPPRT", "PRTF(ORDAPP/OUTPUT)")
            .unwrap()
            .succeeded()
    );
    xattr::set(&path, object::L400_OBJATTR_ATTR, b"DSPF").unwrap();
    assert!(f.run("L400DSPPRT", "PRTF(ORDAPP/OUTPUT)").is_err());
    f.assert_idle();
}
fn exclude(path: &Path, session: &Session) {
    xattr::set(path, object::L400_OWNER_ATTR, b"SYNTHETIC").unwrap();
    xattr::set(path, object::L400_OWNER_UID_ATTR, b"4294967294").unwrap();
    auth::set_object_authorities(
        path,
        &[
            (
                session.context.identity.profile.clone(),
                L400Authority::Exclude,
            ),
            ("*PUBLIC".into(), L400Authority::Exclude),
        ]
        .into(),
    )
    .unwrap();
}
#[test]
fn creator_requires_current_command_source_and_destination_authorities() {
    for denial in ["QSYS/CRTPRTF", "ORDAPP/QDDSSRC", "ORDAPP"] {
        let f = Fixture::new();
        f.source(
            "INPUT",
            include_str!("../../../../examples/order_entry_memory/report.dds"),
        );
        exclude(&f.root.path().join(denial), &f.session);
        assert!(
            f.run(
                "CRTPRTF",
                "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)"
            )
            .is_err(),
            "missing authority on {denial}"
        );
        assert!(!f.root.path().join("ORDAPP/BAD").exists());
        f.assert_idle();
    }
    let mut f = Fixture::new();
    f.session.context.identity.profile.push_str("STALE");
    assert!(
        f.run(
            "CRTDSPF",
            "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)"
        )
        .is_err()
    );
    f.assert_idle();
}
#[test]
fn catalog_locks_pending_intent_and_unsafe_source_stop_before_creation() {
    let f = Fixture::new();
    f.source(
        "INPUT",
        include_str!("../../../../examples/order_entry_memory/report.dds"),
    );
    let args = "FILE(ORDAPP/BAD) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(INPUT)";
    let lock = f.catalog.read().unwrap();
    assert!(f.run("CRTPRTF", args).is_err());
    drop(lock);
    let pending = f.root.path().join(".catalog-pending/fixture-intent");
    std::fs::write(&pending, b"synthetic pending marker; not executed").unwrap();
    assert!(f.run("CRTPRTF", args).is_err());
    std::fs::remove_file(pending).unwrap();
    let member = f.root.path().join("ORDAPP/QDDSSRC/INPUT");
    let alias = member.with_file_name("ALIAS");
    std::fs::hard_link(&member, &alias).unwrap();
    assert!(f.run("CRTPRTF", args).is_err());
    std::fs::remove_file(&alias).unwrap();
    std::fs::remove_file(&member).unwrap();
    std::os::unix::fs::symlink("MISSING", &member).unwrap();
    assert!(f.run("CRTPRTF", args).is_err());
    assert!(!f.root.path().join("ORDAPP/BAD").exists());
    f.assert_idle();
}

#[test]
fn mismatched_prtf_snapshot_stops_the_application_before_producer_and_spool() {
    unsafe extern "C" {
        fn l400_prtf_record_v1(
            context: *const *const crate::report_spool::NativeContext,
            role: *const u32,
            record: *const u8,
            record_bytes: *const u32,
        ) -> u32;
    }
    let f = Fixture::new();
    f.create(false);
    let input = crate::report_spool::tests::fixture();
    for request in ["OTHER/OUTPUT", "ORDAPP/OTHER"] {
        let mut producer_entered = false;
        let mut submitted = false;
        let mut reads = 0;
        let result = (|| -> io::Result<()> {
            let printer = CatalogedPrinter::resolve_with(request, |args| {
                reads += 1;
                assert_eq!(
                    args,
                    &[format!("PRTF({})", crate::cl::quote_value(request))]
                );
                // Deliberately inconsistent response routing in this fixture:
                // the returned snapshot itself is from the real, authorized
                // handler and is entirely canonical, just for another request.
                f.run("L400DSPPRT", "PRTF(ORDAPP/OUTPUT)")
            })?;
            let mut report = printer.run_native(&input.plan, |context| {
                producer_entered = true;
                for (role, record) in [(1_u32, &input.header)]
                    .into_iter()
                    .chain(input.records.iter().map(|r| (2_u32, r)))
                {
                    let bytes = record.len() as u32;
                    if unsafe { l400_prtf_record_v1(context, &role, record.as_ptr(), &bytes) } != 0
                    {
                        return 1;
                    }
                }
                0
            })?;
            report.submit_cataloged_with(
                &printer,
                "QGPL/REPORTQ",
                "request-mismatch",
                "ORDERPRT",
                |args| {
                    submitted = true;
                    f.run("L400PRTF", &args.join(" "))
                },
            )?;
            Ok(())
        })();
        assert!(result.is_err());
        assert_eq!(reads, 1);
        assert!(!producer_entered);
        assert!(!submitted);
        assert!(!f.root.path().join(".spool").exists());
        assert!(
            f.run("WRKSPLF", "OUTQ(QGPL/REPORTQ)").unwrap().tables[0]
                .rows
                .is_empty()
        );
        f.assert_idle();
    }
}
