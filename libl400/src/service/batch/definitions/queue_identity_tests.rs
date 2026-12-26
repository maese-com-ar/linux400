use super::*;
fn setup(s: &Session) {
    for (command, source) in [
        ("L400CRTCLS", "CLS(QGPL/BOUND)"),
        (
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        ),
    ] {
        super::command(
            s,
            &Request {
                version: PROTOCOL_VERSION,
                command: command.into(),
                arguments: crate::cl::tokenize(source).unwrap(),
                structured: true,
            },
        )
        .unwrap();
    }
}
fn legacy(s: &Session) -> ExecutionPolicy {
    let p = s.context.root.join("QGPL/DESC");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
    value["version"] = 1.into();
    value.as_object_mut().unwrap().remove("queue_id");
    fs::write(&p, serde_json::to_vec(&value).unwrap()).unwrap();
    let (d, jobd) = read::<JobDefinition>(s, "QGPL/DESC", "*JOBD").unwrap();
    let (c, class) = read::<Class>(s, &d.class.spec, "*CLS").unwrap();
    ExecutionPolicy {
        jobd,
        class,
        cpu_seconds: c.cpu_seconds,
        memory_mb: c.memory_mb,
        elapsed_seconds: c.elapsed_seconds,
        run_priority: None,
        aging_step: None,
        routing: None,
    }
}
#[test]
fn new_definitions_pin_default_queue_and_reject_replacement_before_submission() {
    let (r, m, s) = super::super::tests::fixture();
    setup(&s);
    let (d, _) = read::<JobDefinition>(&s, "QGPL/DESC", "*JOBD").unwrap();
    assert_eq!(d.version, 2);
    assert_eq!(
        d.queue_id,
        Some(queue_identity(r.path(), "QBATCH").unwrap())
    );
    let before = serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap();
    xattr::set(
        r.path().join("QSYS/QBATCH"),
        object::L400_ID_ATTR,
        b"replacement",
    )
    .unwrap();
    assert!(admission(&s, Some("QGPL/DESC")).is_err());
    for extra in ["", " JOBQ(QBATCH)"] {
        assert!(
            m.command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize(&format!(
                        "CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC){extra}"
                    ))
                    .unwrap(),
                    structured: true
                }
            )
            .is_err()
        );
    }
    assert_eq!(
        before,
        serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap()
    );
}
#[test]
fn legacy_never_gets_a_new_queue_identity_or_new_admission_even_inside_batch() {
    let (r, m, mut s) = super::super::tests::fixture();
    setup(&s);
    s.batch_policy = Some(legacy(&s));
    let before = fs::read(r.path().join("QGPL/DESC")).unwrap();
    assert!(admission(&s, Some("QGPL/DESC")).is_err());
    assert!(verify(&s).is_err());
    s.batch_binding =
        Some(m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"].clone());
    verify(&s).unwrap();
    admitted_context(&s, "QGPL/DESC").unwrap();
    assert!(admission(&s, Some("QGPL/DESC")).is_err());
    assert_eq!(before, fs::read(r.path().join("QGPL/DESC")).unwrap());
    xattr::set(
        r.path().join("QSYS/QBATCH"),
        object::L400_ID_ATTR,
        b"replacement",
    )
    .unwrap();
    assert!(verify(&s).is_err());
    assert!(admitted_context(&s, "QGPL/DESC").is_err());
}
#[test]
fn versions_require_exact_presence_and_shape_of_queue_identity() {
    let (r, _m, s) = super::super::tests::fixture();
    setup(&s);
    let path = r.path().join("QGPL/DESC");
    let initial: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (version, id) in [
        (1, Some("unexpected")),
        (2, None),
        (2, Some("")),
        (2, Some("bad id")),
        (3, Some("unknown")),
    ] {
        let mut value = initial.clone();
        value["version"] = version.into();
        if let Some(id) = id {
            value["queue_id"] = id.into();
        } else {
            value.as_object_mut().unwrap().remove("queue_id");
        }
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(admission(&s, Some("QGPL/DESC")).is_err());
        assert!(references_queue(r.path(), "QBATCH").is_err());
    }
}
#[test]
fn identity_and_legacy_name_references_both_retain_current_queue() {
    let (r, _m, s) = super::super::tests::fixture();
    setup(&s);
    let path = r.path().join("QGPL/DESC");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value["queue"] = "OTHERQ".into();
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(references_queue(r.path(), "QBATCH").unwrap());
    value["queue"] = "QBATCH".into();
    value["version"] = 1.into();
    value.as_object_mut().unwrap().remove("queue_id");
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(references_queue(r.path(), "QBATCH").unwrap());
}
#[test]
fn missing_or_malformed_persistent_queue_id_does_not_create_definition() {
    let (r, _m, s) = super::super::tests::fixture();
    setup(&s);
    for id in [Some(b"bad id".as_slice()), None] {
        if let Some(id) = id {
            xattr::set(r.path().join("QSYS/QBATCH"), object::L400_ID_ATTR, id).unwrap();
        } else {
            xattr::remove(r.path().join("QSYS/QBATCH"), object::L400_ID_ATTR).unwrap();
        }
        assert!(
            super::command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "L400CRTJOBD".into(),
                    arguments: crate::cl::tokenize(
                        "JOBD(QGPL/NEW) CLS(QGPL/BOUND) CURLIB(QGPL) INLLIBL(QGPL QSYS)"
                    )
                    .unwrap(),
                    structured: true
                }
            )
            .is_err()
        );
        assert!(!r.path().join("QGPL/NEW").exists());
    }
}

#[test]
fn routing_contract_alone_cannot_enable_service_execution() {
    let (r, m, mut s) = super::super::tests::fixture();
    setup(&s);
    let (_, d) = admission(&s, Some("QGPL/DESC")).unwrap();
    let mut policy = d.unwrap().1;
    let binding = m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"].clone();
    policy.routing = Some(crate::scheduler::routing::RoutingAdmission {
        rule: DefinitionRef {
            spec: "QGPL/RULE".into(),
            id: "rule-id".into(),
            digest: "a".repeat(64),
        },
        data: "DATA".into(),
        subsystem: binding.subsystem.clone(),
        subsystem_id: binding.subsystem_id.clone(),
    });
    policy.validate().unwrap();
    let before = fs::read(r.path().join("QGPL/DESC")).unwrap();
    s.batch_policy = Some(policy);
    s.batch_binding = Some(binding);
    assert!(verify(&s).is_err());
    assert_eq!(before, fs::read(r.path().join("QGPL/DESC")).unwrap());
}
