//! Immutable Linux/400 routes: exact/ANY admission, never routing-step execution.
use super::*;
use crate::scheduler::{
    QueueBinding,
    routing::{self as contract, RoutingRule},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    version: u32,
    subsystem: String,
    subsystem_id: String,
    sequence: u16,
    comparison: String,
    class: DefinitionRef,
    limits: Class,
}
impl Entry {
    fn rule(&self, reference: DefinitionRef) -> io::Result<RoutingRule> {
        self.limits.validate()?;
        if !matches!(self.version, 1 | 2)
            || (self.version == 2) != self.limits.run_priority.is_some()
        {
            return Err(invalid("Unsupported routing payload"));
        }
        let rule = RoutingRule {
            reference,
            subsystem: self.subsystem.clone(),
            subsystem_id: self.subsystem_id.clone(),
            sequence: self.sequence,
            comparison: self.comparison.clone(),
            class: self.class.clone(),
            cpu_seconds: self.limits.cpu_seconds,
            memory_mb: self.limits.memory_mb,
            elapsed_seconds: self.limits.elapsed_seconds,
            run_priority: self.limits.run_priority,
        };
        rule.validate()?;
        Ok(rule)
    }
}
/// Data-only decoder shared with the cold cohort. No path, identity lookup,
/// authority grant, current routing selection or publication is performed.
pub(super) fn cohort_payload(
    bytes: &[u8],
    reference: DefinitionRef,
) -> io::Result<(RoutingRule, Class)> {
    let entry: Entry = serde_json::from_slice(bytes).map_err(invalid)?;
    Ok((entry.rule(reference)?, entry.limits))
}
fn current(session: &Session) -> io::Result<()> {
    if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
        != session.context.identity
    {
        return Err(invalid("Current routing peer required"));
    }
    Ok(())
}
fn reference(root: &Path, p: &Path, bytes: &[u8]) -> io::Result<DefinitionRef> {
    let r = DefinitionRef {
        spec: p
            .strip_prefix(root)
            .map_err(invalid)?
            .to_str()
            .ok_or_else(|| invalid("Invalid routing catalog path"))?
            .into(),
        id: String::from_utf8(
            xattr::get(p, object::L400_ID_ATTR)?
                .ok_or_else(|| invalid("Routing persistent ID missing"))?,
        )
        .map_err(invalid)?,
        digest: crate::spool::digest(bytes),
    };
    r.validate()?;
    Ok(r)
}
fn catalog(root: &Path) -> io::Result<Vec<RoutingRule>> {
    let mut rules = Vec::new();
    visit_payload_paths(root, "*RTGE", |p, bytes| {
        let entry: Entry =
            serde_json::from_slice(bytes).map_err(|_| invalid("Invalid routing catalog"))?;
        rules.push(entry.rule(reference(root, p, bytes)?)?);
        Ok(false)
    })
    .map_err(|_| invalid("Invalid routing catalog"))?;
    contract::validate_catalog(&rules)?;
    Ok(rules)
}
fn subsystem(session: &Session, name: &str, id: &str, authority: L400Authority) -> io::Result<()> {
    super::super::Manager::authority(session, name, "*SBSD", authority)?;
    if super::super::catalog_identity(&session.context.root, name, "*SBSD")? != id {
        return Err(invalid("Routing subsystem identity changed"));
    }
    Ok(())
}
pub(super) fn reviewed_rule(session: &Session, spec: &str) -> io::Result<RoutingRule> {
    current(session)?;
    let (entry, reference) = read::<Entry>(session, spec, "*RTGE")?;
    let rule = entry.rule(reference)?;
    subsystem(
        session,
        &rule.subsystem,
        &rule.subsystem_id,
        L400Authority::Use,
    )?;
    let (limits, class) = read::<Class>(session, &rule.class.spec, "*CLS")?;
    limits.validate()?;
    if class != rule.class || limits != entry.limits {
        return Err(invalid("Routing class identity/content changed"));
    }
    Ok(rule)
}
pub(in crate::service::batch) fn admit(
    session: &Session,
    base: &ExecutionPolicy,
    binding: &QueueBinding,
    data: &str,
    snapshot: &crate::scheduler::Snapshot,
) -> io::Result<ExecutionPolicy> {
    current(session)?;
    let rules =
        catalog(&session.context.root).map_err(|_| invalid("Routing admission unavailable"))?;
    let selected = contract::select_authorized(&rules, binding, data, |rule| {
        if reviewed_rule(session, &rule.reference.spec)? != *rule {
            return Err(invalid("Routing review changed"));
        }
        Ok(())
    })
    .map_err(|_| invalid("Routing admission unavailable"))?;
    if snapshot.jobs.values().any(|j| {
        j.policy
            .as_ref()
            .and_then(|p| p.routing.as_ref())
            .is_some_and(|r| {
                lifecycle::matches(&r.rule, &selected.reference) && r.rule != selected.reference
            })
    }) {
        return Err(invalid(
            "Historical routing namespace changed; no replacement adoption",
        ));
    }
    contract::capture(base, selected, binding, data)
}
pub(super) fn references_class(root: &Path, target: &DefinitionRef) -> io::Result<bool> {
    Ok(catalog(root)?
        .iter()
        .any(|r| lifecycle::matches(&r.class, target)))
}
pub(in crate::service::batch) fn references_subsystem(
    root: &Path,
    name: &str,
    id: &str,
) -> io::Result<bool> {
    let name = crate::scheduler::registry::canonical_name(name)?;
    Ok(catalog(root)?.iter().any(|r| {
        crate::scheduler::registry::canonical_name(&r.subsystem)
            .is_ok_and(|candidate| candidate.as_str().eq_ignore_ascii_case(name.as_str()))
            || r.subsystem_id == id
    }))
}
pub(super) fn handles(cmd: &str) -> bool {
    matches!(cmd, "L400CRTRTG" | "L400DSPRTG" | "L400DLTRTG")
}
pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    current(session)?;
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    if request
        .arguments
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Routing requires keyword parameters"));
    }
    let cmd = request.command.trim().to_ascii_uppercase();
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    let allowed: &[&str] = match cmd.as_str() {
        "L400CRTRTG" => &[
            "RTG",
            "SBS",
            "SBSID",
            "SEQ",
            "CMPVAL",
            "CLS",
            "CLSID",
            "CLSDIGEST",
            "CONFIRM",
        ],
        "L400DSPRTG" => &["RTG"],
        "L400DLTRTG" => &["RTG", "OBJID", "DIGEST", "CONFIRM"],
        _ => return Err(invalid("Unsupported routing command")),
    };
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(
            "Unsupported routing field; no identity/force override",
        ));
    }
    let required = |k: &str| {
        fields
            .get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let spec = required("RTG")?;
    let manager = session
        .batch
        .as_ref()
        .ok_or_else(|| invalid("Routing requires configured scheduler"))?;
    if manager.root != session.context.root {
        return Err(invalid("Routing namespace mismatch"));
    }
    // Called under catalog write lock; keep catalog -> scheduler lock ordering.
    let store = manager
        .store
        .lock()
        .map_err(|_| invalid("Routing scheduler unavailable"))?;
    if cmd == "L400CRTRTG" {
        if required("CONFIRM")? != "*YES" {
            return Err(invalid("Routing review confirmation required"));
        }
        let subsystem_name =
            crate::scheduler::registry::exact_key(store.snapshot()?, required("SBS")?)?;
        let sbs = subsystem_name.as_str();
        let sbs_id = required("SBSID")?;
        subsystem(session, sbs, sbs_id, L400Authority::All)?;
        if store.snapshot()?.catalog_subsystems.get(sbs) != Some(sbs_id) {
            return Err(invalid(
                "Routing subsystem not registered by reviewed identity",
            ));
        }
        let (limits, class) = read::<Class>(session, required("CLS")?, "*CLS")?;
        limits.validate()?;
        if &class.id != required("CLSID")? || &class.digest != required("CLSDIGEST")? {
            return Err(invalid("Reviewed routing class differs"));
        }
        let entry = Entry {
            version: if limits.run_priority.is_some() { 2 } else { 1 },
            subsystem: sbs.into(),
            subsystem_id: sbs_id.clone(),
            sequence: required("SEQ")?.parse().map_err(invalid)?,
            comparison: required("CMPVAL")?.clone(),
            class,
            limits,
        };
        let target = path(session, spec, "", L400Authority::Change)?;
        match fs::symlink_metadata(&target) {
            Ok(_) => return Err(invalid("Routing target exists; no overwrite")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut all = catalog(&session.context.root)?;
        // A temporary noncatalog identity is used only to check duplicate shape;
        // the filesystem journal supplies the actual persistent identity.
        all.push(entry.rule(DefinitionRef {
            spec: spec.clone(),
            id: format!("pending-{spec}"),
            digest: "0".repeat(64),
        })?);
        contract::validate_catalog(&all)?;
        let bytes = serde_json::to_vec(&entry)?;
        crate::context::with_context(&session.context, || {
            super::super::super::filesystem::create_catalog_payload(
                &session.context.root,
                &target,
                "*RTGE",
                "RTGE",
                "Immutable Linux/400 route",
                &bytes,
                &cmd,
            )
        })?;
    }
    let rule = reviewed_rule(session, spec)?;
    if cmd == "L400DLTRTG" {
        let p = path(session, spec, "*RTGE", L400Authority::All)?;
        path(session, spec, "", L400Authority::Change)?;
        subsystem(
            session,
            &rule.subsystem,
            &rule.subsystem_id,
            L400Authority::All,
        )?;
        if required("OBJID")? != &rule.reference.id
            || required("DIGEST")? != &rule.reference.digest
            || required("CONFIRM")? != "*YES"
        {
            return Err(invalid("Exact routing ID/hash and CONFIRM(*YES) required"));
        }
        if store.snapshot()?.jobs.values().any(|j| {
            j.policy
                .as_ref()
                .and_then(|p| p.routing.as_ref())
                .is_some_and(|r| lifecycle::matches(&r.rule, &rule.reference))
        }) {
            return Err(invalid("Durable job history retains routing rule"));
        }
        crate::context::with_context(&session.context, || {
            super::super::super::filesystem::move_or_delete(&session.context.root, &p, None)
        })?;
    }
    Ok(Response {
        tables: vec![ResultTable {
            columns: ["OBJ", "OBJTYPE", "OBJID", "DIGEST", "PHASE"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            rows: vec![vec![
                Some(spec.clone()),
                Some("*RTGE".into()),
                Some(rule.reference.id.clone()),
                Some(rule.reference.digest.clone()),
                Some(
                    if cmd == "L400DLTRTG" {
                        "DELETED"
                    } else {
                        "REVIEWED"
                    }
                    .into(),
                ),
            ]],
        }],
        ..Response::status("CPF0000", serde_json::to_string(&rule)?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(s: &Session, cmd: &str, args: &str) -> Request {
        let _ = s;
        Request {
            version: PROTOCOL_VERSION,
            command: cmd.into(),
            arguments: crate::cl::tokenize(args).unwrap(),
            structured: true,
        }
    }
    fn define(s: &Session, cmd: &str, args: &str) -> io::Result<Response> {
        super::super::command(s, &request(s, cmd, args))
    }
    fn setup(s: &Session) {
        define(
            s,
            "L400CRTCLS",
            "CLS(QGPL/BASECLS) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        )
        .unwrap();
        define(
            s,
            "L400CRTCLS",
            "CLS(QGPL/NEXTCLS) CPUSEC(2) MEMMB(128) TIMEOUT(2)",
        )
        .unwrap();
        define(
            s,
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BASECLS) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        )
        .unwrap();
    }
    fn create(s: &Session, name: &str, sequence: u16, cls: &str) -> io::Result<Response> {
        let b = s
            .batch
            .as_ref()
            .unwrap()
            .store
            .lock()
            .unwrap()
            .snapshot()
            .unwrap()
            .catalog_queues["QBATCH"]
            .clone();
        let (_, c) = read::<Class>(s, cls, "*CLS").unwrap();
        define(
            s,
            "L400CRTRTG",
            &format!(
                "RTG(QGPL/{name}) SBS(QSYS/{}) SBSID({}) SEQ({sequence}) CMPVAL(*ANY) CLS({cls}) CLSID({}) CLSDIGEST({}) CONFIRM(*YES)",
                b.subsystem, b.subsystem_id, c.id, c.digest
            ),
        )
    }
    fn submit(s: &Session, data: &str) -> io::Result<u64> {
        let m = s.batch.as_ref().unwrap();
        let r = m.command(
            s,
            &request(
                s,
                "SBMJOB",
                &format!("CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/DESC) RTGDTA({data})"),
            ),
        )?;
        Ok(r.message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap())
    }
    fn deletion(s: &Session, name: &str) -> io::Result<Response> {
        let r = reviewed_rule(s, &format!("QGPL/{name}"))?.reference;
        define(
            s,
            "L400DLTRTG",
            &format!(
                "RTG({}) OBJID({}) DIGEST({}) CONFIRM(*YES)",
                r.spec, r.id, r.digest
            ),
        )
    }
    #[test]
    fn authenticated_admissions_pin_rules_and_new_priority_only_changes_future_jobs() {
        let (root, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        create(&s, "OLD", 20, "QGPL/BASECLS").unwrap();
        let old = submit(&s, "DATA").unwrap();
        let policy = m.store.lock().unwrap().snapshot().unwrap().jobs[&old]
            .policy
            .clone()
            .unwrap();
        create(&s, "NEW", 1, "QGPL/NEXTCLS").unwrap();
        let new = submit(&s, "DATA").unwrap();
        let snapshot = m.store.lock().unwrap().snapshot().unwrap().clone();
        assert_eq!(snapshot.jobs[&old].policy.as_ref(), Some(&policy));
        assert_eq!(snapshot.jobs[&old].context.uid, s.peer.uid);
        assert_eq!(snapshot.jobs[&new].policy.as_ref().unwrap().cpu_seconds, 2);
        s.batch_policy = Some(policy);
        s.batch_binding = snapshot.jobs[&old].binding.clone();
        super::super::verify(&s).unwrap();
        assert!(deletion(&s, "OLD").is_err());
        assert!(
            references_class(
                root.path(),
                &read::<Class>(&s, "QGPL/NEXTCLS", "*CLS").unwrap().1
            )
            .unwrap()
        );
        assert!(
            references_subsystem(
                root.path(),
                &snapshot.jobs[&old].binding.as_ref().unwrap().subsystem,
                &snapshot.jobs[&old].binding.as_ref().unwrap().subsystem_id
            )
            .unwrap()
        );
        let before = m.store.lock().unwrap().snapshot().unwrap().clone();
        assert!(create(&s, "DUP", 1, "QGPL/BASECLS").is_err());
        assert_eq!(m.store.lock().unwrap().snapshot().unwrap(), &before);
        assert!(!root.path().join("QGPL/DUP").exists());
    }
    #[test]
    fn replacement_rule_or_class_denies_before_call_and_preserves_saved_admission() {
        for target in ["OLD", "BASECLS", "payload"] {
            let (root, m, mut s) = super::super::super::tests::fixture();
            s.batch = Some(m.clone());
            setup(&s);
            create(&s, "OLD", 20, "QGPL/BASECLS").unwrap();
            let n = submit(&s, "DATA").unwrap();
            let snapshot = m.store.lock().unwrap().snapshot().unwrap().clone();
            s.batch_policy = snapshot.jobs[&n].policy.clone();
            s.batch_binding = snapshot.jobs[&n].binding.clone();
            if target == "payload" {
                let p = root.path().join("QGPL/OLD");
                let mut bytes = fs::read(&p).unwrap();
                bytes.push(b' ');
                fs::write(&p, bytes).unwrap();
            } else {
                xattr::set(
                    root.path().join("QGPL").join(target),
                    object::L400_ID_ATTR,
                    b"replacement",
                )
                .unwrap();
            }
            assert!(super::super::verify(&s).is_err());
            assert!(submit(&s, "DATA").is_err());
            assert_eq!(m.store.lock().unwrap().snapshot().unwrap(), &snapshot);
            assert!(snapshot.jobs[&n].process.is_none());
        }
    }
    #[test]
    fn unused_route_deletion_is_reviewed_journaled_and_recreation_has_new_identity() {
        let (root, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m);
        setup(&s);
        create(&s, "UNUSED", 20, "QGPL/BASECLS").unwrap();
        let original = reviewed_rule(&s, "QGPL/UNUSED").unwrap().reference;
        assert!(
            define(
                &s,
                "L400DLTRTG",
                &format!(
                    "RTG(QGPL/UNUSED) OBJID({}) DIGEST({}) CONFIRM(*NO)",
                    original.id, original.digest
                )
            )
            .is_err()
        );
        deletion(&s, "UNUSED").unwrap();
        super::super::super::super::filesystem::recover(root.path()).unwrap();
        assert!(!root.path().join("QGPL/UNUSED").exists());
        create(&s, "UNUSED", 20, "QGPL/BASECLS").unwrap();
        assert_ne!(
            reviewed_rule(&s, "QGPL/UNUSED").unwrap().reference.id,
            original.id
        );
        assert!(
            define(
                &s,
                "L400DLTRTG",
                &format!(
                    "RTG(QGPL/UNUSED) OBJID({}) DIGEST({}) CONFIRM(*YES)",
                    original.id, original.digest
                )
            )
            .is_err()
        );
    }
    #[test]
    fn missing_jobd_or_match_or_malformed_private_catalog_never_mutates_scheduler() {
        let (root, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        let before = m.store.lock().unwrap().snapshot().unwrap().clone();
        assert!(submit(&s, "DATA").is_err());
        assert!(
            m.command(
                &s,
                &request(&s, "SBMJOB", "CMD(CALL PGM(QGPL/TRUE)) RTGDTA(DATA)")
            )
            .is_err()
        );
        create(&s, "OLD", 20, "QGPL/BASECLS").unwrap();
        fs::write(root.path().join("QGPL/OLD"), b"private malformed payload").unwrap();
        let error = submit(&s, "DATA").unwrap_err();
        assert!(!error.to_string().contains("private malformed"));
        assert_eq!(m.store.lock().unwrap().snapshot().unwrap(), &before);
    }
    #[test]
    fn unused_routes_retain_class_and_subsystem_until_reviewed_route_deletion() {
        let (_root, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        define(&s, "L400CRTCLS", "CLS(QGPL/ONLYCLS)").unwrap();
        let object_command = |cmd: &str, args: &str| {
            super::super::super::objects::command(&m, &s, &request(&s, cmd, args))
        };
        let created = object_command("L400CRTSBSD", "SBS(QSYS/RTGSBS)").unwrap();
        let id = created.tables[0].rows[0][2].as_ref().unwrap();
        object_command("L400ADDSBSD", &format!("SBS(QSYS/RTGSBS) OBJID({id})")).unwrap();
        let (_, class) = read::<Class>(&s, "QGPL/ONLYCLS", "*CLS").unwrap();
        define(&s,"L400CRTRTG",&format!("RTG(QGPL/ONLYRTG) SBS(QSYS/RTGSBS) SBSID({id}) SEQ(1) CMPVAL(*ANY) CLS(QGPL/ONLYCLS) CLSID({}) CLSDIGEST({}) CONFIRM(*YES)",class.id,class.digest)).unwrap();
        let remove_class = format!(
            "CLS(QGPL/ONLYCLS) OBJID({}) DIGEST({}) CONFIRM(*YES)",
            class.id, class.digest
        );
        assert!(define(&s, "L400DLTCLS", &remove_class).is_err());
        assert!(object_command("L400RMVSBSD", &format!("SBS(QSYS/RTGSBS) OBJID({id})")).is_err());
        deletion(&s, "ONLYRTG").unwrap();
        define(&s, "L400DLTCLS", &remove_class).unwrap();
        object_command("L400RMVSBSD", &format!("SBS(QSYS/RTGSBS) OBJID({id})")).unwrap();
        object_command(
            "L400DLTSBSD",
            &format!("SBS(QSYS/RTGSBS) OBJID({id}) CONFIRM(*YES)"),
        )
        .unwrap();
    }
    #[test]
    fn selected_private_route_denies_without_fallback_and_stale_nss_never_admits() {
        let (root, m, mut s) = super::super::super::tests::fixture();
        s.batch = Some(m.clone());
        setup(&s);
        create(&s, "OLD", 20, "QGPL/BASECLS").unwrap();
        for name in ["QGPL", "QGPL/OLD", "QGPL/BASECLS", "QSYS", "QSYS/QBATCHSBS"] {
            auth::set_object_authorities(
                &root.path().join(name),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        }
        let (_, d) = super::super::admission(&s, Some("QGPL/DESC")).unwrap();
        let base = d.unwrap().1;
        let snapshot = m.store.lock().unwrap().snapshot().unwrap().clone();
        let binding = &snapshot.catalog_queues["QBATCH"];
        let other = Session::create(
            root.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        // An authorized later rule works before a private earlier rule exists.
        assert!(admit(&other, &base, binding, "DATA", &snapshot).is_ok());
        // Creator still needs *CHANGE to create the immutable earlier object.
        auth::set_object_authorities(
            &root.path().join("QGPL"),
            &[("*PUBLIC".into(), L400Authority::Change)].into(),
        )
        .unwrap();
        create(&s, "PRIVATE", 1, "QGPL/BASECLS").unwrap();
        assert_eq!(
            admit(&other, &base, binding, "DATA", &snapshot)
                .unwrap_err()
                .to_string(),
            "Routing admission unavailable"
        );
        s.peer.uid = 65534;
        s.peer.gid = 65534;
        assert!(admit(&s, &base, binding, "DATA", &snapshot).is_err());
        assert_eq!(m.store.lock().unwrap().snapshot().unwrap(), &snapshot);
    }
}
