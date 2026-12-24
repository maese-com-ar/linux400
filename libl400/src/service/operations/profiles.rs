//! Authenticated installed profiles. Credential bytes never enter request
//! fields or command history. Only the originating interactive terminal
//! can supply a credential to the supervisor for this request.
use super::{
    Fields, Request, Response, ResultTable, Session, UNAVAILABLE, admin, auth, cl, command_catalog,
    connect, exchange, invalid,
};
use std::{collections::BTreeSet, io, path::Path};

const USAGE: &str = "Use WRKUSRPRF to list installed profiles. F6 enrolls a local operator.";
const FAILED: &str = "Review WRKUSRPRF on the local console before retrying the operation.";

fn name(s: &str) -> bool {
    (1..=10).contains(&s.len())
        && s.as_bytes()[0].is_ascii_uppercase()
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

enum Operation {
    View(String),
    Create { user: String, group: String },
}

fn parse(arguments: &[String]) -> io::Result<Operation> {
    let mut fields = Fields::new();
    for arg in arguments {
        let (key, value) = cl::named_argument(arg)
            .ok()
            .flatten()
            .ok_or_else(|| invalid(USAGE))?;
        if fields
            .insert(key, cl::decode_value(&value).to_ascii_uppercase())
            .is_some()
        {
            return Err(invalid(USAGE));
        }
    }
    let action = fields.remove("ACTION").unwrap_or_else(|| "*LIST".into());
    let user = fields.remove("USRPRF").unwrap_or_else(|| "*ALL".into());
    match action.as_str() {
        "*LIST" | "*DISPLAY"
            if fields.is_empty() && (name(&user) || action == "*LIST" && user == "*ALL") =>
        {
            Ok(Operation::View(user))
        }
        "*CREATE" if name(&user) && fields.remove("CONFIRM").as_deref() == Some("*YES") => {
            let group = fields.remove("GROUP").unwrap_or_else(|| "*NONE".into());
            if !fields.is_empty() || user == group || (group != "*NONE" && !name(&group)) {
                return Err(invalid(USAGE));
            }
            Ok(Operation::Create { user, group })
        }
        _ => Err(invalid(USAGE)),
    }
}

pub(in crate::service) fn inspect(arguments: &[String]) -> bool {
    matches!(parse(arguments), Ok(Operation::View(_)))
}

fn display(entries: Vec<[String; 2]>, filter: &str, structured: bool) -> io::Result<Response> {
    let mut names = BTreeSet::new();
    let mut uids = BTreeSet::new();
    let mut message = String::from("Profile    UID    Status    Access     Group");
    let mut rows = Vec::new();
    for [profile, entry] in entries {
        let values: Vec<_> = entry.split('|').collect();
        let &[uid, state, channel, role] = values.as_slice() else {
            return Err(invalid(FAILED));
        };
        let security = profile == "QSECOFR";
        if !name(&profile)
            || !names.insert(profile.clone())
            || !uids.insert(uid.to_string())
            || !(role == "*NONE" || name(role))
            || (security && entry != "0|ADMIN|CONSOLE|*NONE")
            || (!security
                && (!uid.as_bytes().first().is_some_and(u8::is_ascii_digit)
                    || uid.starts_with('0')
                    || !matches!(uid.parse::<u32>(), Ok(1000..=59999))
                    || !matches!(state, "ENABLED" | "LOCKED" | "PENDING")
                    || !matches!(channel, "LOCAL" | "LOCAL+KEY")))
        {
            return Err(invalid(FAILED));
        }
        if filter == "*ALL" || filter == profile {
            message.push_str(&format!(
                "\n{profile:<10} {uid:<6} {state:<9} {channel:<10} {role}"
            ));
            rows.push(
                [profile.as_str(), uid, state, channel, role]
                    .map(|s| Some(s.to_string()))
                    .into(),
            );
        }
    }
    if !names.contains("QSECOFR") {
        return Err(invalid(FAILED));
    }
    if rows.is_empty() {
        return Err(invalid("No such installed profile. Review WRKUSRPRF."));
    }
    Ok(Response {
        tables: if structured {
            vec![ResultTable {
                columns: ["PROFILE", "UID", "STATUS", "ACCESS", "GROUP"]
                    .map(String::from)
                    .into(),
                rows,
            }]
        } else {
            vec![]
        },
        ..Response::status("CPF0000", message)
    })
}

pub(in crate::service) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, "WRKUSRPRF")?;
    let action = parse(&request.arguments)?;
    if session.context.root != Path::new("/l400")
        || !admin(session)
        || !auth::check_authority_for_identity(
            &session.context.root.join("QSYS/WRKUSRPRF"),
            &session.context.identity,
            auth::L400Authority::All,
        )
        .unwrap_or(false)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Installed interactive QSECOFR with WRKUSRPRF and L400OPS *ALL required.",
        ));
    }
    let mut fields = Fields::new();
    match &action {
        Operation::View(_) => {
            fields.insert("OP".into(), "PROFILES".into());
        }
        Operation::Create { user, group } => {
            for (key, value) in [
                ("OP", "NEWPROFILE"),
                ("USER", user),
                ("GROUP", group),
                ("CONFIRM", "*YES"),
            ] {
                fields.insert(key.into(), value.into());
            }
            fields.insert("PID".into(), session.peer.pid.to_string());
        }
    }
    let reply = connect()
        .map_err(|_| invalid(UNAVAILABLE))
        .and_then(|socket| exchange(socket, fields, true).map_err(|_| invalid(FAILED)))?;
    if !reply.ok {
        return Err(invalid(FAILED));
    }
    match action {
        Operation::View(filter) => display(reply.rows, &filter, request.structured),
        Operation::Create { .. } if reply.rows.len() == 1 && reply.rows[0][0] == "RESULT" => Ok(
            Response::status("CPF0000", "Operator enrolled. Verify local sign-on."),
        ),
        _ => Err(invalid(FAILED)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn no_password_or_pid_parameter_is_accepted() {
        assert!(inspect(&[]));
        assert!(inspect(&args("USRPRF(A1) ACTION(*DISPLAY)")));
        assert!(!inspect(&args(
            "USRPRF(A1) ACTION(*CREATE) GROUP(SALES) CONFIRM(*YES)"
        )));
        assert!(
            parse(&args(
                "USRPRF(A1) ACTION(*CREATE) GROUP(SALES) CONFIRM(*YES)"
            ))
            .is_ok()
        );
        for invalid in [
            "USRPRF(A) ACTION(*CREATE)",
            "ACTION(*DISPLAY)",
            "USRPRF(1)",
            "USRPRF(A) USRPRF(A)",
            "USRPRF(A) ACTION(*CREATE) GROUP(A) CONFIRM(*YES)",
            "ACTION(*LIST) GROUP(OTHER)",
            "USRPRF(A) ACTION(*CREATE) PID(123) CONFIRM(*YES)",
            "USRPRF(A) ACTION(*CREATE) PWD(TEST) CONFIRM(*YES)",
        ] {
            assert!(parse(&args(invalid)).is_err(), "{invalid}");
        }
    }

    #[test]
    fn authoritative_list_rejects_reused_uids_and_spurious_privileged_profiles() {
        let admin = ["QSECOFR".into(), "0|ADMIN|CONSOLE|*NONE".into()];
        let good = ["SALES1".into(), "1100|ENABLED|LOCAL+KEY|APP".into()];
        let list = display(vec![admin.clone(), good.clone()], "SALES1", true).unwrap();
        assert_eq!(list.tables[0].rows.len(), 1);
        assert!(!list.message.contains("QSECOFR"));
        for bad in [
            "1100|ENABLED|LOCAL|*NONE",
            "0|ADMIN|CONSOLE|*NONE",
            "01234|LOCKED|LOCAL|SALES",
            "1234|ADMIN|LOCAL|SALES",
            "1234|ENABLED|LOCAL|*NONE|extra",
        ] {
            assert!(
                display(
                    vec![admin.clone(), good.clone(), ["BAD".into(), bad.into()]],
                    "*ALL",
                    true
                )
                .is_err()
            );
        }
    }
}
