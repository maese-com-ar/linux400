//! Own production RPG source/producer/registry/native body and checked host entry;
//! real Session/JobDriver/Server, synthetic finite storage/locks only. No daemon.
use super::*;
use crate::{rpg_records::tests::caller_fixture, service::own_services::order_adjustment};
fn setup() -> (Fixture, Host) {
    let f = Fixture::new();
    let registry = order_adjustment::registry().unwrap();
    let bytes = registry.artifact().unwrap();
    install(&f, "ORDERADJ", "own-adjustment-id", &bytes);
    f.rights("APP/ORDERADJ", L400Authority::Use);
    let candidate = order_adjustment::candidate("own-adjustment-id".into()).unwrap();
    assert_eq!(candidate.artifact(), bytes);
    let declaration = order_adjustment::declaration("own-adjustment-id".into()).unwrap();
    assert_eq!(declaration.root.export.name, "ADJUST");
    assert_eq!(
        declaration.root.artifact_sha256,
        crate::spool::digest(&bytes)
    );
    declaration.bytes().unwrap();
    let p = super::super::admission::Provisioner::new(f.session(0), vec![candidate]).unwrap();
    let lock = RwLock::new(());
    assert!(p.admit(f.session(0), "APP/ORDERADJ", &lock).is_err());
    f.rights("APP/ORDERADJ", L400Authority::All);
    assert_eq!(
        p.admit(f.session(0), "APP/ORDERADJ", &lock).unwrap().epoch,
        1
    );
    f.rights("APP/ORDERADJ", L400Authority::Use);
    let h = Host::new(
        4,
        8,
        vec![Admission::new("APP/ORDERADJ".into(), "own-adjustment-id".into(), registry).unwrap()],
    )
    .unwrap();
    (f, h)
}
fn call<D: Driver>(
    c: &mut Caller<'_, '_, D>,
    h: &Host,
    inputs: &[&str],
    out: &mut [u8],
) -> Result<Reply, Error> {
    let n = c.invoke(
        &h.roots()[0],
        "ADJUST",
        inputs,
        Limits {
            work: 120,
            calls: 8,
            depth: 4,
        },
        out,
        None,
    )?;
    Ok(serde_json::from_slice(&out[..n]).unwrap())
}
#[test]
fn real_own_producer_native_body_and_checked_entry_share_caller_records_and_sql() {
    let (f, h) = setup();
    let o = f.owner(0);
    let (mut sql, data) = caller_fixture();
    sql.transaction(sql::Transaction::Begin).unwrap();
    let mut c = h.borrow(&o, &mut sql).unwrap();
    super::super::enable_record_commands(&mut c);
    let mut out = [165; 1024];
    let r = call(&mut c, &h, &["0", "A", "1", "0.17", "99.00"], &mut out).unwrap();
    assert_eq!(r.values, vec![(4, "9007199254740992.20".into())]);
    assert_eq!(r.result.as_deref(), Some("1"));
    assert_eq!(data.amount(), "9007199254740992.20");
    assert!(data.locked());
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Active
    );
    assert_eq!(
        data.trace(),
        [
            "STATUS",
            "Begin",
            "RCD:OPEN:ORDADJ",
            "RCD:CHAIN:ORDADJ",
            "SQL",
            "RCD:UPDATE:ORDADJ",
            "RCD:CLOSE:ORDADJ"
        ]
    );
    let r = call(&mut c, &h, &["0", "A", "9", "0.17", "99.00"], &mut out).unwrap();
    assert_eq!(r.values, vec![(4, "99.00".into())]);
    assert_eq!(r.result.as_deref(), Some("0"));
    c.session().transaction(sql::Transaction::Rollback).unwrap();
    assert_eq!(data.amount(), "9007199254740992.03");
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}
#[test]
fn missing_record_capability_and_revoked_entry_fail_before_record_effects() {
    let (f, h) = setup();
    let o = f.owner(0);
    let (mut sql, data) = caller_fixture();
    sql.transaction(sql::Transaction::Begin).unwrap();
    let mut c = h.borrow(&o, &mut sql).unwrap();
    let mut out = [165; 1024];
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    assert_eq!(out, [165; 1024]);
    assert_eq!(data.trace(), ["STATUS", "Begin"]);
    super::super::enable_record_commands(&mut c);
    f.rights("APP/ORDERADJ", L400Authority::Exclude);
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    assert_eq!(out, [165; 1024]);
    assert_eq!(data.trace(), ["STATUS", "Begin"]);
    c.session().transaction(sql::Transaction::Rollback).unwrap();
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}
#[test]
fn late_revocation_after_sql_blocks_update_and_copyout_without_replay_or_rollback() {
    let (f, h) = setup();
    let o = f.owner(0);
    let (mut sql, data) = caller_fixture();
    sql.transaction(sql::Transaction::Begin).unwrap();
    let path = f.root.path().join("APP/ORDERADJ");
    let profile = f.session(0).context.identity.profile.clone();
    data.hook(Box::new(move || {
        crate::auth::set_object_authorities(
            &path,
            &[
                (profile, L400Authority::Exclude),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
    }));
    let mut c = h.borrow(&o, &mut sql).unwrap();
    super::super::enable_record_commands(&mut c);
    let mut out = [165; 1024];
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    assert_eq!(out, [165; 1024]);
    assert_eq!(data.amount(), "9007199254740992.03");
    assert!(data.locked());
    assert_eq!(
        data.trace(),
        [
            "STATUS",
            "Begin",
            "RCD:OPEN:ORDADJ",
            "RCD:CHAIN:ORDADJ",
            "SQL"
        ]
    );
    assert_eq!(
        c.session().transaction_state(),
        sql::TransactionState::Active
    );
    c.session().transaction(sql::Transaction::Rollback).unwrap();
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}
#[test]
fn uncertain_sql_keeps_output_and_cursor_and_cannot_be_replayed_by_the_same_entry() {
    let (f, h) = setup();
    let o = f.owner(0);
    let (mut sql, data) = caller_fixture();
    sql.transaction(sql::Transaction::Begin).unwrap();
    data.lose_sql();
    let mut c = h.borrow(&o, &mut sql).unwrap();
    super::super::enable_record_commands(&mut c);
    let mut out = [165; 1024];
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    let trace = data.trace();
    assert!(!c.session().is_usable());
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    assert_eq!(data.trace(), trace);
    assert_eq!(out, [165; 1024]);
    assert!(
        !trace
            .iter()
            .any(|x| x.contains("UPDATE") || x.contains("CLOSE") || x == "Rollback")
    );
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}

#[test]
fn malformed_typed_record_poisons_the_retained_caller_without_sql_or_cleanup() {
    let (f, h) = setup();
    let o = f.owner(0);
    let (mut sql, data) = caller_fixture();
    sql.transaction(sql::Transaction::Begin).unwrap();
    data.malformed_record();
    let mut c = h.borrow(&o, &mut sql).unwrap();
    super::super::enable_record_commands(&mut c);
    let mut out = [165; 1024];
    assert!(call(&mut c, &h, &["0", "A", "1", "0.17", "9.00"], &mut out).is_err());
    assert!(!c.session().is_usable());
    assert_eq!(out, [165; 1024]);
    assert_eq!(
        data.trace(),
        ["STATUS", "Begin", "RCD:OPEN:ORDADJ", "RCD:CHAIN:ORDADJ"]
    );
    for s in c.close().unwrap() {
        s.dispose().unwrap();
    }
}
