//! Authenticated installed profiles. Credential bytes never enter request
//! fields or command history. Only the originating interactive terminal
//! can supply a credential to the supervisor for this request.
use super::{
    Fields, Request, Response, ResultTable, Session, UNAVAILABLE, admin, auth, cl, command_catalog,
    connect, exchange, invalid, special,
};
use std::{collections::BTreeSet, io, path::Path};

const USAGE: &str =
    "Use WRKUSRPRF for UID and status. F6 creates an operator, F7 changes the local password.";
const FAILED: &str = "Review WRKUSRPRF on the local console before retrying the operation.";

pub(super) fn name(s: &str) -> bool {
    (1..=10).contains(&s.len())
        && s.as_bytes()[0].is_ascii_uppercase()
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// The installed listener also checks the OS account at the service
/// boundary. A new socket opened by an already running process must not
/// bypass a lock on local login or SSH. Existing jobs retain their identity.
pub(in crate::service) fn admit(root: &Path, uid: u32) -> io::Result<()> {
    if uid == 0 || root != Path::new("/l400") {
        return Ok(());
    }
    let marker = Path::new("/etc/l400/installed");
    let mode = Path::new("/run/l400/boot-mode");
    if !marker.try_exists()? && (!mode.try_exists()? || std::fs::read(mode)? != b"installed\n") {
        return Ok(());
    }
    let denied = || {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Sign-on unavailable. Check the installed profile with WRKUSRPRF.",
        )
    };
    if std::fs::read(mode).map_err(|_| denied())? != b"installed\n"
        || std::fs::read(marker).map_err(|_| denied())? != b"installed-pg19\n"
        || !(1000..=59999).contains(&uid)
    {
        return Err(denied());
    }
    let user = crate::identity::user_name(uid)?.ok_or_else(denied)?;
    let account = std::ffi::CString::new(user).map_err(|_| denied())?;
    let mut entry = std::mem::MaybeUninit::<libc::spwd>::uninit();
    let mut result = std::ptr::null_mut();
    let mut buf = zeroize::Zeroizing::new([0u8; 4096]);
    // SAFETY: reentrant lookup writes into entry and the caller-owned
    // buffer. Both remain alive through inspection and the buffer is wiped.
    let status = unsafe {
        libc::getspnam_r(
            account.as_ptr(),
            entry.as_mut_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut result,
        )
    };
    if status != 0 || result != entry.as_mut_ptr() {
        return Err(denied());
    }
    // SAFETY: successful lookup of a non-null result above.
    let entry = unsafe { entry.assume_init() };
    if entry.sp_pwdp.is_null() || entry.sp_namp.is_null() {
        return Err(denied());
    }
    // SAFETY: both fields are NUL-terminated strings returned in buf.
    let (name, value) = unsafe {
        (
            std::ffi::CStr::from_ptr(entry.sp_namp),
            std::ffi::CStr::from_ptr(entry.sp_pwdp),
        )
    };
    if name != account.as_c_str() || !enabled(value.to_bytes()) {
        return Err(denied());
    }
    Ok(())
}

fn enabled(entry: &[u8]) -> bool {
    let Some(encoded) = entry.strip_prefix(b"$6$") else {
        return false;
    };
    let Some(salt_end) = encoded.iter().position(|b| *b == b'$') else {
        return false;
    };
    let (salt, hash) = encoded.split_at(salt_end);
    (1..=16).contains(&salt.len())
        && hash.len() == 87
        && salt
            .iter()
            .chain(&hash[1..])
            .all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'.' | b'/'))
}

enum Operation {
    View(String),
    Assign {
        user: String,
        uid: String,
        change: special::Change,
    },
    Create {
        user: String,
        group: String,
    },
    Change {
        user: String,
        uid: String,
        code: &'static str,
    },
}

fn parse(arguments: &[String]) -> io::Result<Operation> {
    parse_command("WRKUSRPRF", arguments)
}

