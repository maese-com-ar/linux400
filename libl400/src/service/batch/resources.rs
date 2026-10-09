//! Current operator authority, exact pinned target and logical class-AS budgets.
use super::{
    super::{Response, ResultTable, Session},
    Manager, catalog_identity, verify_binding,
};
use crate::{
    auth::L400Authority,
    object,
    scheduler::{
        Scheduler,
        resources::{self, Budget, Scope},
    },
};
use std::{collections::BTreeMap, io};
fn invalid(s: impl ToString) -> io::Error {
    io::Error::other(s.to_string())
}
pub(super) fn command(
    session: &Session,
    store: &mut Scheduler,
    cmd: &str,
    f: &BTreeMap<String, String>,
) -> io::Result<Response> {
    let required = |k: &str| {
        f.get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let scope = match required("SCOPE")?.as_str() {
        "*JOBQ" => Scope::Queue,
        "*SBS" => Scope::Subsystem,
        _ => return Err(invalid("Budget scope requires *JOBQ or *SBS")),
    };
    let spec = required("OBJ")?;
    let name = spec
        .strip_prefix("QSYS/")
        .ok_or_else(|| invalid("Explicit QSYS budget object required"))?;
    object::validate_object_name(name).map_err(invalid)?;
    let kind = if scope == Scope::Queue {
        "*JOBQ"
    } else {
        "*SBSD"
    };
    Manager::authority(session, name, kind, L400Authority::All)?;
    let id = catalog_identity(&session.context.root, name, kind)?;
    if &id != required("OBJID")? {
        return Err(invalid("Reviewed resource target identity changed"));
    }
    let snapshot = store.snapshot()?;
    if scope == Scope::Queue {
        verify_binding(
            session,
            snapshot
                .catalog_queues
                .get(name)
                .ok_or_else(|| invalid("Budget queue not pinned"))?,
        )?;
    } else if snapshot.catalog_subsystems.get(name) != Some(&id) {
        return Err(invalid("Budget subsystem not pinned by current identity"));
    }
    if cmd == "L400CHGBUD" {
        if required("CONFIRM")? != "*YES" || crate::cancellation::requested() {
            return Err(invalid("Budget confirmation/cancellation prevents change"));
        }
        let value = required("ASMB")?;
        let limit = if value == "*NONE" {
            None
        } else {
            Some(Budget {
                declared_as_mb: value.parse().map_err(invalid)?,
            })
        };
        store.set_resource_budget(scope, name, limit)?;
    }
    let snapshot = store.snapshot()?;
    let usage = resources::usage(snapshot, scope, name)?;
    let limit = resources::budget(snapshot, scope, name).map(|b| b.declared_as_mb.to_string());
    Ok(Response {
        tables: vec![ResultTable {
            columns: [
                "SCOPE",
                "OBJ",
                "OBJID",
                "ASMB",
                "RESERVED_ASMB",
                "UNCLASSIFIED",
                "KIND",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rows: vec![vec![
                Some(required("SCOPE")?.clone()),
                Some(spec.clone()),
                Some(id),
                limit,
                Some(usage.declared_as_mb.to_string()),
                Some(usage.unclassified.to_string()),
                Some("DECLARED_CLASS_AS_ONLY".into()),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            "Declared class AS reservations; not RSS, CPU quota or kernel enforcement",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::{PROTOCOL_VERSION, PeerCredentials, Request};
    fn request(cmd: &str, args: &str) -> Request {
        Request {
            version: PROTOCOL_VERSION,
            command: cmd.into(),
            arguments: crate::cl::tokenize(args).unwrap(),
            structured: true,
        }
    }
    #[test]
    fn reviewed_budget_change_and_private_inspection_require_current_operator_authority() {
        let (r, m, s) = super::super::tests::fixture();
        let id = m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"]
            .queue_id
            .clone();
        let source = format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id}) ASMB(64) CONFIRM(*YES)");
        let result = m.command(&s, &request("L400CHGBUD", &source)).unwrap();
        assert_eq!(result.tables[0].rows[0][3].as_deref(), Some("64"));
        for path in ["QSYS", "QSYS/QBATCH"] {
            crate::auth::set_object_authorities(
                &r.path().join(path),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        }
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
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        assert!(
            m.command(
                &other,
                &request(
                    "L400DSPBUD",
                    &format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id})")
                )
            )
            .is_err()
        );
        assert!(m.command(&other, &request("L400CHGBUD", &source)).is_err());
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
    #[test]
    fn stale_review_replaced_catalog_and_stale_nss_deny_without_budget_mutation() {
        let (r, m, mut s) = super::super::tests::fixture();
        let id = m.store.lock().unwrap().snapshot().unwrap().catalog_queues["QBATCH"]
            .queue_id
            .clone();
        let source = format!("SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID({id}) ASMB(64) CONFIRM(*YES)");
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        for bad in [
            source.replace(&id, "stale"),
            source.replace("*YES", "*NO"),
            format!("{source} USER(ROOT)"),
        ] {
            assert!(m.command(&s, &request("L400CHGBUD", &bad)).is_err());
        }
        xattr::set(
            r.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            b"replacement",
        )
        .unwrap();
        assert!(
            m.command(
                &s,
                &request("L400CHGBUD", &source.replace(&id, "replacement"))
            )
            .is_err()
        );
        xattr::set(
            r.path().join("QSYS/QBATCH"),
            crate::object::L400_ID_ATTR,
            id.as_bytes(),
        )
        .unwrap();
        s.context.identity.profile = "FAKE".into();
        assert!(m.command(&s, &request("L400CHGBUD", &source)).is_err());
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}
