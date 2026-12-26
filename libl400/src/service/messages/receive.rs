//! Queue reception; explicit terminal consumption uses the approved attended receipt.
use super::*;
impl Manager {
    pub(super) fn receive(
        &self,
        session: &Session,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
    ) -> io::Result<Response> {
        self.receive_with(session, raw, catalog, kernel, || {})
    }
    fn receive_with(
        &self,
        session: &Session,
        raw: &str,
        catalog: &RwLock<()>,
        kernel: Option<&KernelGuard>,
        ready: impl FnOnce(),
    ) -> io::Result<Response> {
        let mut ready = Some(ready);
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields.keys().any(|k| {
            ![
                "MSGQ", "MSGKEY", "RMV", "WAIT", "KEY", "MSGTYPE", "ATTENDED", "SEV",
            ]
            .contains(&k.as_str())
        }) {
            return Err(invalid("Unsupported RCVMSG parameter"));
        }
        let consume = match fields.get("RMV").map_or("*NO", String::as_str) {
            "*NO" => false,
            "*YES" => true,
            _ => {
                return Err(invalid(
                    "RMV supports *NO or explicit *YES with MSGKEY and KEY",
                ));
            }
        };
        if !consume && fields.contains_key("KEY") {
            return Err(invalid(
                "KEY is valid only for explicit consuming reception",
            ));
        }
        let selection = crate::messaging::Selection::parse(
            fields.get("MSGTYPE").map_or("*ALL", String::as_str),
            fields.get("ATTENDED").map_or("*ALL", String::as_str),
            fields.get("SEV").map_or("0", String::as_str),
        )?;
        if consume && !selection.is_unfiltered() {
            return Err(invalid(
                "Filtered selection is non-consuming; explicit confirmation cannot change its receipt selector",
            ));
        }
        let spec = required(&fields, "MSGQ")?;
        let selector = fields.get("MSGKEY").map_or("*FIRST", String::as_str);
        let number = if selector == "*FIRST" {
            None
        } else {
            Some(selector.parse::<u64>().map_err(invalid)?)
        };
        if number == Some(0) {
            return Err(invalid("Positive durable MSGKEY or *FIRST required"));
        }
        if consume && number.is_none() {
            return Err(invalid(
                "Consuming reception requires an explicit durable MSGKEY; no cursor/automatic selection",
            ));
        }
        let decision = if consume {
            Some(required(&fields, "KEY")?)
        } else {
            None
        };
        let wait = fields
            .get("WAIT")
            .map(|v| v.parse::<u64>().map_err(invalid))
            .transpose()?
            .unwrap_or(0);
        if wait > 30 {
            return Err(invalid("WAIT must be 0..30 seconds"));
        }
        let end = Instant::now() + Duration::from_secs(wait);
        let mut expected = None;
        loop {
            if crate::cancellation::requested() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Message reception cancelled; history unchanged",
                ));
            }
            {
                let _catalog = match catalog.try_read() {
                    Ok(g) => g,
                    Err(std::sync::TryLockError::WouldBlock)
                        if wait > 0 && Instant::now() < end =>
                    {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(_) => return Err(invalid("Catalog is in use; retry reception")),
                };
                if let Some(k) = kernel {
                    k.check()?;
                }
                if super::super::filesystem::pending(&session.context.root)? {
                    return Err(invalid("Catalog recovery required"));
                }
                let (path, id, actor, identity) =
                    Self::authorize(session, spec, Operation::Read, expected.as_deref())?;
                if consume
                    && !super::super::authority::permits(&path, &identity, Operation::RemoveMessage)
                        .map_err(invalid)?
                {
                    return Err(denied());
                }
                expected = Some(id.clone());
                let mut store = self.store()?;
                if let Some(n) = number
                    && let Some(retired) = store.retired(n)?
                {
                    if retired.queue_id != id {
                        return Err(denied());
                    }
                    if consume {
                        if !retired.acknowledges(&actor, decision.unwrap())? {
                            return Err(invalid(
                                "Removed receipt decision conflicts with original confirmation",
                            ));
                        }
                        return Ok(received_row(
                            retired.number,
                            "REMOVED",
                            retired.kind,
                            &retired.sender,
                            ("", ""),
                            true,
                            "REMOVED",
                        ));
                    }
                    return Err(invalid(
                        "Message history was administratively removed; reception cannot recreate it",
                    ));
                }
                let message = store
                    .queue(&id)?
                    .into_iter()
                    .filter(|m| selection.matches(m))
                    .find(|m| number.is_none_or(|n| m.number == n))
                    .cloned();
                if let Some(mut m) = message {
                    let replay = m.acknowledgement.is_some();
                    if consume {
                        m = store.acknowledge(&id, m.number, actor, decision.unwrap())?;
                    }
                    return Ok(received_row(
                        m.number,
                        m.state(),
                        m.kind,
                        &m.sender,
                        (&m.text, m.reply.as_ref().map_or("", |r| r.text.as_str())),
                        m.acknowledgement.is_some(),
                        if consume {
                            if replay { "REPLAY" } else { "ATTENDED" }
                        } else {
                            "RECEIVED"
                        },
                    ));
                }
            }
            if let Some(ready) = ready.take() {
                ready();
            }
            if Instant::now() >= end {
                let state = if wait == 0 { "EMPTY" } else { "TIMEOUT" };
                return Ok(table(
                    &[
                        "NUMBER",
                        "STATE",
                        "TYPE",
                        "FROM_UID",
                        "FROM_PROFILE",
                        "FROM_JOB",
                        "TEXT",
                        "REPLY",
                        "ATTENDED",
                        "DELIVERY",
                    ],
                    vec![vec![
                        String::new(),
                        state.into(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        "NO".into(),
                        state.into(),
                    ]],
                ));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn received_row(
    number: u64,
    state: &str,
    kind: Kind,
    sender: &crate::messaging::Actor,
    body: (&str, &str),
    attended: bool,
    delivery: &str,
) -> Response {
    table(
        &[
            "NUMBER",
            "STATE",
            "TYPE",
            "FROM_UID",
            "FROM_PROFILE",
            "FROM_JOB",
            "TEXT",
            "REPLY",
            "ATTENDED",
            "DELIVERY",
        ],
        vec![vec![
            number.to_string(),
            state.into(),
            match kind {
                Kind::Inquiry => "*INQ",
                Kind::Informational => "*INFO",
                Kind::Diagnostic => "*DIAG",
            }
            .into(),
            sender.uid.to_string(),
            sender.profile.clone(),
            sender.job.clone(),
            body.0.into(),
            body.1.into(),
            if attended { "YES" } else { "NO" }.into(),
            delivery.into(),
        ]],
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{fixture, send};
    use super::*;
    #[test]
    fn severity_selection_is_read_only_and_shared_by_display_and_reception() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::severity_selection_is_read_only_and_shared_by_display_and_reception",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let mut ids = vec![];
        for (key, kind, severity) in [
            ("low", "*INFO", 0),
            ("edge", "*DIAG", 40),
            ("high", "*INFO", 99),
            ("ask", "*INQ", 70),
        ] {
            let response = manager.execute(&sender, "SNDPGMMSG", &format!("TOMSGQ(QSYS/FIXTURE) MSGTYPE({kind}) SEV({severity}) KEY({key}) MSG('selection body')"), &catalog, None).unwrap();
            ids.push(response.tables[0].rows[0][0].clone().unwrap());
        }
        manager
            .execute(
                &operator,
                "L400ACKMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({}) KEY(attended)", ids[1]),
                &catalog,
                None,
            )
            .unwrap();
        let state = root.path().join(".messages/state.json");
        let before = std::fs::read(&state).unwrap();
        for (filter, expected) in [
            ("SEV(40)", vec![1, 2, 3]),
            ("SEV(99) MSGTYPE(*INFO)", vec![2]),
            ("ATTENDED(*YES) SEV(40)", vec![1]),
            ("ATTENDED(*NO) SEV(40)", vec![2, 3]),
            ("MSGTYPE(*INQ) SEV(71)", vec![]),
        ] {
            let query = format!("MSGQ(QSYS/FIXTURE) {filter}");
            let display = manager
                .execute(&operator, "DSPMSG", &query, &catalog, None)
                .unwrap();
            assert_eq!(
                display.tables[0]
                    .rows
                    .iter()
                    .map(|row| row[0].clone().unwrap())
                    .collect::<Vec<_>>(),
                expected.iter().map(|i| ids[*i].clone()).collect::<Vec<_>>()
            );
            let received = manager
                .execute(&operator, "RCVMSG", &query, &catalog, None)
                .unwrap();
            assert_eq!(received.tables[0].columns.len(), 10);
            assert_eq!(
                received.tables[0].rows[0][0].as_deref(),
                expected.first().map(|i| ids[*i].as_str()).or(Some(""))
            );
        }
        assert!(
            manager
                .execute(
                    &operator,
                    "DSPMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({}) SEV(1)", ids[0]),
                    &catalog,
                    None
                )
                .is_err()
        );
        for bad in [
            "SEV(+1)",
            "SEV(100)",
            "SEV(1.0)",
            "MSGTYPE(*ESCAPE)",
            "ATTENDED(*UNKNOWN)",
        ] {
            for command in ["DSPMSG", "RCVMSG"] {
                assert!(
                    manager
                        .execute(
                            &operator,
                            command,
                            &format!("MSGQ(QSYS/FIXTURE) {bad}"),
                            &catalog,
                            None
                        )
                        .is_err()
                );
            }
        }
        assert_eq!(std::fs::read(state).unwrap(), before);
    }
    #[test]
    fn severity_wait_skips_low_arrival_and_filtered_consumption_cannot_mutate_retired_receipt() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::severity_wait_skips_low_arrival_and_filtered_consumption_cannot_mutate_retired_receipt",
        ) {
            return;
        }
        let (root, path, manager, sender, operator, catalog) = fixture();
        terminal(&manager, &sender, &catalog, "low-existing");
        let mut high = None;
        let got = manager.receive_with(&operator,"MSGQ(QSYS/FIXTURE) MSGTYPE(*DIAG) SEV(90) WAIT(1)",&catalog,None,|| {
            manager.execute(&sender,"SNDPGMMSG","TOMSGQ(QSYS/FIXTURE) MSGTYPE(*DIAG) KEY(low-arrival) MSG(low) SEV(89)",&catalog,None).unwrap();
            high = Some(manager.execute(&sender,"SNDPGMMSG","TOMSGQ(QSYS/FIXTURE) MSGTYPE(*DIAG) KEY(high-arrival) MSG(high) SEV(90)",&catalog,None).unwrap().tables[0].rows[0][0].clone().unwrap());
        }).unwrap();
        assert_eq!(got.tables[0].rows[0][0].as_deref(), high.as_deref());
        let high = high.unwrap();
        let consume = format!("MSGQ(QSYS/FIXTURE) MSGKEY({high}) RMV(*YES) KEY(exact-receipt)");
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &format!("{consume} SEV(90)"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            std::fs::read(root.path().join(".messages/state.json")).unwrap(),
            before
        );
        manager
            .execute(
                &operator,
                "RCVMSG",
                &format!("{consume} SEV(0)"),
                &catalog,
                None,
            )
            .unwrap();
        crate::context::with_context(&sender.context, || {
            super::super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                crate::auth_granular::Grant::legacy(L400Authority::All),
            )
        })
        .unwrap();
        manager
            .execute(
                &operator,
                "L400DLTMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({high}) KEY(remove-history)"),
                &catalog,
                None,
            )
            .unwrap();
        let retired = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &format!("{consume} SEV(90)"),
                    &catalog,
                    None
                )
                .is_err()
        );
        let replay = manager
            .execute(&operator, "RCVMSG", &consume, &catalog, None)
            .unwrap();
        assert_eq!(replay.tables[0].rows[0][9].as_deref(), Some("REMOVED"));
        assert_eq!(
            std::fs::read(root.path().join(".messages/state.json")).unwrap(),
            retired
        );
    }
    fn terminal(manager: &Manager, sender: &Session, catalog: &RwLock<()>, key: &str) -> u64 {
        manager
            .execute(
                sender,
                "SNDPGMMSG",
                &format!(
                    "TOMSGQ(QSYS/FIXTURE) MSGTYPE(*INFO) KEY({key}) MSG('preserved terminal body')"
                ),
                catalog,
                None,
            )
            .unwrap()
            .tables[0]
            .rows[0][0]
            .as_ref()
            .unwrap()
            .parse()
            .unwrap()
    }
    #[test]
    fn filtered_oldest_reception_preserves_history_and_has_no_implicit_cursor() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::filtered_oldest_reception_preserves_history_and_has_no_implicit_cursor",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let inquiry = send(&manager, &sender, &catalog);
        let info = terminal(&manager, &sender, &catalog, "filtered-one");
        let read = |raw: &str| {
            manager
                .execute(&operator, "RCVMSG", raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows[0]
                .clone()
        };
        assert_eq!(
            read("MSGQ(QSYS/FIXTURE)")[0].as_deref(),
            Some(inquiry.to_string().as_str())
        );
        assert_eq!(
            read("MSGQ(QSYS/FIXTURE) MSGTYPE(*INFO) ATTENDED(*NO)")[0].as_deref(),
            Some(info.to_string().as_str())
        );
        manager
            .execute(
                &operator,
                "L400ACKMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({info}) KEY(attended)"),
                &catalog,
                None,
            )
            .unwrap();
        let newer = terminal(&manager, &sender, &catalog, "filtered-two");
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        assert_eq!(
            read("MSGQ(QSYS/FIXTURE) MSGTYPE(*INFO) ATTENDED(*NO)")[0].as_deref(),
            Some(newer.to_string().as_str())
        );
        let attended = read("MSGQ(QSYS/FIXTURE) MSGTYPE(*INFO) ATTENDED(*YES)");
        assert_eq!(attended[0].as_deref(), Some(info.to_string().as_str()));
        assert_eq!(attended[8].as_deref(), Some("YES"));
        assert_eq!(
            read(&format!(
                "MSGQ(QSYS/FIXTURE) MSGKEY({inquiry}) MSGTYPE(*INFO)"
            ))[1]
                .as_deref(),
            Some("EMPTY")
        );
        assert_eq!(
            read("MSGQ(QSYS/FIXTURE)")[0].as_deref(),
            Some(inquiry.to_string().as_str())
        );
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
    }
    #[test]
    fn filtered_wait_skips_existing_unmatched_message_and_releases_locks_for_arrival() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::filtered_wait_skips_existing_unmatched_message_and_releases_locks_for_arrival",
        ) {
            return;
        }
        let (_root, _, manager, sender, operator, catalog) = fixture();
        let inquiry = send(&manager, &sender, &catalog);
        let mut diagnostic = None;
        let received=manager.receive_with(&operator,"MSGQ(QSYS/FIXTURE) MSGTYPE(*DIAG) ATTENDED(*NO) WAIT(1)",&catalog,None,||{
            diagnostic=Some(manager.execute(&sender,"SNDPGMMSG","TOMSGQ(QSYS/FIXTURE) MSGTYPE(*DIAG) KEY(filtered-arrival) MSG('diagnostic arrival')",&catalog,None).unwrap().tables[0].rows[0][0].clone());
        }).unwrap();
        assert_eq!(received.tables[0].rows[0][0], diagnostic.unwrap());
        assert_eq!(received.tables[0].rows[0][2].as_deref(), Some("*DIAG"));
        assert_eq!(
            manager
                .execute(
                    &operator,
                    "DSPMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({inquiry})"),
                    &catalog,
                    None
                )
                .unwrap()
                .tables[0]
                .rows[0][7]
                .as_deref(),
            Some("NO")
        );
    }
    #[test]
    fn invalid_or_consuming_filters_never_confirm_or_reveal_another_selection() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::invalid_or_consuming_filters_never_confirm_or_reveal_another_selection",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let info = terminal(&manager, &sender, &catalog, "filter-validation");
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        for suffix in [
            "MSGTYPE(*ESCAPE)",
            "ATTENDED(*UNKNOWN)",
            &format!("MSGKEY({info}) RMV(*YES) KEY(confirm) MSGTYPE(*INFO)"),
            &format!("MSGKEY({info}) RMV(*YES) KEY(confirm) ATTENDED(*NO)"),
        ] {
            assert!(
                manager
                    .execute(
                        &operator,
                        "RCVMSG",
                        &format!("MSGQ(QSYS/FIXTURE) {suffix}"),
                        &catalog,
                        None
                    )
                    .is_err()
            );
        }
        assert!(
            manager
                .execute(
                    &sender,
                    "RCVMSG",
                    "MSGQ(QSYS/FIXTURE) MSGTYPE(*INFO) ATTENDED(*NO)",
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
    }
    #[test]
    fn explicit_consumption_preserves_history_and_replays_same_receipt_after_reopen() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::explicit_consumption_preserves_history_and_replays_same_receipt_after_reopen",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let n = terminal(&manager, &sender, &catalog, "consume-one");
        let raw = format!("MSGQ(QSYS/FIXTURE) MSGKEY({n}) RMV(*YES) KEY(receipt)");
        let delivered = manager
            .execute(&operator, "RCVMSG", &raw, &catalog, None)
            .unwrap();
        assert_eq!(
            delivered.tables[0].rows[0][6].as_deref(),
            Some("preserved terminal body")
        );
        assert_eq!(delivered.tables[0].rows[0][8].as_deref(), Some("YES"));
        assert_eq!(delivered.tables[0].rows[0][9].as_deref(), Some("ATTENDED"));
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &raw.replace("receipt", "conflict"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert!(
            manager
                .execute(&sender, "RCVMSG", &raw, &catalog, None)
                .is_err()
        );
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    "MSGQ(QSYS/FIXTURE) RMV(*YES) KEY(unknown-selector)",
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        let other_session = Session::create(root.path(), operator.peer, None).unwrap();
        assert_eq!(
            manager
                .execute(&other_session, "RCVMSG", &raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows[0][9]
                .as_deref(),
            Some("REPLAY")
        );
        let history = manager
            .execute(
                &operator,
                "RCVMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n})"),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(history.tables[0].rows[0][6], delivered.tables[0].rows[0][6]);
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
    }
    #[test]
    fn competing_consumers_cannot_confirm_distinct_receipts_for_one_message() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::competing_consumers_cannot_confirm_distinct_receipts_for_one_message",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let n = terminal(&manager, &sender, &catalog, "race");
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let results = std::thread::scope(|scope| {
            let mut workers = vec![];
            for key in ["one", "two"] {
                let reader = Session::create(root.path(), operator.peer, None).unwrap();
                let manager = manager.clone();
                let catalog = catalog.clone();
                let barrier = barrier.clone();
                workers.push(scope.spawn(move || {
                    barrier.wait();
                    manager.execute(
                        &reader,
                        "RCVMSG",
                        &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n}) RMV(*YES) KEY({key})"),
                        &catalog,
                        None,
                    )
                }));
            }
            workers
                .into_iter()
                .map(|w| w.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(
            manager
                .execute(
                    &operator,
                    "DSPMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n})"),
                    &catalog,
                    None
                )
                .unwrap()
                .tables[0]
                .rows[0][7]
                .as_deref(),
            Some("YES")
        );
    }
    #[test]
    fn consuming_receive_requires_read_and_remove_and_pending_inquiry_reply() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::consuming_receive_requires_read_and_remove_and_pending_inquiry_reply",
        ) {
            return;
        }
        let (root, path, manager, sender, operator, catalog) = fixture();
        let n = send(&manager, &sender, &catalog);
        let raw = format!("MSGQ(QSYS/FIXTURE) MSGKEY({n}) RMV(*YES) KEY(receipt)");
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        assert!(
            manager
                .execute(&operator, "RCVMSG", &raw, &catalog, None)
                .is_err()
        );
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
        manager
            .execute(
                &operator,
                "SNDRPY",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n}) KEY(reply) RPY(yes)"),
                &catalog,
                None,
            )
            .unwrap();
        crate::context::with_context(&sender.context, || {
            super::super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                crate::auth_granular::Grant::legacy(L400Authority::Use),
            )
        })
        .unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n})"),
                    &catalog,
                    None
                )
                .is_ok()
        );
        assert!(
            manager
                .execute(&operator, "RCVMSG", &raw, &catalog, None)
                .is_err()
        );
        crate::context::with_context(&sender.context, || {
            super::super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                crate::auth_granular::Grant::legacy(L400Authority::All),
            )
        })
        .unwrap();
        assert_eq!(
            manager
                .execute(&operator, "RCVMSG", &raw, &catalog, None)
                .unwrap()
                .tables[0]
                .rows[0][9]
                .as_deref(),
            Some("ATTENDED")
        );
        manager
            .execute(
                &operator,
                "L400DLTMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({n}) KEY(remove)"),
                &catalog,
                None,
            )
            .unwrap();
        let removed = manager
            .execute(&operator, "RCVMSG", &raw, &catalog, None)
            .unwrap();
        assert_eq!(removed.tables[0].rows[0][9].as_deref(), Some("REMOVED"));
        assert_eq!(removed.tables[0].rows[0][6].as_deref(), Some(""));
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &raw.replace("receipt", "conflict"),
                    &catalog,
                    None
                )
                .is_err()
        );
    }
    #[test]
    fn reception_is_repeatable_and_never_confirms_replies_or_consumes() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::reception_is_repeatable_and_never_confirms_replies_or_consumes",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        let snapshot = root.path().join(".messages/state.json");
        let before = std::fs::read(&snapshot).unwrap();
        let raw = format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) RMV(*NO) WAIT(1)");
        let a = manager
            .execute(&operator, "RCVMSG", &raw, &catalog, None)
            .unwrap();
        let b = manager
            .execute(&operator, "RCVMSG", &raw, &catalog, None)
            .unwrap();
        assert_eq!(a.tables[0].rows, b.tables[0].rows);
        assert_eq!(a.tables[0].rows[0][1].as_deref(), Some("PENDING"));
        assert_eq!(a.tables[0].rows[0][2].as_deref(), Some("*INQ"));
        assert_eq!(a.tables[0].rows[0][8].as_deref(), Some("NO"));
        assert_eq!(a.tables[0].rows[0][9].as_deref(), Some("RECEIVED"));
        assert_eq!(before, std::fs::read(&snapshot).unwrap());
        assert!(
            manager
                .execute(&sender, "RCVMSG", &raw, &catalog, None)
                .is_err()
        );
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &raw.replace("*NO", "*YES"),
                    &catalog,
                    None
                )
                .is_err()
        );
        assert_eq!(before, std::fs::read(snapshot).unwrap());
    }
    #[test]
    fn empty_and_timed_receives_distinguish_arrival_from_operator_reply() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::empty_and_timed_receives_distinguish_arrival_from_operator_reply",
        ) {
            return;
        }
        let (root, _, manager, sender, operator, catalog) = fixture();
        let empty = manager
            .execute(&operator, "RCVMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
            .unwrap();
        assert_eq!(empty.tables[0].rows[0][1].as_deref(), Some("EMPTY"));
        let receiver = manager.clone();
        let reader = catalog.clone();
        std::thread::scope(|scope| {
            let (ready_tx, ready_rx) = std::sync::mpsc::channel();
            let reader_session = Session::create(root.path(), operator.peer, None).unwrap();
            let thread = scope.spawn(move || {
                receiver.receive_with(
                    &reader_session,
                    "MSGQ(QSYS/FIXTURE) WAIT(2)",
                    &reader,
                    None,
                    || ready_tx.send(()).unwrap(),
                )
            });
            ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
            assert!(!thread.is_finished());
            let number = send(&manager, &sender, &catalog);
            let received = thread.join().unwrap().unwrap();
            assert_eq!(received.tables[0].rows[0][0], Some(number.to_string()));
            assert_eq!(received.tables[0].rows[0][1].as_deref(), Some("PENDING"));
        });
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        let timed = manager
            .execute(
                &operator,
                "RCVMSG",
                "MSGQ(QSYS/FIXTURE) MSGKEY(999) WAIT(1)",
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(timed.tables[0].rows[0][1].as_deref(), Some("TIMEOUT"));
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
        for raw in [
            "MSGQ(QSYS/FIXTURE) WAIT(31)",
            "MSGQ(QSYS/FIXTURE) MSGKEY(0)",
            "MSGQ(QSYS/FIXTURE) WAIT(0) WAIT(1)",
            "MSGQ(QSYS/FIXTURE) MSGKEY(*LAST)",
        ] {
            assert!(
                manager
                    .execute(&operator, "RCVMSG", raw, &catalog, None)
                    .is_err()
            );
        }
    }
    #[test]
    fn wait_reauthorizes_and_rejects_replaced_queue_or_revoked_reader() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::wait_reauthorizes_and_rejects_replaced_queue_or_revoked_reader",
        ) {
            return;
        }
        for replace in [false, true] {
            let (_root, path, manager, sender, operator, catalog) = fixture();
            std::thread::scope(|scope| {
                let (ready_tx, ready_rx) = std::sync::mpsc::channel();
                let reader_session =
                    Session::create(&operator.context.root, operator.peer, None).unwrap();
                let receiver = manager.clone();
                let reader = catalog.clone();
                let thread = scope.spawn(move || {
                    receiver.receive_with(
                        &reader_session,
                        "MSGQ(QSYS/FIXTURE) WAIT(2)",
                        &reader,
                        None,
                        || ready_tx.send(()).unwrap(),
                    )
                });
                ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
                assert!(!thread.is_finished());
                let _guard = catalog.write().unwrap();
                if replace {
                    xattr::set(&path, object::L400_ID_ATTR, b"replacement-queue").unwrap();
                } else {
                    crate::context::with_context(&sender.context, || {
                        super::super::super::authority::fixture_grant(
                            &sender.context.root,
                            &path,
                            operator.peer.uid,
                            &operator.context.identity.profile,
                            crate::auth_granular::Grant::legacy(L400Authority::Exclude),
                        )
                    })
                    .unwrap();
                }
                drop(_guard);
                assert!(thread.join().unwrap().is_err());
            });
        }
    }
    #[test]
    fn cancellation_and_retired_history_never_create_receipt_or_reappear() {
        if crate::isolated_process_test(
            "service::messages::receive::tests::cancellation_and_retired_history_never_create_receipt_or_reappear",
        ) {
            return;
        }
        let (root, path, manager, sender, operator, catalog) = fixture();
        let number = send(&manager, &sender, &catalog);
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        std::thread::scope(|scope| {
            let (ready_tx, ready_rx) = std::sync::mpsc::channel();
            let reader_session = Session::create(root.path(), operator.peer, None).unwrap();
            let receiver = manager.clone();
            let reader = catalog.clone();
            let reader_stop = stop.clone();
            let thread = scope.spawn(move || {
                crate::cancellation::scope(reader_stop, || {
                    receiver.receive_with(
                        &reader_session,
                        "MSGQ(QSYS/FIXTURE) MSGKEY(999) WAIT(30)",
                        &reader,
                        None,
                        || ready_tx.send(()).unwrap(),
                    )
                })
            });
            ready_rx.recv_timeout(Duration::from_secs(1)).unwrap();
            stop.store(true, std::sync::atomic::Ordering::Release);
            assert_eq!(
                thread.join().unwrap().unwrap_err().kind(),
                io::ErrorKind::Interrupted
            );
        });
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
        crate::context::with_context(&sender.context, || {
            super::super::super::authority::fixture_grant(
                root.path(),
                &path,
                operator.peer.uid,
                &operator.context.identity.profile,
                crate::auth_granular::Grant::legacy(L400Authority::All),
            )
        })
        .unwrap();
        for (command, raw) in [
            (
                "SNDRPY",
                format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(reply) RPY('Yes')"),
            ),
            (
                "L400ACKMSG",
                format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(ack)"),
            ),
        ] {
            manager
                .execute(&operator, command, &raw, &catalog, None)
                .unwrap();
        }
        let received = manager
            .execute(
                &operator,
                "RCVMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number})"),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(received.tables[0].rows[0][1].as_deref(), Some("ANSWERED"));
        assert_eq!(received.tables[0].rows[0][7].as_deref(), Some("Yes"));
        assert_eq!(received.tables[0].rows[0][8].as_deref(), Some("YES"));
        manager
            .execute(
                &operator,
                "L400DLTMSG",
                &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) KEY(remove)"),
                &catalog,
                None,
            )
            .unwrap();
        let before = std::fs::read(root.path().join(".messages/state.json")).unwrap();
        drop(manager);
        let manager = Manager::open(root.path()).unwrap();
        assert!(
            manager
                .execute(
                    &operator,
                    "RCVMSG",
                    &format!("MSGQ(QSYS/FIXTURE) MSGKEY({number}) WAIT(30)"),
                    &catalog,
                    None
                )
                .unwrap_err()
                .to_string()
                .contains("removed")
        );
        assert_eq!(
            manager
                .execute(&operator, "RCVMSG", "MSGQ(QSYS/FIXTURE)", &catalog, None)
                .unwrap()
                .tables[0]
                .rows[0][1]
                .as_deref(),
            Some("EMPTY")
        );
        assert_eq!(
            before,
            std::fs::read(root.path().join(".messages/state.json")).unwrap()
        );
    }
}
