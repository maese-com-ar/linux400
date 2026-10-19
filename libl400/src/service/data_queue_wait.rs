//! Cooperative FIFO/keyed wait: reauthorize and release catalog between empty polls.
use super::*;

fn checked_identity(
    expected: &crate::auth::L400Identity,
    fresh: crate::auth::L400Identity,
) -> io::Result<crate::auth::L400Identity> {
    if fresh.uid != expected.uid || fresh.profile != expected.profile || fresh.profile.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Identity changed while receiving",
        ));
    }
    Ok(fresh)
}

pub(super) fn handles(request: &Request) -> bool {
    request.command.trim().eq_ignore_ascii_case("RCVDTAQ")
        && crate::cl::parse_fields(&request.arguments.join(" "))
            .ok()
            .is_some_and(|fields| {
                fields.contains_key("RCVFMT")
                    || fields.contains_key("MAXLEN")
                    || fields.contains_key("KEYHEX")
            })
}

pub(super) fn execute(
    session: &mut Session,
    request: &Request,
    catalog: &std::sync::RwLock<()>,
    kernel: Option<&KernelGuard>,
) -> Response {
    let result = crate::context::with_context(&session.context, || {
        let mut plan = None;
        let mut deadline = None;
        loop {
            if crate::cancellation::requested() {
                return Err(("CPF9898", "Queue wait cancelled before receive".into()));
            }
            if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
                return Err(("CPF0001", "Queue wait timed out; no entry consumed".into()));
            }
            let (output, wait) = {
                let _locked = catalog
                    .try_read()
                    .map_err(|_| ("CPF3202", "Catalog busy; queue attempt not executed".into()))?;
                if let Some(guard) = kernel {
                    guard.check().map_err(|e| ("CPF9898", e.to_string()))?;
                }
                if filesystem::pending(&session.context.root).unwrap_or(true) {
                    return Err((
                        "CPF9898",
                        "Catalog recovery required before queue attempt".into(),
                    ));
                }
                let fresh = crate::identity::account_identity(session.peer.uid, session.peer.gid)
                    .map_err(|e| ("CPF2204", e.to_string()))?;
                let mut context = session.context.clone();
                context.identity = checked_identity(&session.context.identity, fresh)
                    .map_err(|e| ("CPF2204", e.to_string()))?;
                crate::context::with_context(&context, || {
                    if plan.is_none() {
                        let prepared = crate::data_commands::QueueReceive::prepare(
                            &request.arguments.join(" "),
                        )
                        .map_err(|e| (e.code, e.detail))?;
                        deadline = Some(
                            std::time::Instant::now() + Duration::from_secs(prepared.wait() as u64),
                        );
                        plan = Some(prepared);
                    }
                    let current = plan.as_ref().unwrap();
                    current
                        .poll()
                        .map(|output| (output, current.wait()))
                        .map_err(|e| (e.code, e.detail))
                })
            }?; // No queue/catalog guard is retained during sleep.
            if let Some(output) = output {
                return Ok(output);
            }
            if wait == 0 {
                return Err(("CPF0001", "Queue Empty".into()));
            }
            let remaining = deadline
                .unwrap()
                .saturating_duration_since(std::time::Instant::now());
            std::thread::sleep(Duration::from_millis(10).min(remaining));
        }
    });
    let response = Response {
        session: Some(session.info()),
        ..match result {
            Ok(output) => Response {
                tables: output.tables,
                ..Response::status("CPF0000", output.message)
            },
            Err((code, detail)) => Response::status(code, detail),
        }
    };
    if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > MAX_FRAME) {
        Response {
            session: Some(session.info()),
            ..Response::status(
                "CPF9898",
                "Queue result exceeds frame limit; inspect effects before another receive",
            )
        }
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_groups_replace_observations_but_uid_and_profile_cannot_change() {
        let old = crate::auth::L400Identity {
            uid: 42,
            profile: "ALICE".into(),
            owner: "ALICE".into(),
            groups: vec!["OLD".into()],
            group_ids: vec![7],
        };
        let mut fresh = old.clone();
        fresh.groups = vec!["CURRENT".into()];
        fresh.group_ids = vec![8];
        assert_eq!(
            checked_identity(&old, fresh.clone()).unwrap().group_ids,
            vec![8]
        );
        fresh.uid = 43;
        assert!(checked_identity(&old, fresh.clone()).is_err());
        fresh.uid = 42;
        fresh.profile = "OTHER".into();
        assert!(checked_identity(&old, fresh.clone()).is_err());
        fresh.profile.clear();
        assert!(checked_identity(&old, fresh).is_err());
    }
}
