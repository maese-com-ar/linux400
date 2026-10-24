//! Real report/bindings and normal spool service in a private idle root.
//! No legacy recovery fixture, execute_request/history, writer, job or process.
use super::*;
use crate::report_spool::tests::fixture as report;
fn fixture(held: bool) -> (tempfile::TempDir, Manager, Session, RwLock<()>) {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    super::super::private_directory(&root.path().join(".jobs")).unwrap();
    super::super::private_directory(&root.path().join(".catalog-pending")).unwrap();
    let session = Session::create(
        root.path(),
        super::super::PeerCredentials {
            pid: std::process::id() as i32,
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
        },
        None,
    )
    .unwrap();
    let outq = root.path().join("QGPL/REPORTQ");
    std::fs::write(&outq, []).unwrap();
    crate::context::with_context(&session.context, || {
        crate::catalog_object(
            &outq,
            "*OUTQ",
            Some("OUTQ"),
            Some("synthetic report destination"),
        )
    })
    .unwrap();
    crate::storage::write_string_attr(
        &outq,
        crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR,
        if held { "HELD" } else { "READY" },
    )
    .unwrap();
    let manager = Manager::new(root.path());
    (root, manager, session, RwLock::new(()))
}
#[test]
fn language_record_buffers_to_real_prtf_outq_listing_and_content_without_a_writer() {
    for held in [false, true] {
        let (_root, manager, session, catalog) = fixture(held);
        let mut report = report().prepare();
        let expected = report.text().to_string();
        let mut calls = 0;
        let receipt = report
            .submit_with("QGPL/REPORTQ", "record-report", "ORDERPRT", |args| {
                calls += 1;
                manager.execute(&session, "L400SPOOL", &args.join(" "), &catalog, None)
            })
            .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(receipt.state, if held { State::Held } else { State::Ready });
        assert_eq!(receipt.uid, session.peer.uid);
        assert_eq!(receipt.profile, session.context.identity.profile);
        assert_eq!(receipt.session.as_str(), session.job_id);
        assert_eq!(receipt.job, None);
        assert_eq!(report.totals()["NETSUM"], "9007199254740992.20");
        assert_eq!(report.page_count(), 2);
        let list = manager
            .execute(&session, "WRKSPLF", "OUTQ(QGPL/REPORTQ)", &catalog, None)
            .unwrap();
        assert_eq!(list.tables[0].rows.len(), 1);
        assert_eq!(
            list.tables[0].rows[0][0].as_deref(),
            Some(receipt.number.to_string().as_str())
        );
        let view = manager
            .execute(
                &session,
                "DSPSPLF",
                &format!("SPLF({})", receipt.number),
                &catalog,
                None,
            )
            .unwrap();
        assert_eq!(
            view.tables[0].rows[0][1].as_deref(),
            Some(expected.as_str())
        );
        assert_eq!(
            view.tables[0].rows[0][2].as_deref(),
            Some(receipt.digest.as_str())
        );
        assert_eq!(expected.matches('\x0c').count(), 1);
        assert!(expected.contains("9007199254740992.20"));
        assert!(manager.workers.lock().unwrap().is_empty());
        assert!(manager.joining.lock().unwrap().is_empty());
    }
}
#[test]
fn current_nss_refusal_creates_no_spool_and_cannot_be_hidden_by_a_new_attempt() {
    let (root, manager, mut session, catalog) = fixture(true);
    session.context.identity.profile.push_str("STALE");
    let mut report = report().prepare();
    let result = report.submit_with("QGPL/REPORTQ", "record-report", "ORDERPRT", |args| {
        manager.execute(&session, "L400SPOOL", &args.join(" "), &catalog, None)
    });
    assert!(result.is_err());
    assert!(report.attempted());
    assert!(!root.path().join(".spool").exists());
    assert!(
        report
            .submit_with("QGPL/REPORTQ", "record-report", "ORDERPRT", |_| panic!(
                "no resend"
            ))
            .is_err()
    );
}
