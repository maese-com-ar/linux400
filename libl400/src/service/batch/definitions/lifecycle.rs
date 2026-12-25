//! Reviewed definition deletion preserves every durable history and dependency.
use super::*;
fn current(session: &Session, spec: &str, kind: &str) -> io::Result<DefinitionRef> {
    if kind == "*CLS" {
        let (c, r) = read::<Class>(session, spec, kind)?;
        c.validate()?;
        Ok(r)
    } else {
        let (d, r) = read::<JobDefinition>(session, spec, kind)?;
        shape(&d)?;
        Ok(r)
    }
}
pub(super) fn matches(reference: &DefinitionRef, target: &DefinitionRef) -> bool {
    reference.spec.eq_ignore_ascii_case(&target.spec) || reference.id == target.id
}
pub(super) fn handles(command: &str) -> bool {
    matches!(command, "L400DSPDEF" | "L400DLTCLS" | "L400DLTJOBD")
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Current definition peer required"));
    }
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    if request
        .arguments
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Definition lifecycle requires keyword parameters"));
    }
    let cmd = request.command.trim().to_ascii_uppercase();
    let inspect = cmd == "L400DSPDEF";
    let f = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    let key = if inspect {
        "OBJ"
    } else if cmd == "L400DLTCLS" {
        "CLS"
    } else {
        "JOBD"
    };
    let allowed: &[&str] = if inspect {
        &["OBJ", "OBJTYPE"]
    } else {
        &[key, "OBJID", "DIGEST", "CONFIRM"]
    };
    if f.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(
            "Unsupported definition lifecycle parameter; no owner/force override",
        ));
    }
    let required = |key: &str| {
        f.get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let kind = if inspect {
        required("OBJTYPE")?.as_str()
    } else if cmd == "L400DLTCLS" {
        "*CLS"
    } else {
        "*JOBD"
    };
    if !matches!(kind, "*CLS" | "*JOBD") {
        return Err(invalid(
            "Only *CLS/*JOBD definition inspection is supported",
        ));
    }
    let spec = required(key)?;
    let target = current(session, spec, kind)?;
    if !inspect {
        let p = path(session, spec, kind, L400Authority::All)?;
        path(session, spec, "", L400Authority::Change)?;
        if required("OBJID")? != &target.id
            || required("DIGEST")? != &target.digest
            || required("CONFIRM")? != "*YES"
        {
            return Err(invalid(
                "Exact definition ID/digest review and CONFIRM(*YES) required",
            ));
        }
        let manager = session
            .batch
            .as_ref()
            .ok_or_else(|| invalid("Scheduler history required for safe definition deletion"))?;
        if manager.root != session.context.root {
            return Err(invalid("Definition scheduler namespace mismatch"));
        }
        let store = manager
            .store
            .lock()
            .map_err(|_| invalid("Scheduler history unavailable"))?;
        if store.snapshot()?.jobs.values().any(|job| {
            job.policy.as_ref().is_some_and(|policy| {
                matches(&policy.jobd, &target) || matches(&policy.class, &target)
            })
        }) {
            return Err(invalid(
                "Durable job history retains definition; no purge or replacement",
            ));
        }
        if kind == "*CLS"
            && visit_job_definitions(&session.context.root, |d| matches(&d.class, &target))?
        {
            return Err(invalid(
                "JOBD dependency retains class; remove reviewed unused definitions first",
            ));
        }
        if kind == "*CLS" && routing::references_class(&session.context.root, &target)? {
            return Err(invalid("Routing dependency retains class"));
        }
        if references_previous(&session.context.root, &target, kind)? {
            return Err(invalid(
                "Definition revision retains its ancestor; remove reviewed unused descendants first",
            ));
        }
        crate::context::with_context(&session.context, || {
            super::super::super::filesystem::move_or_delete(&session.context.root, &p, None)
        })?;
        drop(store);
    }
    Ok(Response {
        tables: vec![ResultTable {
            columns: ["OBJ", "OBJTYPE", "OBJID", "DIGEST", "PHASE"]
                .map(str::to_string)
                .into(),
            rows: vec![vec![
                Some(target.spec),
                Some(kind.into()),
                Some(target.id),
                Some(target.digest),
                Some(if inspect { "REVIEWED" } else { "DELETED" }.into()),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            if inspect {
                "Authorized immutable definition identity and payload digest"
            } else {
                "Unused definition removed durably; no job or history changed"
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(s: &Session, cmd: &str, args: &str) -> io::Result<Response> {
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
        request(
            s,
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        )
        .unwrap();
        request(
            s,
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        )
        .unwrap();
    }
    fn deletion(s: &Session, spec: &str, kind: &str) -> String {
        let t = current(s, spec, kind).unwrap();
        format!(
            "{}({spec}) OBJID({}) DIGEST({}) CONFIRM(*YES)",
            if kind == "*CLS" { "CLS" } else { "JOBD" },
            t.id,
            t.digest
        )
    }
    #[test]
    fn reviewed_unused_deletion_respects_dependency_and_new_identity() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        let before = serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap();
        let cls = deletion(&s, "QGPL/BOUND", "*CLS");
        let jobd = deletion(&s, "QGPL/DESC", "*JOBD");
        assert!(request(&s, "L400DLTCLS", &cls).is_err());
        request(&s, "L400DSPDEF", "OBJ(QGPL/DESC) OBJTYPE(*JOBD)").unwrap();
        request(&s, "L400DLTJOBD", &jobd).unwrap();
        request(&s, "L400DLTCLS", &cls).unwrap();
        assert!(!r.path().join("QGPL/DESC").exists());
        assert!(!r.path().join("QGPL/BOUND").exists());
        assert_eq!(
            before,
            serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap()
        );
        setup(&s);
        assert!(request(&s, "L400DLTJOBD", &jobd).is_err());
        assert!(request(&s, "L400DLTCLS", &cls).is_err());
        super::super::super::super::filesystem::recover(r.path()).unwrap();
        assert!(current(&s, "QGPL/DESC", "*JOBD").is_ok());
    }
    #[test]
    fn stale_review_confirmation_missing_history_and_identity_fail_closed() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        setup(&s);
        let args = deletion(&s, "QGPL/DESC", "*JOBD");
        assert!(request(&s, "L400DLTJOBD", &args).is_err());
        s.batch = Some(m);
        let before = fs::read(r.path().join("QGPL/DESC")).unwrap();
        for bad in [
            args.replace("*YES", "*NO"),
            format!("{args} FORCE(*YES)"),
            args.replace("DIGEST(", "DIGEST(stale"),
        ] {
            assert!(request(&s, "L400DLTJOBD", &bad).is_err());
        }
        assert_eq!(before, fs::read(r.path().join("QGPL/DESC")).unwrap());
        xattr::remove(r.path().join("QGPL/DESC"), crate::object::L400_ID_ATTR).unwrap();
        assert!(request(&s, "L400DSPDEF", "OBJ(QGPL/DESC) OBJTYPE(*JOBD)").is_err());
        assert!(request(&s, "L400DLTJOBD", &args).is_err());
        assert!(admission(&s, Some("QGPL/DESC")).is_err());
    }
    #[test]
    fn durable_cancelled_history_blocks_both_definitions() {
        let (_r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        let submitted = m
            .command(
                &s,
                &Request {
                    version: PROTOCOL_VERSION,
                    command: "SBMJOB".into(),
                    arguments: crate::cl::tokenize("CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC)")
                        .unwrap(),
                    structured: true,
                },
            )
            .unwrap();
        let number: u64 = submitted
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        m.command(
            &s,
            &Request {
                version: PROTOCOL_VERSION,
                command: "ENDJOB".into(),
                arguments: vec![format!("JOB({number})")],
                structured: true,
            },
        )
        .unwrap();
        let before = serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap();
        for (cmd, spec, kind) in [
            ("L400DLTJOBD", "QGPL/DESC", "*JOBD"),
            ("L400DLTCLS", "QGPL/BOUND", "*CLS"),
        ] {
            assert!(
                request(&s, cmd, &deletion(&s, spec, kind))
                    .unwrap_err()
                    .to_string()
                    .contains("history")
            );
        }
        assert_eq!(
            before,
            serde_json::to_value(m.store.lock().unwrap().snapshot().unwrap()).unwrap()
        );
    }
    #[test]
    fn corrupt_unrelated_dependency_prevents_proving_absence() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m);
        setup(&s);
        request(&s, "L400CRTCLS", "CLS(QGPL/UNUSED)").unwrap();
        fs::write(r.path().join("QGPL/DESC"), b"private malformed dependency").unwrap();
        let err = request(&s, "L400DLTCLS", &deletion(&s, "QGPL/UNUSED", "*CLS"))
            .unwrap_err()
            .to_string();
        assert!(!err.contains("private malformed"));
        assert!(r.path().join("QGPL/UNUSED").exists());
    }
    #[test]
    fn current_object_authority_cannot_be_replaced_by_review_token() {
        let (r, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        let args = deletion(&s, "QGPL/DESC", "*JOBD");
        let mut other = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        other.batch = Some(m);
        for name in ["QGPL", "QGPL/DESC"] {
            auth::set_object_authorities(
                &r.path().join(name),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        }
        request(&other, "L400DSPDEF", "OBJ(QGPL/DESC) OBJTYPE(*JOBD)").unwrap();
        assert!(request(&other, "L400DLTJOBD", &args).is_err());
        assert!(r.path().join("QGPL/DESC").exists());
    }
}
