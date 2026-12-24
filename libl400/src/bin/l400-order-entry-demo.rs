//! Install the original reference application's bounded order-entry increment.
use clap::Parser;
use l400::service::{Response, RuntimeSession};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    about = "Check or install the ORDAPP order-entry source kit through the configured runtime"
)]
struct Args {
    #[arg(long)]
    source_dir: PathBuf,
    /// Create a NEW ORDAPP namespace; no adoption, overwrite or automatic repair.
    #[arg(long)]
    install: bool,
    /// Include exact-group LF lookup sources and objects; still NEW ORDAPP only.
    #[arg(long)]
    with_search: bool,
    /// Provision ORDOUT and the durable close-report ledger for ENDRUN REPORT.
    #[arg(long)]
    with_report: bool,
}
struct Asset {
    member: &'static str,
    kind: &'static str,
    content: String,
    sha256: String,
}
fn load(directory: &Path, with_search: bool) -> Result<Vec<Asset>, String> {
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
    if with_search {
        sources.extend([
            ("search.c", "SEARCH", "C"),
            ("search.clp", "FINDRUN", "CLP"),
        ]);
    }
    sources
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
            let sha256 = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let content = String::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))?;
            Ok(Asset {
                member,
                kind,
                content,
                sha256,
            })
        })
        .collect()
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
fn install(assets: &[Asset], with_search: bool, with_report: bool) -> Result<(), String> {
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
    if with_report {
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
    if with_search {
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
    if with_search {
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
fn main() -> ExitCode {
    let args = Args::parse();
    let result = load(&args.source_dir, args.with_search).and_then(|assets| {
        if args.install {
            install(&assets, args.with_search, args.with_report)?;
        }
        let report = json!({
            "status": if args.install {"INSTALLED"} else {"CHECKED"},
            "library":"ORDAPP","driver":"ORDAPP/ORDRUN",
            "with_search":args.with_search,
            "search_driver":args.with_search.then_some("ORDAPP/FINDRUN"),
            "with_report":args.with_report,
            "report_queue":args.with_report.then_some("ORDAPP/ORDOUT"),
            "sources":assets.iter().map(|a|json!({"member":a.member,"type":a.kind,"sha256":a.sha256})).collect::<Vec<_>>(),
            "scope":"Reference order entry and optional close-report ledger in a new ORDAPP library"
        });
        println!("{report}");
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
