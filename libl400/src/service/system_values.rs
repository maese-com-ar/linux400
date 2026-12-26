//! Catalog-scoped operator settings. An installed terminal never writes a
//! local overrides file. The service serializes changes under the catalog
//! writer lock, outside of SQL commitment control.
use super::{Request, Response, ResultTable, Session, command_catalog};
use crate::{auth, persistence};
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::{self, ErrorKind},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const FILE: &str = ".system-values.json";
const LIMIT: u64 = 1024;
const DAMAGED: &str = "Cannot verify system values. Check the catalog or recover the saved system.";
const STALE: &str = "System values changed. Refresh WRKSYSVAL before submitting again.";

#[cfg(test)]
mod tests;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Values {
    format: u8,
    revision: u64,
    name: String,
    date: String,
    zone: String,
    low: u8,
}

impl Default for Values {
    fn default() -> Self {
        Self {
            format: 1,
            revision: 0,
            name: "L400".into(),
            date: "ISO".into(),
            zone: "UTC".into(),
            low: 10,
        }
    }
}

/// Use the ISO calendar and UTC regardless of the operator's display settings.
pub(super) fn utc_timestamp(seconds: i64) -> io::Result<String> {
    let (day, time) = Values {
        date: "ISO".into(),
        zone: "UTC".into(),
        ..Values::default()
    }
    .clock(seconds)?;
    Ok(format!("{day} {time}"))
}

fn offset(zone: &str) -> io::Result<i64> {
    let error = || io::Error::other("Use UTC or a fixed offset -1200..+1400 with minutes 00..59.");
    if zone == "UTC" {
        return Ok(0);
    }
    let [sign @ (b'+' | b'-'), a, b, c, d] = *zone.as_bytes() else {
        return Err(error());
    };
    if ![a, b, c, d].iter().all(u8::is_ascii_digit) || c > b'5' {
        return Err(error());
    }
    let pair = |a: u8, b: u8| i64::from(a - b'0') * 10 + i64::from(b - b'0');
    let minutes = (pair(a, b) * 60 + pair(c, d)) * if sign == b'-' { -1 } else { 1 };
    if !(-720..=840).contains(&minutes) {
        return Err(error());
    }
    Ok(minutes * 60)
}

impl Values {
    fn validate(&self) -> io::Result<()> {
        if self.format != 1 {
            return Err(io::Error::other(DAMAGED));
        }
        if !(1..=10).contains(&self.name.len())
            || !self.name.as_bytes()[0].is_ascii_uppercase()
            || !self
                .name
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        {
            return Err(io::Error::other(
                "Use 1..10 letters or digits starting with a letter.",
            ));
        }
        if !matches!(self.date.as_str(), "ISO" | "DMY" | "MDY") {
            return Err(io::Error::other(
                "Use ISO, DMY or MDY for the operator date.",
            ));
        }
        if !(1..=50).contains(&self.low) {
            return Err(io::Error::other(
                "Use 1..50 percent for the storage warning.",
            ));
        }
        offset(&self.zone)?;
        Ok(())
    }

    fn read(root: &Path) -> io::Result<Self> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(FILE))
        {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(io::Error::other(DAMAGED)),
        };
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.uid() != unsafe { libc::geteuid() }
            || meta.nlink() != 1
            || meta.mode() & 0o7777 != 0o600
            || meta.len() > LIMIT
        {
            return Err(io::Error::other(DAMAGED));
        }
        let bytes = persistence::read_bounded(file, LIMIT)?;
        let value: Self = serde_json::from_slice(&bytes).map_err(|_| io::Error::other(DAMAGED))?;
        if value.revision == 0 || value.validate().is_err() || serde_json::to_vec(&value)? != bytes
        {
            return Err(io::Error::other(DAMAGED));
        }
        Ok(value)
    }

    fn change(&mut self, request: &Request) -> io::Result<()> {
        let bad = || io::Error::other("Specify SYSVAL, VALUE and the current REVISION.");
        let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(|_| bad())?;
        if fields.len() != 3 {
            return Err(bad());
        }
        let revision = fields.get("REVISION").ok_or_else(bad)?;
        if revision != &self.revision.to_string() {
            return Err(io::Error::other(STALE));
        }
        let next = fields.get("VALUE").ok_or_else(bad)?.to_ascii_uppercase();
        match fields
            .get("SYSVAL")
            .ok_or_else(bad)?
            .to_ascii_uppercase()
            .as_str()
        {
            "QSYSNAME" => self.name = next,
            "QDATEFMT" => self.date = next,
            "QTIMZON" => self.zone = next,
            "QSTGLOWLMT" => {
                self.low = next
                    .parse()
                    .map_err(|_| io::Error::other("Use 1..50 percent."))?
            }
            _ => return Err(io::Error::other("System value is unknown or read-only.")),
        }
        self.validate()?;
        self.revision = self.revision.checked_add(1).ok_or_else(bad)?;
        Ok(())
    }

    fn clock(&self, seconds: i64) -> io::Result<(String, String)> {
        let limit = || io::Error::other("Operator date outside supported range.");
        let instant = seconds.checked_add(offset(&self.zone)?).ok_or_else(limit)?;
        let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
        // Format only this observation. Never change system time, timezone
        // environment, UTC retention deadlines, or scheduler instants.
        if unsafe { libc::gmtime_r(&instant, tm.as_mut_ptr()) }.is_null() {
            return Err(limit());
        }
        let tm = unsafe { tm.assume_init() };
        let (y, m, d) = (i64::from(tm.tm_year) + 1900, tm.tm_mon + 1, tm.tm_mday);
        if !(1..=9999).contains(&y) {
            return Err(limit());
        }
        let day = match self.date.as_str() {
            "ISO" => format!("{y:04}-{m:02}-{d:02}"),
            "DMY" => format!("{d:02}/{m:02}/{y:04}"),
            "MDY" => format!("{m:02}/{d:02}/{y:04}"),
            _ => return Err(io::Error::other(DAMAGED)),
        };
        Ok((
            day,
            format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec),
        ))
    }

    fn now(&self) -> io::Result<(String, String)> {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?;
        self.clock(i64::try_from(seconds.as_secs()).map_err(io::Error::other)?)
    }
}

