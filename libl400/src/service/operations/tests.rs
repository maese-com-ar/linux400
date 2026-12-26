use super::*;
use crate::service::{
    PROTOCOL_VERSION, PeerCredentials, execute_request,
    parked::{self, Access},
    private_directory,
};
use std::{
    io::{BufRead, BufReader},
    sync::RwLock,
};

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[test]
fn status_is_the_only_default_and_only_read_operations_are_inspections() {
    for text in ["", "op(status)", "OP(EVENTS)", "OP(SUPPORT)"] {
        let params = args(text);
        assert!(inspect(&params));
        assert_eq!(
            parked::classify("L400OPS", &params, false),
            Some(Access::Inspect)
        );
    }
    assert_eq!(fields(&[]).unwrap()["OP"], "STATUS");
    for text in [
        "op(startssh) confirm(*yes)",
        "OP(ENDSSH) CONFIRM(*YES)",
        "OP(SETNET) IFC(eth0) ADDRESS(192.0.2.8/24) DNS(*NONE) GATEWAY(*NONE) REVISION(0) CONFIRM(*YES)",
        "OP(CANCELNET) REVISION(1) CONFIRM(*YES)",
        "OP(ACCEPTNET) REVISION(2) CONFIRM(*YES)",
    ] {
        let params = args(text);
        fields(&params).unwrap();
        assert!(!inspect(&params));
        assert_eq!(
            parked::classify("L400OPS", &params, false),
            Some(Access::Operator)
        );
    }
}

#[test]
fn malformed_unknown_duplicate_positional_and_unconfirmed_requests_rejected() {
    for text in [
        "STATUS",
        "OP(WHO)",
        "OP(STATUS) OP(ENDSSH)",
        "ENDSSH OP(STATUS)",
        "CONFIRM(*YES)",
        "OP(ENDSSH)",
        "OP(ENDSSH) CONFIRM(*NO)",
        "OP(STATUS) IFC(eth0)",
        "OP(SETNET) CONFIRM(*YES) REVISION(2)",
        "OP(ACCEPTNET) CONFIRM(*YES) REVISION(02)",
        "OP(CANCELNET) CONFIRM(*YES) REVISION(-1)",
        "OP(STARTSSH) CONFIRM(*YES) CMD(LS)",
        "OP(ENDSSH) CONFIRM(*YES) CONFIRM(*YES)",
        "OP(ACCEPTNET) CONFIRM(*YES) REVISION(9223372036854775808)",
    ] {
        let params = args(text);
        assert!(fields(&params).is_err(), "{text}");
        assert!(!inspect(&params));
    }
}

#[test]
fn a_development_catalog_cannot_use_the_installed_channel() {
    let root = tempfile::tempdir().unwrap();
    crate::bootstrap_l400_root(root.path()).unwrap();
    private_directory(&root.path().join(".jobs")).unwrap();
    super::super::filesystem::recover(root.path()).unwrap();
    let peer = PeerCredentials {
        pid: std::process::id() as i32,
        uid: unsafe { libc::geteuid() },
        gid: unsafe { libc::getegid() },
    };
    let mut session = Session::create(root.path(), peer, None).unwrap();
    let admin = admin(&session);
    for (text, guidance) in [
        ("", "Installed supervisor"),
        ("OP(EVENTS)", "*AUDIT"),
        ("OP(SUPPORT)", "*SERVICE"),
        ("OP(ENDSSH) CONFIRM(*YES)", "Only interactive QSECOFR"),
    ] {
        let response = execute_request(
            &mut session,
            Request {
                command: "L400OPS".into(),
                version: PROTOCOL_VERSION,
                arguments: args(text),
                structured: true,
            },
            &RwLock::new(()),
            None,
        );
        assert_eq!(response.code, "CPF0001");
        let expected = if admin {
            "Installed supervisor"
        } else {
            guidance
        };
        assert!(response.tables.is_empty());
        assert!(response.message.contains(expected), "{}", response.message);
    }
}

fn reply(content: &[u8]) -> io::Result<Reply> {
    let (client, mut server) = UnixStream::pair()?;
    server.write_all(content)?;
    server.shutdown(std::net::Shutdown::Write)?;
    let result = exchange(client, fields(&[])?, false);
    let mut line = String::new();
    BufReader::new(server).read_line(&mut line)?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&line)?,
        serde_json::json!({"fields":{"OP":"STATUS"},"admin":false})
    );
    result
}

#[test]
fn only_bounded_printable_replies_reach_the_terminal() {
    assert!(
        reply(br#"{"ok":true,"rows":[["SSH","ACTIVE"]]}"#)
            .unwrap()
            .ok
    );
    assert!(
        !reply(br#"{"ok":false,"rows":[["ACTION","Review the network"]]}"#)
            .unwrap()
            .ok
    );
    for s in [
        r#"{"ok":true,"rows":[]}"#,
        r#"{"ok":true,"rows":[["a","\n"]]}"#,
        r#"{"ok":true,"rows":[["name","value"]],"arg":1}"#,
        r#"{"ok":true,"rows":[["SSH","\u001b[2J"]]}"#,
    ] {
        assert!(reply(s.as_bytes()).is_err());
    }
    assert!(reply(&[b' '; 16385]).is_err());
}