fn parse_command(command: &str, arguments: &[String]) -> io::Result<Operation> {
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
    let user = fields.remove("USRPRF").unwrap_or_else(|| "*ALL".into());
    let action = match command {
        "WRKUSRPRF" => fields.remove("ACTION").unwrap_or_else(|| "*LIST".into()),
        "DSPUSRPRF" => "*DISPLAY".into(),
        "CRTUSRPRF" => "*CREATE".into(),
        "CHGUSRPRF" | "DLTUSRPRF" => {
            let uid = fields.remove("UID").ok_or_else(|| invalid(USAGE))?;
            if !name(&user)
                || user == "QSECOFR"
                || uid.starts_with('0')
                || !uid.bytes().all(|b| b.is_ascii_digit())
                || !matches!(uid.parse::<u32>(), Ok(1000..=59999))
                || fields.remove("CONFIRM").as_deref() != Some("*YES")
            {
                return Err(invalid(USAGE));
            }
            if command == "CHGUSRPRF"
                && let Some(roles) = fields.remove("SPCAUT")
            {
                let revision = fields.remove("REVISION").ok_or_else(|| invalid(USAGE))?;
                if !fields.is_empty() {
                    return Err(invalid(USAGE));
                }
                return Ok(Operation::Assign {
                    user,
                    uid,
                    change: special::Change::parse(&roles, &revision)?,
                });
            }
            let code = match (
                command,
                fields.remove("STATUS").as_deref(),
                fields.remove("ACTION").as_deref(),
            ) {
                ("CHGUSRPRF", Some("*ENABLED"), None) => "ENABLEUSER",
                ("CHGUSRPRF", Some("*DISABLED"), None) => "DISABLEUSER",
                ("CHGUSRPRF", None, Some("*PASSWORD")) => "RESETPWD",
                ("DLTUSRPRF", None, None) => "RETIREUSER",
                _ => return Err(invalid(USAGE)),
            };
            return if fields.is_empty() {
                Ok(Operation::Change { user, uid, code })
            } else {
                Err(invalid(USAGE))
            };
        }
        _ => return Err(invalid(USAGE)),
    };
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
                    || !matches!(
                        state,
                        "ENABLED" | "LOCKED" | "PENDING" | "DISABLED" | "RETIRED"
                    )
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

fn subject(view: &Response) -> io::Result<(u32, bool)> {
    let row = &view.tables[0].rows[0];
    let uid = row[1]
        .as_deref()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| invalid(FAILED))?;
    Ok((uid, row[2].as_deref() == Some("ENABLED")))
}

