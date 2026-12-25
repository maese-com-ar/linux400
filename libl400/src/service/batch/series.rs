//! Reviewed pending-only series operations; current queue AND subsystem *ALL.
use super::{
    super::{Response, ResultTable, Session},
    Manager, verify_binding,
};
use crate::{
    auth::L400Authority,
    scheduler::{Scheduler, recurrence::SeriesAction},
};
use std::{collections::BTreeMap, io};
pub(super) fn command(
    session: &Session,
    store: &mut Scheduler,
    cmd: &str,
    f: &BTreeMap<String, String>,
) -> io::Result<Response> {
    let required = |k: &str| {
        f.get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| io::Error::other(format!("{k} required")))
    };
    let first = required("SERIES")?.parse().map_err(io::Error::other)?;
    let reviewed = store.review_series(first)?;
    for job in &reviewed.members {
        let binding = Manager::job_binding(job)?;
        verify_binding(session, binding)?;
        Manager::authority(session, &binding.queue, "*JOBQ", L400Authority::All)?;
        Manager::authority(session, &binding.subsystem, "*SBSD", L400Authority::All)?;
    }
    let changed = if cmd == "L400CTLSER" {
        if required("CONFIRM")? != "*YES" || crate::cancellation::requested() {
            return Err(io::Error::other(
                "Series confirmation/cancellation prevents change",
            ));
        }
        let action = match required("ACTION")?.as_str() {
            "*HOLD" => SeriesAction::Hold,
            "*RELEASE" => SeriesAction::Release,
            "*CANCEL" => SeriesAction::Cancel,
            _ => return Err(io::Error::other("Invalid series ACTION")),
        };
        store.control_series(first, required("REVIEW")?, action)?
    } else {
        0
    };
    let reviewed = store.review_series(first)?;
    Ok(Response {
        tables: vec![
            ResultTable {
                columns: [
                    "SERIES",
                    "REVIEW",
                    "COUNT",
                    "PENDING",
                    "CONTROLLABLE",
                    "CHANGED",
                    "CADENCE",
                ]
                .into_iter()
                .map(str::to_string)
                .collect(),
                rows: vec![vec![
                    Some(first.to_string()),
                    Some(reviewed.token.clone()),
                    Some(reviewed.members.len().to_string()),
                    Some(reviewed.pending_count().to_string()),
                    Some(reviewed.controllable().to_string()),
                    Some(changed.to_string()),
                    reviewed.members[0]
                        .series
                        .as_ref()
                        .and_then(|s| s.cadence)
                        .map(|c| c.keyword().into()),
                ]],
            },
            ResultTable {
                columns: ["NUMBER", "ORDINAL", "STATE", "RESULT"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                rows: reviewed
                    .members
                    .iter()
                    .map(|j| {
                        vec![
                            Some(j.number.to_string()),
                            Some(j.series.as_ref().unwrap().ordinal.to_string()),
                            Some(j.state.to_string()),
                            j.result.as_ref().map(|r| format!("{r:?}")),
                        ]
                    })
                    .collect(),
            },
        ],
        ..Response::status(
            "CPF0000",
            "Pending-only series control; original admissions and full ledger retained",
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scheduler::{
            JobContext,
            calendar::{self, Fold, MissedPolicy},
        },
        service::{PROTOCOL_VERSION, PeerCredentials, Request},
    };
    fn request(cmd: &str, args: &str) -> Request {
        Request {
            version: PROTOCOL_VERSION,
            command: cmd.into(),
            arguments: crate::cl::tokenize(args).unwrap(),
            structured: true,
        }
    }
    fn admit(m: &Manager, s: &Session) -> u64 {
        m.store
            .lock()
            .unwrap()
            .submit_series(
                calendar::Admission {
                    name: "SERIES".into(),
                    queue: "QBATCH".into(),
                    command: "CALL PGM(QGPL/TRUE)".into(),
                    context: JobContext {
                        uid: s.peer.uid,
                        gid: s.peer.gid,
                        profile: s.context.identity.profile.clone(),
                        supplementary_gids: s.context.identity.group_ids.clone(),
                        current_library: "QGPL".into(),
                        library_list: vec!["QGPL".into()],
                    },
                    priority: 50,
                    policy: None,
                    host_execution_seconds: crate::scheduler::execution::DEFAULT_SECONDS,
                },
                calendar::resolve_daily_bytes(
                    "2030-01-01T00:00:00",
                    "Etc/UTC",
                    include_bytes!("../../../tests/fixtures/timezone/utc.tzif"),
                    Fold::Reject,
                    10,
                    MissedPolicy::RunOnce,
                    3,
                )
                .unwrap(),
            )
            .unwrap()
    }
    #[test]
    fn reviewed_series_requires_confirmation_current_identity_and_pinned_catalog() {
        let (r, m, mut s) = super::super::tests::fixture();
        let first = admit(&m, &s);
        let view = m
            .command(&s, &request("L400DSPSER", &format!("SERIES({first})")))
            .unwrap();
        let token = view.tables[0].rows[0][1].as_ref().unwrap();
        let args = format!("SERIES({first}) ACTION(*HOLD) REVIEW({token}) CONFIRM(*YES)");
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        for bad in [
            args.replace("*YES", "*NO"),
            args.replace("*HOLD", "*PURGE"),
            args.replace(token, "stale"),
            format!("{args} USER(ROOT)"),
        ] {
            assert!(m.command(&s, &request("L400CTLSER", &bad)).is_err());
        }
        let id = crate::object::L400_ID_ATTR;
        let path = r.path().join("QSYS/QBATCH");
        let original = xattr::get(&path, id).unwrap().unwrap();
        xattr::set(&path, id, b"replacement").unwrap();
        assert!(m.command(&s, &request("L400CTLSER", &args)).is_err());
        xattr::set(&path, id, &original).unwrap();
        let profile = s.context.identity.profile.clone();
        s.context.identity.profile = "STALE".into();
        assert!(m.command(&s, &request("L400CTLSER", &args)).is_err());
        s.context.identity.profile = profile;
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
        m.command(&s, &request("L400CTLSER", &args)).unwrap();
        assert!(
            m.command(
                &s,
                &request("L400CTLSER", &args.replace("*HOLD", "*CANCEL"))
            )
            .is_err()
        );
    }
    #[test]
    fn private_series_view_and_control_deny_use_only_foreign_operator() {
        let (r, m, s) = super::super::tests::fixture();
        let first = admit(&m, &s);
        for path in ["QSYS", "QSYS/QBATCH", "QSYS/QBATCHSBS"] {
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
        let token = m.store.lock().unwrap().review_series(first).unwrap().token;
        let before = std::fs::read(r.path().join(".scheduler/state.json")).unwrap();
        assert!(
            m.command(&other, &request("L400DSPSER", &format!("SERIES({first})")))
                .is_err()
        );
        assert!(
            m.command(
                &other,
                &request(
                    "L400CTLSER",
                    &format!("SERIES({first}) ACTION(*CANCEL) REVIEW({token}) CONFIRM(*YES)")
                )
            )
            .is_err()
        );
        assert_eq!(
            std::fs::read(r.path().join(".scheduler/state.json")).unwrap(),
            before
        );
    }
}
