//! Copy-on-write revisions: explicit reviewed source, no overwrite or policy refresh.
use super::*;
pub(super) fn handles(command: &str) -> bool {
    matches!(command, "L400REVCLS" | "L400REVJOBD")
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Current definition revision peer required"));
    }
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    if request
        .arguments
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Revision requires keyword parameters"));
    }
    let cmd = request.command.trim().to_ascii_uppercase();
    let cls = cmd == "L400REVCLS";
    let f = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    let allowed: &[&str] = if cls {
        &[
            "FROMCLS", "CLS", "OBJID", "DIGEST", "CONFIRM", "CPUSEC", "MEMMB", "TIMEOUT", "RUNPTY",
        ]
    } else {
        &[
            "FROMJOBD",
            "JOBD",
            "OBJID",
            "DIGEST",
            "CONFIRM",
            "CLS",
            "CLSID",
            "CLSDIGEST",
            "JOBQ",
            "QUEUEID",
            "JOBPTY",
            "CURLIB",
            "INLLIBL",
            "AGESTEP",
        ]
    };
    if f.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(
            "Unsupported revision parameter; no owner/force override",
        ));
    }
    let required = |key: &str| {
        f.get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let from = required(if cls { "FROMCLS" } else { "FROMJOBD" })?;
    let target = required(if cls { "CLS" } else { "JOBD" })?;
    if from.eq_ignore_ascii_case(target) {
        return Err(invalid("Distinct new revision name required; no overwrite"));
    }
    let kind = if cls { "*CLS" } else { "*JOBD" };
    let review = |r: &DefinitionRef| -> io::Result<()> {
        if required("OBJID")? != &r.id
            || required("DIGEST")? != &r.digest
            || required("CONFIRM")? != "*YES"
        {
            return Err(invalid("Exact source ID/hash and CONFIRM(*YES) required"));
        }
        Ok(())
    };
    let bytes = if cls {
        let (mut c, previous) = read::<Class>(session, from, kind)?;
        c.validate()?;
        review(&previous)?;
        for (key, value) in [
            ("CPUSEC", &mut c.cpu_seconds),
            ("MEMMB", &mut c.memory_mb),
            ("TIMEOUT", &mut c.elapsed_seconds),
        ] {
            if let Some(input) = f.get(key) {
                *value = input.parse().map_err(invalid)?;
            }
        }
        if let Some(value) = f.get("RUNPTY") {
            c.run_priority = crate::scheduler::priority::parse(value)?;
        }
        c.version = if c.run_priority.is_some() {
            4
        } else if c.version == 3 || c.elapsed_seconds > 30 {
            3
        } else {
            2
        };
        c.previous = Some(previous);
        c.validate()?;
        serde_json::to_vec(&c)?
    } else {
        let (mut d, previous) = read::<JobDefinition>(session, from, kind)?;
        shape(&d)?;
        review(&previous)?;
        if let Some(queue) = f.get("JOBQ") {
            super::super::Manager::authority(session, queue, "*JOBQ", L400Authority::Use)?;
            let id = queue_identity(&session.context.root, queue)?;
            if required("QUEUEID")? != &id {
                return Err(invalid("Exact reviewed replacement queue ID required"));
            }
            d.queue = queue.clone();
            d.queue_id = Some(id);
        } else if d.queue_id.is_none() || f.contains_key("QUEUEID") {
            return Err(invalid(
                "Explicit JOBQ/QUEUEID required for legacy revision; no automatic identity adoption",
            ));
        }
        if let Some(spec) = f.get("CLS") {
            let (c, class) = read::<Class>(session, spec, "*CLS")?;
            c.validate()?;
            if required("CLSID")? != &class.id || required("CLSDIGEST")? != &class.digest {
                return Err(invalid("Exact reviewed replacement class ID/hash required"));
            }
            d.class = class;
        } else if f.contains_key("CLSID") || f.contains_key("CLSDIGEST") {
            return Err(invalid("Replacement class review requires CLS"));
        }
        if let Some(priority) = f.get("JOBPTY") {
            d.priority = priority.parse().map_err(invalid)?;
        }
        if let Some(library) = f.get("CURLIB") {
            d.current_library = library.clone();
        }
        if let Some(list) = f.get("INLLIBL") {
            d.library_list = list.split_whitespace().map(String::from).collect();
        }
        if let Some(value) = f.get("AGESTEP") {
            d.aging_step = crate::scheduler::aging::parse(value)?;
        }
        d.version = jobd_version(&d.queue, d.aging_step, true);
        d.previous = Some(previous);
        libraries(session, &d)?;
        let (c, class) = read::<Class>(session, &d.class.spec, "*CLS")?;
        c.validate()?;
        if d.class != class {
            return Err(invalid(
                "Inherited class changed; explicit reviewed replacement required",
            ));
        }
        serde_json::to_vec(&d)?
    };
    let path = path(session, target, "", L400Authority::Change)?;
    match fs::symlink_metadata(&path) {
        Ok(_) => return Err(invalid("Revision target already exists; no replacement")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    crate::context::with_context(&session.context, || {
        super::super::super::filesystem::create_catalog_payload(
            &session.context.root,
            &path,
            kind,
            if cls { "CLS" } else { "JOBD" },
            "Immutable reviewed definition revision",
            &bytes,
            &cmd,
        )
    })?;
    let (_, created) = read::<serde_json::Value>(session, target, kind)?;
    Ok(Response {
        tables: vec![ResultTable {
            columns: ["OBJ", "OBJTYPE", "OBJID", "DIGEST", "PHASE"]
                .map(str::to_string)
                .into(),
            rows: vec![vec![
                Some(created.spec),
                Some(kind.into()),
                Some(created.id),
                Some(created.digest),
                Some("REVISED_NEW_OBJECT".into()),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            "New immutable revision journaled; source and all admitted policies unchanged",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn execute(s: &Session, cmd: &str, args: &str) -> io::Result<Response> {
        super::super::command(
            s,
            &Request {
                version: PROTOCOL_VERSION,
                command: cmd.into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
        )
    }
    fn setup(s: &Session) {
        execute(
            s,
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        )
        .unwrap();
        execute(
            s,
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        )
        .unwrap();
    }
    fn review(s: &Session, spec: &str, kind: &str) -> DefinitionRef {
        read::<serde_json::Value>(s, spec, kind).unwrap().1
    }
    fn revise(
        s: &Session,
        source: &str,
        target: &str,
        kind: &str,
        extra: &str,
    ) -> io::Result<Response> {
        let r = review(s, source, kind);
        let key = if kind == "*CLS" { "CLS" } else { "JOBD" };
        execute(
            s,
            &format!("L400REV{key}"),
            &format!(
                "FROM{key}({source}) {key}({target}) OBJID({}) DIGEST({}) CONFIRM(*YES) {extra}",
                r.id, r.digest
            ),
        )
    }
    fn remove(s: &Session, spec: &str, kind: &str) -> io::Result<Response> {
        let r = review(s, spec, kind);
        let key = if kind == "*CLS" { "CLS" } else { "JOBD" };
        execute(
            s,
            &format!("L400DLT{key}"),
            &format!(
                "{key}({spec}) OBJID({}) DIGEST({}) CONFIRM(*YES)",
                r.id, r.digest
            ),
        )
    }
    #[test]
    fn dispatch_aging_revision_is_explicit_bounded_and_immutable() {
        let (_root, _manager, s) = super::super::super::tests::fixture();
        execute(&s, "L400CRTCLS", "CLS(QGPL/AGECLS)").unwrap();
        execute(
            &s,
            "L400CRTJOBD",
            "JOBD(QGPL/AGEBASE) CLS(QGPL/AGECLS) CURLIB(QGPL) INLLIBL(QGPL QSYS) AGESTEP(1000)",
        )
        .unwrap();
        let original = read::<JobDefinition>(&s, "QGPL/AGEBASE", "*JOBD").unwrap();
        assert_eq!((original.0.version, original.0.aging_step), (4, Some(1000)));
        revise(&s, "QGPL/AGEBASE", "QGPL/AGEKEEP", "*JOBD", "").unwrap();
        let keep = read::<JobDefinition>(&s, "QGPL/AGEKEEP", "*JOBD")
            .unwrap()
            .0;
        assert_eq!(
            (keep.version, keep.aging_step, keep.previous),
            (4, Some(1000), Some(original.1.clone()))
        );
        revise(
            &s,
            "QGPL/AGEKEEP",
            "QGPL/AGECLEAR",
            "*JOBD",
            "AGESTEP(*NONE)",
        )
        .unwrap();
        let clear = read::<JobDefinition>(&s, "QGPL/AGECLEAR", "*JOBD")
            .unwrap()
            .0;
        assert_eq!((clear.version, clear.aging_step), (3, None));
        assert!(clear.previous.is_some());
        revise(&s, "QGPL/AGECLEAR", "QGPL/AGEONE", "*JOBD", "AGESTEP(1)").unwrap();
        assert_eq!(
            read::<JobDefinition>(&s, "QGPL/AGEONE", "*JOBD")
                .unwrap()
                .0
                .aging_step,
            Some(1)
        );
        assert_eq!(
            read::<JobDefinition>(&s, "QGPL/AGEBASE", "*JOBD").unwrap(),
            original
        );
        for version in [1, 2, 3, 5] {
            let mut d = original.0.clone();
            d.version = version;
            assert!(shape(&d).is_err());
        }
        let mut d = original.0.clone();
        d.queue_id = None;
        assert!(shape(&d).is_err());
        for step in [0, 1001] {
            let mut d = original.0.clone();
            d.aging_step = Some(step);
            assert!(shape(&d).is_err());
        }
    }
    #[test]
    fn run_priority_revision_preserves_source_inherits_omission_and_clears_explicitly() {
        let (_root, _manager, s) = super::super::super::tests::fixture();
        execute(&s, "L400CRTCLS", "CLS(QGPL/BASEPRI) RUNPTY(99)").unwrap();
        let source = read::<Class>(&s, "QGPL/BASEPRI", "*CLS").unwrap();
        revise(&s, "QGPL/BASEPRI", "QGPL/MIDPRI", "*CLS", "RUNPTY(50)").unwrap();
        let middle = read::<Class>(&s, "QGPL/MIDPRI", "*CLS").unwrap();
        assert_eq!(middle.0.run_priority, Some(50));
        assert_eq!(middle.0.previous, Some(source.1.clone()));
        revise(&s, "QGPL/MIDPRI", "QGPL/SAMEPRI", "*CLS", "CPUSEC(1)").unwrap();
        assert_eq!(
            read::<Class>(&s, "QGPL/SAMEPRI", "*CLS")
                .unwrap()
                .0
                .run_priority,
            Some(50)
        );
        revise(
            &s,
            "QGPL/MIDPRI",
            "QGPL/CLEARPRI",
            "*CLS",
            "RUNPTY(*INHERIT)",
        )
        .unwrap();
        let clear = read::<Class>(&s, "QGPL/CLEARPRI", "*CLS").unwrap().0;
        assert_eq!((clear.version, clear.run_priority), (2, None));
        assert_eq!(clear.previous, Some(middle.1));
        assert_eq!(
            read::<Class>(&s, "QGPL/BASEPRI", "*CLS").unwrap().1,
            source.1
        );
        assert_eq!(
            read::<Class>(&s, "QGPL/BASEPRI", "*CLS")
                .unwrap()
                .0
                .run_priority,
            Some(99)
        );
    }
    #[test]
    fn immutable_revision_can_extend_elapsed_without_altering_old_class_or_lineage() {
        let (_root, _manager, session) = super::super::super::tests::fixture();
        setup(&session);
        let original = read::<Class>(&session, "QGPL/BOUND", "*CLS").unwrap();
        revise(
            &session,
            "QGPL/BOUND",
            "QGPL/LONGCLS",
            "*CLS",
            "TIMEOUT(45)",
        )
        .unwrap();
        let long = read::<Class>(&session, "QGPL/LONGCLS", "*CLS").unwrap();
        assert_eq!(long.0.version, 3);
        assert_eq!(long.0.elapsed_seconds, 45);
        assert_eq!(long.0.previous.as_ref(), Some(&original.1));
        assert_eq!(
            read::<Class>(&session, "QGPL/BOUND", "*CLS").unwrap(),
            original
        );
        revise(
            &session,
            "QGPL/LONGCLS",
            "QGPL/SMALLCLS",
            "*CLS",
            "TIMEOUT(5)",
        )
        .unwrap();
        let smaller = read::<Class>(&session, "QGPL/SMALLCLS", "*CLS").unwrap();
        assert_eq!(smaller.0.version, 3);
        assert_eq!(smaller.0.previous.as_ref(), Some(&long.1));
    }

    #[test]
    fn revisions_capture_lineage_and_new_defaults_without_refreshing_admitted_jobs() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        m.command(
            &s,
            &Request {
                version: PROTOCOL_VERSION,
                command: "SBMJOB".into(),
                arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC)").unwrap(),
                structured: true,
            },
        )
        .unwrap();
        let before = serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap();
        let bytes = fs::read(r.path().join("QGPL/DESC")).unwrap();
        let source = review(&s, "QGPL/DESC", "*JOBD");
        let cls = review(&s, "QGPL/BOUND", "*CLS");
        revise(
            &s,
            "QGPL/BOUND",
            "QGPL/NEXTCLS",
            "*CLS",
            "CPUSEC(2) MEMMB(128) TIMEOUT(2)",
        )
        .unwrap();
        let next = review(&s, "QGPL/NEXTCLS", "*CLS");
        revise(
            &s,
            "QGPL/DESC",
            "QGPL/NEXTDESC",
            "*JOBD",
            &format!(
                "JOBPTY(9) CURLIB(QSYS) CLS(QGPL/NEXTCLS) CLSID({}) CLSDIGEST({})",
                next.id, next.digest
            ),
        )
        .unwrap();
        let (c, _) = read::<Class>(&s, "QGPL/NEXTCLS", "*CLS").unwrap();
        assert_eq!(c.version, 2);
        assert_eq!(c.previous, Some(cls));
        let (d, dr) = read::<JobDefinition>(&s, "QGPL/NEXTDESC", "*JOBD").unwrap();
        assert_eq!(d.version, 3);
        assert_eq!(d.previous, Some(source.clone()));
        assert_ne!(dr.id, source.id);
        let (ctx, policy) = admission(&s, Some("QGPL/NEXTDESC")).unwrap();
        assert_eq!(ctx.current_library, "QSYS");
        assert_eq!(policy.unwrap().1.cpu_seconds, 2);
        assert_eq!(d.priority, 9);
        assert_eq!(
            before,
            serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap()
        );
        assert_eq!(bytes, fs::read(r.path().join("QGPL/DESC")).unwrap());
        assert_eq!(
            admission(&s, Some("QGPL/DESC"))
                .unwrap()
                .1
                .unwrap()
                .1
                .cpu_seconds,
            1
        );
        super::super::super::super::filesystem::recover(r.path()).unwrap();
        assert_eq!(review(&s, "QGPL/NEXTDESC", "*JOBD"), dr);
    }
    #[test]
    fn source_reviews_confirmation_limits_and_existing_targets_fail_without_writes() {
        let (r, _m, s) = super::super::super::tests::fixture();
        setup(&s);
        let c = review(&s, "QGPL/BOUND", "*CLS");
        let bytes = fs::read(r.path().join("QGPL/BOUND")).unwrap();
        let args = format!(
            "FROMCLS(QGPL/BOUND) CLS(QGPL/NEW) OBJID({}) DIGEST({}) CONFIRM(*YES)",
            c.id, c.digest
        );
        for bad in [
            args.replace("*YES", "*NO"),
            args.replace(&c.id, "stale"),
            args.replace(&c.digest, "stale"),
            format!("{args} USER(ROOT)"),
            format!("{args} CPUSEC(21)"),
            format!("{args} MEMMB(0)"),
            args.replace("CLS(QGPL/NEW)", "CLS(QGPL/BOUND)"),
        ] {
            assert!(execute(&s, "L400REVCLS", &bad).is_err());
            assert!(!r.path().join("QGPL/NEW").exists());
            assert_eq!(bytes, fs::read(r.path().join("QGPL/BOUND")).unwrap());
        }
        revise(&s, "QGPL/BOUND", "QGPL/NEW", "*CLS", "").unwrap();
        let new_bytes = fs::read(r.path().join("QGPL/NEW")).unwrap();
        assert!(execute(&s, "L400REVCLS", &args).is_err());
        assert_eq!(new_bytes, fs::read(r.path().join("QGPL/NEW")).unwrap());
        xattr::set(
            r.path().join("QGPL/BOUND"),
            object::L400_ID_ATTR,
            b"replacement",
        )
        .unwrap();
        assert!(execute(&s, "L400REVCLS", &args.replace("QGPL/NEW", "QGPL/OTHER")).is_err());
        assert!(!r.path().join("QGPL/OTHER").exists());
    }
    #[test]
    fn descendants_retain_ancestors_until_reviewed_unused_removal() {
        let (_r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m);
        setup(&s);
        revise(&s, "QGPL/BOUND", "QGPL/NEXT", "*CLS", "").unwrap();
        revise(&s, "QGPL/NEXT", "QGPL/THIRD", "*CLS", "").unwrap();
        revise(&s, "QGPL/DESC", "QGPL/NEXTDESC", "*JOBD", "").unwrap();
        assert!(
            remove(&s, "QGPL/DESC", "*JOBD")
                .unwrap_err()
                .to_string()
                .contains("ancestor")
        );
        remove(&s, "QGPL/NEXTDESC", "*JOBD").unwrap();
        remove(&s, "QGPL/DESC", "*JOBD").unwrap();
        assert!(
            remove(&s, "QGPL/BOUND", "*CLS")
                .unwrap_err()
                .to_string()
                .contains("ancestor")
        );
        assert!(
            remove(&s, "QGPL/NEXT", "*CLS")
                .unwrap_err()
                .to_string()
                .contains("ancestor")
        );
        remove(&s, "QGPL/THIRD", "*CLS").unwrap();
        remove(&s, "QGPL/NEXT", "*CLS").unwrap();
        remove(&s, "QGPL/BOUND", "*CLS").unwrap();
    }
    #[test]
    fn inherited_dependencies_are_not_adopted_without_explicit_exact_replacement_review() {
        let (r, m, s) = super::super::super::tests::fixture();
        setup(&s);
        xattr::set(
            r.path().join("QSYS/QBATCH"),
            object::L400_ID_ATTR,
            b"replacement",
        )
        .unwrap();
        for extra in ["", "JOBQ(QBATCH)", "JOBQ(QBATCH) QUEUEID(stale)"] {
            assert!(revise(&s, "QGPL/DESC", "QGPL/NEW", "*JOBD", extra).is_err());
            assert!(!r.path().join("QGPL/NEW").exists());
        }
        revise(
            &s,
            "QGPL/DESC",
            "QGPL/NEW",
            "*JOBD",
            "JOBQ(QBATCH) QUEUEID(replacement)",
        )
        .unwrap();
        assert!(
            m.command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/NEW)")
                        .unwrap(),
                    structured: true
                }
            )
            .is_err()
        );
        xattr::set(
            r.path().join("QGPL/BOUND"),
            object::L400_ID_ATTR,
            b"changed-class",
        )
        .unwrap();
        assert!(
            revise(
                &s,
                "QGPL/DESC",
                "QGPL/OTHER",
                "*JOBD",
                "JOBQ(QBATCH) QUEUEID(replacement)"
            )
            .is_err()
        );
        assert!(!r.path().join("QGPL/OTHER").exists());
    }
    #[test]
    fn legacy_revision_requires_explicit_review_and_never_edits_or_upgrades_source() {
        let (r, _m, s) = super::super::super::tests::fixture();
        setup(&s);
        let path = r.path().join("QGPL/DESC");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["version"] = 1.into();
        value.as_object_mut().unwrap().remove("queue_id");
        let bytes = serde_json::to_vec(&value).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(revise(&s, "QGPL/DESC", "QGPL/NEW", "*JOBD", "").is_err());
        assert!(!r.path().join("QGPL/NEW").exists());
        let id = queue_identity(r.path(), "QBATCH").unwrap();
        revise(
            &s,
            "QGPL/DESC",
            "QGPL/NEW",
            "*JOBD",
            &format!("JOBQ(QBATCH) QUEUEID({id})"),
        )
        .unwrap();
        assert_eq!(bytes, fs::read(&path).unwrap());
        assert!(admission(&s, Some("QGPL/DESC")).is_err());
        admission(&s, Some("QGPL/NEW")).unwrap();
    }
    #[test]
    fn source_authority_is_current_and_source_owner_is_never_inherited() {
        let (r, _m, s) = super::super::super::tests::fixture();
        setup(&s);
        let other = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        auth::set_object_authorities(
            &r.path().join("QGPL"),
            &[("*PUBLIC".into(), L400Authority::Change)].into(),
        )
        .unwrap();
        auth::set_object_authorities(
            &r.path().join("QGPL/BOUND"),
            &[("*PUBLIC".into(), L400Authority::Use)].into(),
        )
        .unwrap();
        let original = xattr::get(r.path().join("QGPL/BOUND"), object::L400_OWNER_ATTR)
            .unwrap()
            .unwrap();
        revise(&other, "QGPL/BOUND", "QGPL/NEW", "*CLS", "").unwrap();
        let owner = xattr::get(r.path().join("QGPL/NEW"), object::L400_OWNER_ATTR)
            .unwrap()
            .unwrap();
        assert_eq!(owner, other.context.identity.profile.as_bytes());
        assert_ne!(owner, original);
        let source = review(&other, "QGPL/BOUND", "*CLS");
        auth::set_object_authorities(
            &r.path().join("QGPL/BOUND"),
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        assert!(
            execute(
                &other,
                "L400REVCLS",
                &format!(
                    "FROMCLS(QGPL/BOUND) CLS(QGPL/OTHER) OBJID({}) DIGEST({}) CONFIRM(*YES)",
                    source.id, source.digest
                )
            )
            .is_err()
        );
        assert!(!r.path().join("QGPL/OTHER").exists());
        read::<Class>(&other, "QGPL/NEW", "*CLS").unwrap();
    }
    #[test]
    fn malformed_revision_versions_and_private_lineage_fail_closed() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m);
        setup(&s);
        execute(&s, "L400CRTCLS", "CLS(QGPL/UNUSED)").unwrap();
        let path = r.path().join("QGPL/BOUND");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["version"] = 2.into();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(revise(&s, "QGPL/BOUND", "QGPL/NEW", "*CLS", "").is_err());
        assert!(remove(&s, "QGPL/UNUSED", "*CLS").is_err());
        assert!(r.path().join("QGPL/UNUSED").exists());
    }
}
