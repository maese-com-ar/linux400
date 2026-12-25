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
        let raw = request.arguments.join(" ");
        let requested_wait = crate::data_commands::QueueReceive::requested_wait(&raw)
            .map_err(|e| (e.code, e.detail))?;
        let deadline = (requested_wait > 0)
            .then(|| std::time::Instant::now() + Duration::from_secs(requested_wait as u64));
        let mut plan = None;
        loop {
            if crate::cancellation::requested() {
                return Err(("CPF9898", "Queue wait cancelled before receive".into()));
            }
            if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
                return Err(("CPF0001", "Queue wait timed out; no entry consumed".into()));
            }
            let (output, wait) = {
                let _locked =
                    catalog_read_before_effect(catalog, deadline).map_err(|error| match error {
                        CatalogReadError::Busy => {
                            ("CPF3202", "Catalog busy; queue attempt not executed".into())
                        }
                        CatalogReadError::Expired => {
                            ("CPF0001", "Queue wait timed out; no entry consumed".into())
                        }
                        CatalogReadError::Cancelled => {
                            ("CPF9898", "Queue wait cancelled before receive".into())
                        }
                        CatalogReadError::Poisoned => (
                            "CPF9898",
                            "Catalog lock unavailable; queue attempt not executed".into(),
                        ),
                    })?;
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
                        let prepared = crate::data_commands::QueueReceive::prepare(&raw)
                            .map_err(|e| (e.code, e.detail))?;
                        if prepared.wait() != requested_wait {
                            return Err((
                                "CPF9898",
                                "Queue wait budget changed; attempt not executed".into(),
                            ));
                        }
                        plan = Some(prepared);
                    }
                    if crate::cancellation::requested() {
                        return Err(("CPF9898", "Queue wait cancelled before receive".into()));
                    }
                    if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
                        return Err(("CPF0001", "Queue wait timed out; no entry consumed".into()));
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
    fn receive_during_catalog_writer(keyed: bool) {
        let (_root, mut session) = super::super::catalog_contention_tests::fixture();
        crate::context::with_context(&session.context, || {
            crate::data_commands::execute(
                "CRTDTAQ",
                if keyed {
                    "DTAQ(QGPL/CONTEND) SEQ(*KEYED) KEYLEN(1)"
                } else {
                    "DTAQ(QGPL/CONTEND)"
                },
            )
            .unwrap();
            crate::data_commands::execute(
                "SNDDTAQ",
                if keyed {
                    "DTAQ(QGPL/CONTEND) KEYHEX(01) DATAHEX(41)"
                } else {
                    "DTAQ(QGPL/CONTEND) DATAHEX(41)"
                },
            )
            .unwrap();
        });
        let catalog = std::sync::Arc::new(std::sync::RwLock::new(()));
        let writer = super::super::catalog_contention_tests::hold_writer(
            catalog.clone(),
            Duration::from_millis(30),
        );
        let raw = if keyed {
            "DTAQ(QGPL/CONTEND) KEYHEX(01) KEYORDER(EQ) RCVFMT(*HEX) MAXLEN(1) WAIT(1)"
        } else {
            "DTAQ(QGPL/CONTEND) RCVFMT(*HEX) MAXLEN(1) WAIT(1)"
        };
        let request = Request {
            version: PROTOCOL_VERSION,
            command: "RCVDTAQ".into(),
            arguments: crate::cl::tokenize(raw).unwrap(),
            structured: true,
        };
        let response = execute(&mut session, &request, &catalog, None);
        writer.join().unwrap();
        assert_eq!(response.code, "CPF0000", "{}", response.message);
        let table = &response.tables[0];
        let index = table.columns.iter().position(|c| c == "DATA_HEX").unwrap();
        assert_eq!(table.rows[0][index].as_deref(), Some("41"));
    }
    #[test]
    fn catalog_contention_fifo_positive_wait_acquires_catalog_before_one_receive() {
        receive_during_catalog_writer(false);
    }
    #[test]
    fn catalog_contention_keyed_positive_wait_acquires_catalog_before_one_receive() {
        receive_during_catalog_writer(true);
    }
    fn queued_fixture() -> (tempfile::TempDir, Session) {
        let (root, session) = super::super::catalog_contention_tests::fixture();
        crate::context::with_context(&session.context, || {
            crate::data_commands::execute("CRTDTAQ", "DTAQ(QGPL/DEADLINE)").unwrap();
            crate::data_commands::execute("SNDDTAQ", "DTAQ(QGPL/DEADLINE) DATAHEX(41)").unwrap();
        });
        (root, session)
    }
    fn receive(session: &mut Session, catalog: &std::sync::RwLock<()>, wait: i32) -> Response {
        execute(
            session,
            &Request {
                version: PROTOCOL_VERSION,
                command: "RCVDTAQ".into(),
                arguments: crate::cl::tokenize(&format!(
                    "DTAQ(QGPL/DEADLINE) RCVFMT(*HEX) MAXLEN(1) WAIT({wait})"
                ))
                .unwrap(),
                structured: true,
            },
            catalog,
            None,
        )
    }
    #[test]
    fn catalog_contention_wait_zero_and_invalid_budget_never_consume() {
        let (_root, mut session) = queued_fixture();
        let catalog = std::sync::RwLock::new(());
        {
            let _write = catalog.write().unwrap();
            assert_eq!(receive(&mut session, &catalog, 0).code, "CPF3202");
            assert_eq!(receive(&mut session, &catalog, 31).code, "CPF0006");
        }
        assert_eq!(receive(&mut session, &catalog, 0).code, "CPF0000");
        assert_eq!(receive(&mut session, &catalog, 0).code, "CPF0001");
    }
    #[test]
    fn catalog_contention_queue_budget_includes_initial_lock_wait_without_consuming() {
        let (_root, mut session) = queued_fixture();
        let catalog = std::sync::RwLock::new(());
        let start = std::time::Instant::now();
        {
            let _write = catalog.write().unwrap();
            assert_eq!(receive(&mut session, &catalog, 1).code, "CPF0001");
        }
        assert!(start.elapsed() >= Duration::from_millis(800));
        assert!(start.elapsed() < Duration::from_secs(3));
        assert_eq!(receive(&mut session, &catalog, 0).code, "CPF0000");
    }
    #[test]
    fn catalog_contention_queue_cancel_and_poison_do_not_consume_or_retry_effects() {
        let (_root, mut session) = queued_fixture();
        let catalog = std::sync::RwLock::new(());
        {
            let _write = catalog.write().unwrap();
            let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            assert_eq!(
                crate::cancellation::scope(flag, || receive(&mut session, &catalog, 1)).code,
                "CPF9898"
            );
        }
        assert!(
            std::panic::catch_unwind(|| {
                let _write = catalog.write().unwrap();
                panic!("synthetic own catalog poison");
            })
            .is_err()
        );
        assert_eq!(receive(&mut session, &catalog, 1).code, "CPF9898");
        assert_eq!(
            receive(&mut session, &std::sync::RwLock::new(()), 0).code,
            "CPF0000"
        );
    }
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