pub(in crate::service) fn command(
    session: &Session,
    command: &str,
    request: &Request,
) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, command)?;
    let action = parse_command(command, &request.arguments)?;
    let view = command == "DSPUSRPRF"
        && matches!(&action, Operation::View(user) if user != "QSECOFR")
        && special::permits(session, special::Role::SecAdm);
    let operator = admin(session)
        && ["WRKUSRPRF", command].into_iter().all(|name| {
            auth::check_authority_for_identity(
                &session.context.root.join("QSYS").join(name),
                &session.context.identity,
                auth::L400Authority::All,
            )
            .unwrap_or(false)
        });
    if session.context.root != Path::new("/l400") || !(operator || view) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Installed interactive QSECOFR with WRKUSRPRF and L400OPS *ALL required.",
        ));
    }
    let mut fields = Fields::new();
    match &action {
        Operation::View(_) | Operation::Assign { .. } => {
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
        Operation::Change { user, uid, code } => {
            fields.insert("OP".into(), (*code).into());
            fields.insert("USER".into(), user.clone());
            fields.insert("UID".into(), uid.clone());
            fields.insert("CONFIRM".into(), "*YES".into());
            if *code == "RESETPWD" {
                fields.insert("PID".into(), session.peer.pid.to_string());
            }
        }
    }
    let reply = connect()
        .map_err(|_| invalid(UNAVAILABLE))
        .and_then(|socket| exchange(socket, fields, true).map_err(|_| invalid(FAILED)))?;
    if !reply.ok {
        return Err(invalid(FAILED));
    }
    match action {
        Operation::View(filter) if command == "DSPUSRPRF" => {
            let mut result = display(reply.rows, &filter, true)?;
            let (uid, enabled) = subject(&result)?;
            special::describe(&session.context.root, &filter, uid, enabled, &mut result)?;
            if !request.structured {
                result.tables.clear();
            }
            Ok(result)
        }
        Operation::View(filter) => display(reply.rows, &filter, request.structured),
        Operation::Assign { user, uid, change } => {
            let (observed, enabled) = subject(&display(reply.rows, &user, true)?)?;
            if observed.to_string() != uid {
                return Err(invalid(FAILED));
            }
            let revision = special::assign(session, &user, observed, enabled, change)?;
            Ok(Response::status(
                "CPF0000",
                format!("Operator authorities updated for {user}. Revision {revision}."),
            ))
        }
        Operation::Create { .. } if reply.rows.len() == 1 && reply.rows[0][0] == "RESULT" => Ok(
            Response::status("CPF0000", "Operator enrolled. Verify local sign-on."),
        ),
        Operation::Change { code, .. } if reply.rows.len() == 1 && reply.rows[0][0] == "RESULT" => {
            let message = match (code, reply.rows[0][1].as_str()) {
                ("ENABLEUSER", "ENABLED") => {
                    "Sign-on enabled. Verify access from a second terminal."
                }
                ("RESETPWD", "ENABLED") => {
                    "Local password changed. Existing jobs and SSH keys are unchanged."
                }
                ("DISABLEUSER", "DISABLED") => {
                    "New sign-ons disabled. Review active jobs in WRKUSRJOB."
                }
                ("RETIREUSER", "RETIRED") => {
                    "Retired. UID preserved. Review active jobs and object ownership."
                }
                _ => return Err(invalid(FAILED)),
            };
            Ok(Response::status("CPF0000", message))
        }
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
    fn service_rejects_locked_retired_or_incomplete_accounts() {
        let value = format!("$6$salt${}", "x".repeat(86));
        assert!(enabled(value.as_bytes()));
        for prefix in ["!", "*", "!l400!", "!l400-retired!", " "] {
            assert!(!enabled(format!("{prefix}{value}").as_bytes()));
        }
        assert!(!enabled(b"$6$placeholder$"));
        assert!(!enabled(b""));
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
    fn profile_changes_require_exact_typed_identity_and_single_action() {
        let target = "USRPRF(A1) UID(1001) CONFIRM(*YES)";
        assert!(parse_command("DSPUSRPRF", &args("USRPRF(A1)")).is_ok());
        assert!(parse_command("CRTUSRPRF", &args("USRPRF(A1) GROUP(SALES) CONFIRM(*YES)")).is_ok());
        assert!(parse_command("DLTUSRPRF", &args(target)).is_ok());
        for action in ["STATUS(*ENABLED)", "STATUS(*DISABLED)", "ACTION(*PASSWORD)"] {
            let input = format!("{target} {action}");
            assert!(parse_command("CHGUSRPRF", &args(&input)).is_ok());
            for name in ["DSPUSRPRF", "CRTUSRPRF", "DLTUSRPRF", "WRKUSRPRF"] {
                assert!(parse_command(name, &args(&input)).is_err());
            }
            for bad in [
                target.replace("A1", "QSECOFR"),
                target.replace("1001", "0"),
                target.replace("1001", "01001"),
                target.replace("*YES", "*NO"),
                format!("{target} PID(123)"),
                format!("{target} PASSWORD(SECRET)"),
                format!("{target} STATUS(*DISABLED)"),
            ] {
                assert!(parse_command("CHGUSRPRF", &args(&format!("{bad} {action}"))).is_err());
            }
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