fn can_change(session: &Session) -> bool {
    session.control.is_none()
        && session.call_depth == 0
        && session.peer.uid == unsafe { libc::geteuid() }
        && session.peer.uid == session.context.identity.uid
        && command_catalog::authorize_compiled(session, "CHGSYSVAL").is_ok()
        && auth::check_authority_for_identity(
            &session.context.root.join("QSYS/CHGSYSVAL"),
            &session.context.identity,
            auth::L400Authority::All,
        )
        .unwrap_or(false)
}

pub(super) fn storage(path: &Path) -> Option<(u64, u64)> {
    let stat = rustix::fs::statvfs(path).ok()?;
    let size = stat.f_frsize;
    let total = stat.f_blocks.checked_mul(size)?;
    let available = stat.f_bavail.checked_mul(size)?;
    (total != 0 && available <= total).then_some((available, total))
}

fn capacity(path: &Path, low: u8) -> (String, &'static str) {
    let Some((free, total)) = storage(path) else {
        return (
            "UNAVAILABLE".into(),
            "Check storage availability and mount.",
        );
    };
    let percent = u128::from(free) * 100 / u128::from(total);
    let label = if percent < u128::from(low) {
        "LOW - review spool retention and available storage."
    } else {
        "Available storage above or at the warning limit."
    };
    (format!("{percent}% ({} MiB)", free / 1_048_576), label)
}

pub(super) fn status(root: &Path) -> io::Result<Vec<(&'static str, String, &'static str)>> {
    let value = Values::read(root)?;
    let (date, time) = value.now()?;
    let (available, health) = capacity(root, value.low);
    let mut result = vec![
        (
            "SYSTEM_NAME",
            value.name,
            "Operator name of this Linux/400 installation",
        ),
        (
            "OPERATOR_TIME",
            format!("{date} {time} {}", value.zone),
            "Operator display clock",
        ),
        ("CATALOG_AVAILABLE", available, health),
    ];
    if root == Path::new("/l400") && Path::new("/etc/l400/installed").is_file() {
        let (available, health) = capacity(Path::new("/var/lib/l400"), value.low);
        result.push(("DATABASE_AVAILABLE", available, health));
    }
    Ok(result)
}

pub(super) fn command(session: &Session, name: &str, request: &Request) -> io::Result<Response> {
    command_catalog::authorize_compiled(session, name)?;
    let root = &session.context.root;
    let change = name == "CHGSYSVAL";
    let editable = can_change(session);
    if change && !editable {
        return Err(io::Error::other(
            "Only the interactive service owner with CHGSYSVAL *ALL may change values.",
        ));
    }
    if !change && !request.arguments.is_empty() {
        return Err(io::Error::other("WRKSYSVAL accepts no parameters."));
    }
    let mut value = Values::read(root)?;
    if change {
        value.change(request)?;
    }
    let (day, time) = value.now()?;
    let (available, health) = capacity(root, value.low);
    let mut rows = Vec::new();
    let mut message = format!("System values revision {}\n", value.revision);
    for (key, text, writable, label) in [
        (
            "QSYSNAME",
            value.name.as_str(),
            true,
            "Operator system name, 1..10 letters or digits",
        ),
        (
            "QDATEFMT",
            &value.date,
            true,
            "Operator date, ISO / DMY / MDY",
        ),
        (
            "QTIMZON",
            &value.zone,
            true,
            "Fixed UTC offset, UTC or +/-HHMM",
        ),
        (
            "QSTGLOWLMT",
            &value.low.to_string(),
            true,
            "Storage warning, 1..50 percent free",
        ),
        ("QDATE", &day, false, "Current operator date"),
        ("QTIME", &time, false, "Current operator time"),
        ("QSTGAVL", &available, false, health),
        (
            "QKRNGRD",
            if session.kernel_guard.is_some() {
                "*YES"
            } else {
                "*NO"
            },
            false,
            "Kernel guard configured on this job",
        ),
    ] {
        let flag = if writable && editable { "*YES" } else { "*NO" };
        message.push_str(&format!("{key:<10} {text:<20} {flag:<4} {label}\n"));
        rows.push(
            [key, text, flag, label, &value.revision.to_string()]
                .map(|s| Some(s.to_owned()))
                .into(),
        );
    }
    if change {
        if crate::cancellation::requested() || !can_change(session) {
            return Err(io::Error::other(
                "System value change cancelled before publication.",
            ));
        }
        persistence::atomic_write(&root.join(FILE), &serde_json::to_vec(&value)?, 0o600).map_err(
            |_| io::Error::other("Cannot confirm publication. Refresh WRKSYSVAL before retrying."),
        )?;
    }
    Ok(Response {
        tables: if request.structured {
            vec![ResultTable {
                columns: ["SYSVAL", "VALUE", "CHANGE", "DESCRIPTION", "REVISION"]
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
