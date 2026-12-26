use super::*;
fn config() -> Config {
    let f = crate::report_spool::tests::fixture();
    Config::new(
        &f.file,
        &f.plan,
        "prtf_c_fixture",
        "QGPL/REPORTQ",
        "ORDERPRT",
    )
    .unwrap()
}
#[test]
fn config_roundtrip_and_generated_main_bind_existing_abi_with_explicit_key() {
    let config = config();
    let bytes = config.encode().unwrap();
    assert_eq!(Config::decode(&bytes).unwrap().encode().unwrap(), bytes);
    for cobol in [false, true] {
        let main = config.main_source(cobol).unwrap();
        assert!(main.contains("l400_prtf_program_run_v1(l400_prtf_configuration_v1"));
        assert!(main.contains("argc!=2"));
        assert!(main.contains("strlen(argv[1])"));
        assert!(!main.contains("RUNTIME_SOCKET"));
        assert_eq!(main.contains("cob_tidy()"), cobol);
    }
}
#[test]
fn invalid_profiles_symbols_unknown_fields_and_shapes_are_rejected() {
    for symbol in ["main", "x);injected(", "_private", "l400_something", ""] {
        let mut c = config();
        c.entry = symbol.into();
        assert!(c.encode().is_err());
    }
    let mut c = config();
    c.version = 2;
    assert!(c.encode().is_err());
    let mut c = config();
    c.layout.lines = 1;
    assert!(c.encode().is_err());
    let mut c = config();
    c.outq = "*LIBL/Q".into();
    assert!(c.encode().is_err());
    let mut value = serde_json::to_value(config()).unwrap();
    value["ignored"] = true.into();
    assert!(Config::decode(&serde_json::to_vec(&value).unwrap()).is_err());
    assert!(Config::decode(&vec![b' '; MAX_CONFIG_BYTES + 1]).is_err());
}
struct Never;
impl Transport for Never {
    fn command(&mut self, _: &str, _: &[String]) -> io::Result<Response> {
        panic!("no command before preflight")
    }
}
#[test]
fn key_and_config_validation_precede_transport_or_native_entry() {
    for key in ["", "bad\nkey", &"x".repeat(129)] {
        assert!(run_with_transport(&config(), key, &mut Never, |_| panic!("no body")).is_err());
    }
    let mut c = config();
    c.layout.total = None;
    assert!(run_with_transport(&c, "key", &mut Never, |_| panic!("no body")).is_err());
}

struct Replies {
    config: Config,
    calls: Vec<String>,
    wrong_version: bool,
}
impl Transport for Replies {
    fn command(&mut self, name: &str, _: &[String]) -> io::Result<Response> {
        self.calls.push(name.into());
        if self.calls.len() > 1 {
            return Err(io::Error::other("synthetic lost response; effect unknown"));
        }
        let model = self.config.validate().unwrap().0;
        Ok(Response {
            version: if self.wrong_version {
                99
            } else {
                crate::service::PROTOCOL_VERSION
            },
            code: "CPF0000".into(),
            message: "unit snapshot, not installed".into(),
            session: None,
            tables: vec![crate::service::ResultTable {
                columns: ["PRTF", "OBJID", "SHA256", "MANIFEST"]
                    .map(String::from)
                    .to_vec(),
                rows: vec![vec![
                    Some(model.file().to_string()),
                    Some("unit-id".into()),
                    Some(crate::spool::digest(&model.manifest())),
                    Some(self.config.definition.clone()),
                ]],
            }],
        })
    }
}
#[test]
fn unsupported_protocol_response_stops_before_producer() {
    let config = config();
    let mut t = Replies {
        config: config.clone(),
        calls: vec![],
        wrong_version: true,
    };
    assert!(run_with_transport(&config, "key", &mut t, |_| panic!("no producer")).is_err());
    assert_eq!(t.calls, ["L400DSPPRT"]);
}
#[test]
fn complete_producer_with_lost_submission_response_is_not_retried() {
    unsafe extern "C" {
        fn l400_prtf_record_v1(
            context: *const *const NativeContext,
            role: *const u32,
            record: *const u8,
            length: *const u32,
        ) -> u32;
    }
    let config = config();
    let mut t = Replies {
        config: config.clone(),
        calls: vec![],
        wrong_version: false,
    };
    let input = crate::report_spool::tests::fixture();
    let mut called = 0;
    let result = run_with_transport(&config, "key", &mut t, |context| {
        called += 1;
        for (role, record) in [(1_u32, &input.header)]
            .into_iter()
            .chain(input.records.iter().map(|row| (2_u32, row)))
        {
            let length = record.len() as u32;
            if unsafe { l400_prtf_record_v1(context, &role, record.as_ptr(), &length) } != 0 {
                return 1;
            }
        }
        0
    });
    assert!(result.unwrap_err().to_string().contains("unconfirmed"));
    assert_eq!(called, 1);
    assert_eq!(t.calls, ["L400DSPPRT", "L400PRTF"]);
}
#[test]
fn direct_configuration_cannot_exceed_the_embedded_profile_bound() {
    let mut config = config();
    let original = crate::report_spool::tests::fixture().file;
    let model = CompiledFile::compile(
        original.file().clone(),
        Kind::Printer,
        &(original.source().to_owned() + &"\n".repeat(50000)),
    )
    .unwrap();
    config.definition = String::from_utf8(model.manifest()).unwrap();
    assert!(config.encode().is_err());
    assert!(run_with_transport(&config, "key", &mut Never, |_| panic!("no body")).is_err());
}

