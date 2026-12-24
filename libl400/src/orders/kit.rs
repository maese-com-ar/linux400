//! Create a new reference application using standalone authenticated jobs.
//! No implicit replacement, fallback to local files or retry of partial installation.
use crate::service::{Response, RuntimeSession};
use serde_json::json;
use std::{
    env, fs,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
mod daily;

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub search: bool,
    pub report: bool,
    pub forms: bool,
    pub daily: bool,
}

pub fn provision(
    directory: &Path,
    options: Options,
    create: bool,
) -> Result<serde_json::Value, String> {
    let assets = load(directory, options)?;
    if create {
        install(&assets, options)?;
    }
    let report = json!({
        "status": if create {"INSTALLED"} else {"CHECKED"},
        "library":"ORDAPP","driver":"ORDAPP/ORDRUN",
        "with_search":options.search,
        "search_driver":options.search.then_some("ORDAPP/FINDRUN"),
        "with_report":options.report,
        "with_forms":options.forms,
        "with_daily": options.daily,
        "daily_program": options.daily.then_some("ORDAPP/DAYRUN"),
        "display":options.forms.then_some("ORDAPP/ORDDSP"),
        "report_queue":options.report.then_some("ORDAPP/ORDOUT"),
        "sources":assets.iter().map(|a|json!({"member":a.member,"type":a.kind,"sha256":a.sha256})).collect::<Vec<_>>(),
        "scope":"Reference order entry and optional close-report ledger in a new ORDAPP library"
    });
    Ok(report)
}
struct Asset {
    member: &'static str,
    kind: &'static str,
    content: String,
    sha256: String,
}
fn load(directory: &Path, options: Options) -> Result<Vec<Asset>, String> {
    if !fs::symlink_metadata(directory).is_ok_and(|m| m.is_dir()) {
        return Err("Source kit must be a real directory".into());
    }
    let mut sources = vec![
        ("put.c", "PUT", "C"),
        ("put.clp", "RUN", "CLP"),
        ("master.c", "MASTER", "C"),
        ("master.clp", "MASTRUN", "CLP"),
        ("receive.clp", "RECEIVE", "CLP"),
        ("finish.c", "FINISH", "C"),
        ("finish.clp", "ENDRUN", "CLP"),
    ];
    if options.forms {
        sources.extend([
            ("entry.dds", "ORDDSP", "DDS"),
            ("amount.rpgle", "ORDAMT", "RPGLE"),
        ]);
    }
    if options.daily {
        sources.extend([
            ("daily.dds", "DAYPRT", "DDS"),
            ("daily.c", "DAYBRG", "C"),
            ("daily.cob", "DAYRUN", "CBL"),
        ]);
    }
    if options.search {
        sources.extend([
            ("search.c", "SEARCH", "C"),
            ("search.clp", "FINDRUN", "CLP"),
        ]);
    }
    let mut assets = sources
        .into_iter()
        .map(|(name, member, kind)| {
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(directory.join(name))
                .map_err(|e| format!("{name}: {e}"))?;
            if !file.metadata().is_ok_and(|m| m.is_file()) {
                return Err(format!("{name}: regular source required"));
            }
            let mut bytes = Vec::new();
            file.take(30001)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("{name}: {e}"))?;
            if bytes.is_empty() || bytes.len() > 30000 || bytes.contains(&0) {
                return Err(format!("{name}: expected1..30000 UTF-8 bytes without NUL"));
            }
            let sha256 = crate::spool::digest(&bytes);
            let content = String::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))?;
            Ok(Asset {
                member,
                kind,
                content,
                sha256,
            })
        })
        .collect::<Result<Vec<Asset>, String>>()?;
    if options.daily {
        let source = |member| {
            assets
                .iter()
                .find(|a| a.member == member)
                .map(|a| a.content.as_str())
                .ok_or_else(|| format!("Missing {member} in the daily kit"))
        };
        let module = daily::module(source("DAYPRT")?, source("DAYBRG")?)?;
        let asset = assets
            .iter_mut()
            .find(|a| a.member == "DAYBRG")
            .ok_or("Missing DAYBRG")?;
        asset.sha256 = crate::spool::digest(module.as_bytes());
        asset.content = module;
    }
    Ok(assets)
}
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
fn command(
    session: &mut RuntimeSession,
    name: &str,
    arguments: &[String],
) -> Result<Response, String> {
    let response = session.structured(name, arguments).map_err(|e| {
        format!("{name}: transport unconfirmed, inspect partial ORDAPP; no retry: {e}")
    })?;
    if !response.succeeded() {
        return Err(format!(
            "{name}: {} {}; inspect partial ORDAPP, no adoption/overwrite/rollback",
            response.code, response.message
        ));
    }
    Ok(response)
}
fn install(assets: &[Asset], options: Options) -> Result<(), String> {
    // Installation spans two independently owned jobs. Never borrow an
    // inherited channel or fall back to the socket when one is present.
    if env::var_os("L400_RUNTIME_FD").is_some() {
        return Err(
            "Installation requires standalone runtime jobs; inherited job channel is not supported"
                .into(),
        );
    }
    let socket = PathBuf::from(
        env::var_os("L400_RUNTIME_SOCKET")
            .ok_or("Authenticated configured runtime required; no local fallback")?,
    );
    let mut sql = RuntimeSession::new(&socket);
    // Check PostgreSQL and exercise an empty commitment unit we own, before
    // any catalog mutation. ROLLBACK does not detach the retained SQL facade.
    command(&mut sql, "STRSQL", &["SELECT 1".into()])?;
    command(&mut sql, "STRCMTCTL", &[])?;
    command(&mut sql, "ROLLBACK", &[])?;
    let mut session = RuntimeSession::new(&socket);
    command(
        &mut session,
        "CRTLIB",
        &[
            "LIB(ORDAPP)".into(),
            "TEXT('Reference order entry; development increment')".into(),
        ],
    )?;
    command(&mut session, "CRTSRCPF", &["FILE(ORDAPP/ORDSRC)".into()])?;
    for asset in assets {
        command(
            &mut session,
            "ADDPFM",
            &[
                "FILE(ORDAPP/ORDSRC)".into(),
                format!("MBR({})", asset.member),
                format!("SRCTYPE({})", asset.kind),
            ],
        )?;
        let response = command(
            &mut session,
            "L400SRC",
            &[
                "OP(READ)".into(),
                "FILE(ORDAPP/ORDSRC)".into(),
                format!("MBR({})", asset.member),
            ],
        )?;
        let revision = response
            .tables
            .first()
            .and_then(|t| t.rows.first())
            .and_then(|r| r.get(1))
            .and_then(|v| v.as_deref())
            .ok_or("Source revision absent; stop before overwrite")?;
        command(
            &mut session,
            "L400SRC",
            &[
                "OP(WRITE)".into(),
                "FILE(ORDAPP/ORDSRC)".into(),
                format!("MBR({})", asset.member),
                format!("REVISION({revision})"),
                format!("CONTENT({})", quoted(&asset.content)),
            ],
        )?;
    }
    for (name, fields, key) in [
        (
            "CUSTOMER",
            "CID:CHAR:10,NAME:CHAR:64,ACTIVE:CHAR:1,REV:INT",
            "CID",
        ),
        (
            "ARTICLES",
            "SKU:CHAR:10,NAME:CHAR:64,PRICE:DEC:8:2,ACTIVE:CHAR:1,REV:INT",
            "SKU",
        ),
        ("STOCK", "SKU:CHAR:10,QTY:INT", "SKU"),
        (
            "STKMOVE",
            "RID:CHAR:10,SKU:CHAR:10,QTY:INT,BALANCE:INT",
            "RID",
        ),
        (
            "ORDHDR",
            "OID:CHAR:10,CID:CHAR:10,REV:INT,NET:DEC:18:2,LINES:INT,STATE:CHAR:8",
            "OID",
        ),
        (
            "ORDLINE",
            "OID:CHAR:10,SKU:CHAR:10,QTY:INT,PRICE:DEC:8:2,AMOUNT:DEC:18:2",
            "OID,SKU",
        ),
        (
            "ORDEND",
            "OID:CHAR:10,ACTION:CHAR:6,BASE:INT,REV:INT,CID:CHAR:10,NET:DEC:18:2,LINES:INT",
            "OID",
        ),
        (
            "ORDMOVE",
            "OID:CHAR:10,REV:INT,SKU:CHAR:10,OLDQ:INT,NEWQ:INT,DELTA:INT,BALANCE:INT",
            "OID,REV,SKU",
        ),
    ] {
        command(
            &mut sql,
            "CRTPF",
            &[
                format!("FILE(ORDAPP/{name})"),
                format!("FIELDS({fields})"),
                format!("KEY({key})"),
                "UNIQUE(*YES)".into(),
            ],
        )?;
    }
    if options.report {
        command(
            &mut sql,
            "CRTPF",
            &[
                "FILE(ORDAPP/ORDPRINT)".into(),
                "FIELDS(OID:CHAR:10,REV:INT,ORIGIN:CHAR:64,QUEUEID:CHAR:128,PAYLOAD:CHAR:2048,RECEIPT:CHAR:20)".into(),
                "KEY(OID)".into(),
                "UNIQUE(*YES)".into(),
            ],
        )?;
        command(&mut session, "CRTOUTQ", &["OUTQ(ORDAPP/ORDOUT)".into()])?;
    }
    if options.search {
        for (name, base, key) in [
            ("CUSTNAME", "CUSTOMER", "NAME,CID"),
            ("ARTNAME", "ARTICLES", "NAME,SKU"),
            ("ORDCUST", "ORDHDR", "CID,OID"),
        ] {
            command(
                &mut sql,
                "CRTLF",
                &[
                    format!("FILE(ORDAPP/{name})"),
                    format!("SRCFILE(ORDAPP/{base})"),
                    format!("KEY({key})"),
                ],
            )?;
        }
    }
    for statement in [
        "INSERT INTO ordapp.customer(cid,name,active,rev) VALUES('C1','Reference customer one','Y',1),('C2','Reference customer two','Y',1)",
        "INSERT INTO ordapp.articles(sku,name,price,active,rev) VALUES('NUT','Reference nut',1.25,'Y',1),('TAPE','Reference tape',0.10,'Y',1),('WIDGET','Reference widget',19.99,'Y',1)",
        "INSERT INTO ordapp.stock(sku,qty) VALUES('NUT',100),('TAPE',100),('WIDGET',100)",
    ] {
        command(&mut sql, "STRSQL", &[statement.into()])?;
    }
    command(
        &mut session,
        "CRTPGM",
        &[
            "PGM(ORDAPP/ORDPUT)".into(),
            "SRCFILE(ORDAPP/ORDSRC)".into(),
            "SRCMBR(PUT)".into(),
        ],
    )?;
    command(
        &mut session,
        "CRTPGM",
        &[
            "PGM(ORDAPP/MASPUT)".into(),
            "SRCFILE(ORDAPP/ORDSRC)".into(),
            "SRCMBR(MASTER)".into(),
        ],
    )?;
    command(
        &mut session,
        "CRTPGM",
        &[
            "PGM(ORDAPP/ENDPUT)".into(),
            "SRCFILE(ORDAPP/ORDSRC)".into(),
            "SRCMBR(FINISH)".into(),
        ],
    )?;
    for (program, member) in [
        ("MASTRUN", "MASTRUN"),
        ("RECEIVE", "RECEIVE"),
        ("ENDRUN", "ENDRUN"),
    ] {
        command(
            &mut session,
            "CRTCLPGM",
            &[
                format!("PGM(ORDAPP/{program})"),
                "SRCFILE(ORDAPP/ORDSRC)".into(),
                format!("SRCMBR({member})"),
            ],
        )?;
    }
    if options.search {
        command(
            &mut session,
            "CRTPGM",
            &[
                "PGM(ORDAPP/SEARCH)".into(),
                "SRCFILE(ORDAPP/ORDSRC)".into(),
                "SRCMBR(SEARCH)".into(),
            ],
        )?;
        command(
            &mut session,
            "CRTCLPGM",
            &[
                "PGM(ORDAPP/FINDRUN)".into(),
                "SRCFILE(ORDAPP/ORDSRC)".into(),
                "SRCMBR(FINDRUN)".into(),
            ],
        )?;
    }
    if options.forms {
        for (compile, object, member, parameters) in [
            ("CRTDSPF", "FILE(ORDAPP/ORDDSP)", "ORDDSP", &[] as &[&str]),
            (
                "CRTRPGPGM",
                "PGM(ORDAPP/ORDAMT)",
                "ORDAMT",
                &["SRCFMT(*FREE)", "PARMVAR(PRICE QTY)", "RESULTVAR(TOTAL)"],
            ),
        ] {
            let mut args = vec![
                object.to_owned(),
                "SRCFILE(ORDAPP/ORDSRC)".into(),
                format!("SRCMBR({member})"),
            ];
            args.extend(parameters.iter().map(|s| s.to_string()));
            command(&mut session, compile, &args)?;
        }
    }
    if options.daily {
        command(&mut session, "CRTOUTQ", &["OUTQ(ORDAPP/DAYOUT)".into()])?;
        for (name, target, member) in [
            ("CRTPRTF", "FILE(ORDAPP/DAYPRT)", "DAYPRT"),
            ("CRTCMOD", "MODULE(ORDAPP/DAYBRG)", "DAYBRG"),
            ("CRTCBLPGM", "PGM(ORDAPP/DAYRUN)", "DAYRUN"),
        ] {
            let mut args = vec![
                target.into(),
                "SRCFILE(ORDAPP/ORDSRC)".into(),
                format!("SRCMBR({member})"),
            ];
            if name == "CRTCBLPGM" {
                args.push("MODULE(ORDAPP/DAYBRG)".into());
            }
            command(&mut session, name, &args)?;
        }
    }
    // Advertise the CL entry only after all producers/data have been installed.
    command(
        &mut session,
        "CRTCLPGM",
        &[
            "PGM(ORDAPP/ORDRUN)".into(),
            "SRCFILE(ORDAPP/ORDSRC)".into(),
            "SRCMBR(RUN)".into(),
        ],
    )?;
    Ok(())
}
