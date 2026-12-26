//! Fixed, authenticated control channel to the installed parent. No caller
//! controls the endpoint, program, environment or filesystem paths.
use super::{Request, Response, ResultTable, Session, command_catalog, invalid, peer_credentials};
use crate::{auth, cl, persistence};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::Path,
    time::Duration,
};

pub(super) mod profiles;
pub(super) mod special;

#[cfg(test)]
mod tests;

const UNAVAILABLE: &str = "Installed supervisor unavailable. Check the local console and refresh L400OPS before retrying.";
const FORM: &str = "Use L400OPS OP(STATUS) or F4 for the parameters of one operation.";
const CHANGES: &str =
    "Use a confirmed operation and the current network revision. Check L400OPS OP(STATUS).";

type Fields = BTreeMap<String, String>;

fn fields(args: &[String]) -> io::Result<Fields> {
    let mut values = Fields::new();
    if args.is_empty() {
        values.insert("OP".into(), "STATUS".into());
    }
    for arg in args {
        let (key, raw) = cl::named_argument(arg)
            .ok()
            .flatten()
            .ok_or_else(|| invalid(FORM))?;
        let value = cl::decode_value(&raw).to_ascii_uppercase();
        if value.is_empty()
            || value.len() > 32
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"*._/-".contains(&c))
            || values.insert(key, value).is_some()
        {
            return Err(invalid(FORM));
        }
    }
    let keys: &[&str] = match values.get("OP").map(String::as_str) {
        Some("STATUS" | "EVENTS" | "SUPPORT") => &["OP"],
        Some("STARTSSH" | "ENDSSH") => &["OP", "CONFIRM"],
        Some("SETNET") => &[
            "OP", "CONFIRM", "REVISION", "IFC", "ADDRESS", "GATEWAY", "DNS",
        ],
        Some("CANCELNET" | "ACCEPTNET") => &["OP", "CONFIRM", "REVISION"],
        _ => return Err(invalid(FORM)),
    };
    if keys.len() != values.len()
        || !keys.iter().all(|k| values.contains_key(*k))
        || values.get("CONFIRM").is_some_and(|c| c != "*YES")
        || values
            .get("REVISION")
            .is_some_and(|s| !matches!(s.parse::<i64>(), Ok(n) if n >= 0 && n.to_string() == *s))
    {
        return Err(invalid(CHANGES));
    }
    Ok(values)
}

pub(super) fn inspect(args: &[String]) -> bool {
    fields(args).is_ok_and(|v| matches!(v["OP"].as_str(), "STATUS" | "EVENTS" | "SUPPORT"))
}

pub(super) fn admin(session: &Session) -> bool {
    session.control.is_none()
        && session.call_depth == 0
        && session.peer.uid == 0
        && session.context.identity.uid == 0
        && session.context.identity.profile == "QSECOFR"
        && auth::check_authority_for_identity(
            &session.context.root.join("QSYS/L400OPS"),
            &session.context.identity,
            auth::L400Authority::All,
        )
        .unwrap_or(false)
}

fn connect() -> io::Result<UnixStream> {
    if unsafe { libc::geteuid() } != 0
        || fs::read("/etc/l400/installed")? != b"installed-pg19\n"
        || fs::read("/run/l400/boot-mode")? != b"installed\n"
    {
        return Err(invalid(UNAVAILABLE));
    }
    let parent = unsafe { libc::getppid() };
    let path = format!("/run/l400/operations-{parent}.sock");
    let meta = fs::symlink_metadata(&path)?;
    if parent <= 1
        || !meta.file_type().is_socket()
        || meta.uid() != 0
        || meta.mode() & 0o7777 != 0o600
    {
        return Err(invalid(UNAVAILABLE));
    }
    let stream = UnixStream::connect(path)?;
    let peer = peer_credentials(&stream)?;
    if peer.uid != 0 || peer.pid != parent || parent != unsafe { libc::getppid() } {
        return Err(invalid(UNAVAILABLE));
    }
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    stream.set_read_timeout(Some(Duration::from_secs(25)))?;
    Ok(stream)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    ok: bool,
    rows: Vec<[String; 2]>,
}

fn exchange(mut stream: UnixStream, fields: Fields, admin: bool) -> io::Result<Reply> {
    let mut bytes = serde_json::to_vec(&serde_json::json!({"fields":fields, "admin":admin}))?;
    bytes.push(b'\n');
    if bytes.len() > 1024 {
        return Err(invalid(FORM));
    }
    stream.write_all(&bytes)?;
    let reply: Reply = serde_json::from_slice(&persistence::read_bounded(stream, 16384)?)?;
    if !(1..=64).contains(&reply.rows.len())
        || reply.rows.iter().flatten().any(|s| {
            s.is_empty() || s.len() > 128 || !s.bytes().all(|c| (b' '..=b'~').contains(&c))
        })
    {
        return Err(invalid(UNAVAILABLE));
    }
    Ok(reply)
}