#[test]
fn legacy_configuration_keeps_exact_v1_wire_shape() {
    let c = config();
    let bytes = c.encode().unwrap();
    assert!(!std::str::from_utf8(&bytes).unwrap().contains("\"rpg\""));
    let value = serde_json::to_value(&c).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 6);
    assert_eq!(
        Config::decode(&bytes).unwrap().main_source(false).unwrap(),
        c.main_source(false).unwrap()
    );
}

#[test]
fn prior_job_requires_keyed_readback_in_same_authenticated_session() {
    struct Readback(Option<Response>);
    impl Transport for Readback {
        fn command(&mut self, name: &str, args: &[String]) -> io::Result<Response> {
            assert_eq!(name, "DSPSPLF");
            let fields = crate::cl::parse_fields(&args.join(" ")).unwrap();
            assert_eq!(fields.len(), 3);
            assert_eq!(fields["SPLF"], "7");
            assert_eq!(fields["KEY"], "a'key");
            assert_eq!(fields["OUTQID"], "synthetic-queue");
            Ok(self.0.take().expect("exactly one read"))
        }
    }
    let mut report = crate::report_spool::tests::fixture().prepare();
    let caller = crate::service::SessionInfo {
        job_id: "2".repeat(32),
        uid: 1001,
        profile: "USER".into(),
        current_library: "QGPL".into(),
        library_list: vec![],
    };
    let previous = |report: &PreparedReport| {
        let mut receipt = crate::report_spool::tests::response(report);
        receipt.session = Some(caller.clone());
        receipt.tables[0].rows[0][4] = Some("42".into());
        receipt
    };
    let raw = previous(&report);
    assert!(
        report
            .submit_with("QGPL/OUT", "a'key", "REPORT", |_| Ok(raw))
            .is_err()
    );
    for case in [
        "ok", "content", "digest", "state", "number", "version", "absent", "job", "uid", "user",
        "denied", "extra", "column",
    ] {
        let mut read = previous(&report);
        let table = &mut read.tables[0];
        table.columns = ["NUMBER", "CONTENT", "SHA256", "STATE"]
            .map(String::from)
            .to_vec();
        table.rows[0] = vec![
            Some("7".into()),
            Some(report.text().into()),
            Some(report.digest.clone()),
            Some("Held".into()),
        ];
        match case {
            "ok" => (),
            "content" => table.rows[0][1] = Some("different".into()),
            "digest" => table.rows[0][2] = None,
            "state" => table.rows[0][3] = Some("Ready".into()),
            "number" => table.rows[0][0] = Some("8".into()),
            "version" => read.version += 1,
            "absent" => read.session = None,
            "job" => read.session.as_mut().unwrap().job_id = "3".repeat(32),
            "uid" => read.session.as_mut().unwrap().uid += 1,
            "user" => read.session.as_mut().unwrap().profile = "OTHER".into(),
            "denied" => read.code = "CPF0001".into(),
            "extra" => table.rows.push(table.rows[0].clone()),
            "column" => table.columns.reverse(),
            _ => unreachable!(),
        }
        let mut transport = Readback(Some(read));
        let outcome = report.receipt(
            previous(&report),
            "qgpl/out",
            "REPORT",
            |receipt, caller| {
                entry::review_previous(&mut transport, "a'key", receipt, caller, report.text())
            },
        );
        assert!(transport.0.is_none());
        assert_eq!(outcome.is_ok(), case == "ok", "{case}");
        if let Ok(original) = outcome {
            assert_eq!(original.session.as_str(), "1".repeat(32));
            assert_eq!(original.job, Some(42));
        }
    }
}