fn support_details(reply: &mut Reply, root: &Path) {
    reply.rows.extend([
        ["RUNTIME_BUILD".into(), env!("CARGO_PKG_VERSION").into()],
        [
            "COMMAND_SCHEMA".into(),
            crate::cmd::COMMAND_METADATA_SCHEMA_VERSION.to_string(),
        ],
        [
            "POLICY_BUILD".into(),
            l400_ebpf_common::L400_POLICY_VERSION.into(),
        ],
    ]);
    let Ok(settings) = super::system_values::status(root) else {
        reply.rows.push([
            "STORAGE".into(),
            "Check WRKSYSVAL and saved system settings.".into(),
        ]);
        return;
    };
    for (name, value, health) in settings {
        if matches!(name, "CATALOG_AVAILABLE" | "DATABASE_AVAILABLE") {
            reply.rows.push([name.into(), value]);
            reply.rows.push(["STORAGE_STATUS".into(), health.into()]);
        }
    }
}

pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, "L400OPS")?;
    // Only a fresh, authorized installed console can perform the final
    // action. The service can return a status check, never signal a host.
    let power = request.command.trim().eq_ignore_ascii_case("PWRDWNSYS");
    let values = if power {
        cl::power_options(&request.arguments).map_err(invalid)?;
        command_catalog::authorize_compiled(session, "PWRDWNSYS")?;
        if !admin(session)
            || !auth::check_authority_for_identity(
                &session.context.root.join("QSYS/PWRDWNSYS"),
                &session.context.identity,
                auth::L400Authority::All,
            )
            .map_err(invalid)?
        {
            return Err(invalid("Use the authorized QSECOFR console"));
        }
        fields(&[])?
    } else if request.command.trim().eq_ignore_ascii_case("DSPLOG") {
        if !request.arguments.is_empty() {
            return Err(invalid("DSPLOG accepts no parameters"));
        }
        command_catalog::authorize_compiled(session, "DSPLOG")?;
        fields(&["OP(EVENTS)".into()])?
    } else {
        fields(&request.arguments)?
    };
    let admin = admin(session);
    // The supervisor receives a privileged request only for a fixed
    // read operation. Never forward operator-supplied fields as admin.
    let delegated = match values["OP"].as_str() {
        "STATUS" => special::permits(session, special::Role::IoSysCfg),
        "SUPPORT" => special::permits(session, special::Role::Service),
        "EVENTS" => special::permits(session, special::Role::Audit),
        _ => false,
    };
    if !admin && !delegated && values["OP"] != "STATUS" {
        let message = match values["OP"].as_str() {
            "EVENTS" => "Viewing events requires *AUDIT or interactive QSECOFR with L400OPS *ALL.",
            "SUPPORT" => "Support requires *SERVICE or interactive QSECOFR with L400OPS *ALL.",
            _ => {
                "Only interactive QSECOFR with L400OPS *ALL can change services or network settings."
            }
        };
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, message));
    }
    if session.context.root != Path::new("/l400") {
        return Err(invalid(UNAVAILABLE));
    }
    let support = values["OP"] == "SUPPORT";
    let display_power = admin && values["OP"] == "STATUS";
    let mut reply = connect()
        .and_then(|s| exchange(s, values, admin || delegated))
        .map_err(|_| invalid(UNAVAILABLE))?;
    if reply.ok && support {
        support_details(&mut reply, &session.context.root);
    }
    if reply.ok && display_power {
        let allowed = command_catalog::authorize_compiled(session, "PWRDWNSYS").is_ok()
            && auth::check_authority_for_identity(
                &session.context.root.join("QSYS/PWRDWNSYS"),
                &session.context.identity,
                auth::L400Authority::All,
            )
            .unwrap_or(false);
        reply.rows.push([
            "PWRDWNSYS".into(),
            if allowed { "*YES" } else { "*NO" }.into(),
        ]);
    }
    if power {
        let (option, _) = cl::power_options(&request.arguments).map_err(invalid)?;
        if !reply.ok
            || !reply
                .rows
                .iter()
                .any(|row| row[0] == "PWRDWNSYS" && row[1] == "*YES")
        {
            return Err(invalid(UNAVAILABLE));
        }
        reply.rows = vec![
            ["PWRDWNSYS".into(), "*YES".into()],
            ["OPTION".into(), option.into()],
            [
                "ACTION".into(),
                "Review only. Confirm at the installed console.".into(),
            ],
        ];
    }
    let message = reply
        .rows
        .iter()
        .map(|[a, b]| format!("{a:<20} {b}"))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Response {
        tables: if request.structured {
            vec![ResultTable {
                columns: ["ITEM", "VALUE"].map(String::from).into(),
                rows: reply
                    .rows
                    .into_iter()
                    .map(|row| Vec::from(row.map(Some)))
                    .collect(),
            }]
        } else {
            vec![]
        },
        ..Response::status(if reply.ok { "CPF0000" } else { "CPF0001" }, message)
    })
}
