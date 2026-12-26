//! Import and compile the bounded, synthetic order-close reference workload.
use clap::Parser;
use l400::service::{Response, RuntimeSession};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, os::unix::fs::OpenOptionsExt, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    about = "Check or install the synthetic order-close source kit through an authenticated runtime"
)]
struct Args {
    #[arg(long)]
    source_dir: PathBuf,
    /// Create ORDDEMO and compile its programs; existing namespaces are never adopted.
    #[arg(long)]
    install: bool,
    /// Add order, stock and pending-report PFs in the configured PostgreSQL service.
    #[arg(long, requires = "install")]
    database: bool,
}
struct Asset {
    member: &'static str,
    kind: &'static str,
    content: String,
    sha256: String,
}
fn load(directory: &std::path::Path) -> Result<Vec<Asset>, String> {
    if !fs::symlink_metadata(directory).is_ok_and(|m| m.is_dir()) {
        return Err("Source kit must be a directory, not a symbolic link".into());
    }
    [
        ("service.c", "ORDSVC", "C"),
        ("orders.cpy", "ORDERS", "CPY"),
        ("close.cob", "CLOSE", "CBL"),
        ("run.clp", "RUN", "CLP"),
    ]
    .into_iter()
    .map(|(name, member, kind)| {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(directory.join(name))
            .map_err(|e| format!("{name}: {e}"))?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err(format!("{name}: regular source file required"));
        }
        let mut data = Vec::new();
        file.take(30001)
            .read_to_end(&mut data)
            .map_err(|e| format!("{name}: {e}"))?;
        if data.is_empty() || data.len() > 30000 || data.contains(&0) {
            return Err(format!("{name}: expected 1..30000 UTF-8 bytes without NUL"));
        }
        let sha256 = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let content = String::from_utf8(data).map_err(|e| format!("{name}: {e}"))?;
        Ok(Asset {
            member,
            kind,
            content,
            sha256,
        })
    })
    .collect()
}
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
fn command(session: &mut RuntimeSession, name: &str, args: &[String]) -> Result<Response, String> {
    let response = session.structured(name, args).map_err(|e| {
        format!("{name}: transport failed; inspect partial namespace, no retry: {e}")
    })?;
    if !response.succeeded() {
        return Err(format!(
            "{name}: {} {}; inspect partial ORDDEMO, no overwrite or rollback",
            response.code, response.message
        ));
    }
    Ok(response)
}
fn install(assets: &[Asset], database: bool) -> Result<(), String> {
    let mut session =
        RuntimeSession::configured().ok_or("Authenticated runtime required; no local fallback")?;
    if database {
        // Read-only preflight before creating the namespace. Never configure or
        // start an alternate database when the existing service is unavailable.
        command(&mut session, "STRSQL", &["SELECT 1".into()])?;
    }
    command(
        &mut session,
        "CRTLIB",
        &[
            "LIB(ORDDEMO)".into(),
            "TEXT('Synthetic order-close application')".into(),
        ],
    )?;
    command(&mut session, "CRTSRCPF", &["FILE(ORDDEMO/ORDSRC)".into()])?;
    for asset in assets {
        command(
            &mut session,
            "ADDPFM",
            &[
                "FILE(ORDDEMO/ORDSRC)".into(),
                format!("MBR({})", asset.member),
                format!("SRCTYPE({})", asset.kind),
            ],
        )?;
        let read = command(
            &mut session,
            "L400SRC",
            &[
                "OP(READ)".into(),
                "FILE(ORDDEMO/ORDSRC)".into(),
                format!("MBR({})", asset.member),
            ],
        )?;
        let revision = read
            .tables
            .first()
            .and_then(|t| t.rows.first())
            .and_then(|r| r.get(1))
            .and_then(|v| v.as_deref())
            .ok_or("Source revision missing; no source overwrite")?;
        command(
            &mut session,
            "L400SRC",
            &[
                "OP(WRITE)".into(),
                "FILE(ORDDEMO/ORDSRC)".into(),
                format!("MBR({})", asset.member),
                format!("REVISION({revision})"),
                format!("CONTENT({})", quote(&asset.content)),
            ],
        )?;
    }
    command(&mut session, "CRTOUTQ", &["OUTQ(ORDDEMO/ORDOUT)".into()])?;
    command(
        &mut session,
        "CRTDTAARA",
        &[
            "DTAARA(ORDDEMO/LASTRUN)".into(),
            "TYPE(*CHAR)".into(),
            "LEN(64)".into(),
            "VALUE(NONE)".into(),
        ],
    )?;
    command(
        &mut session,
        "CRTDTAQ",
        &[
            "DTAQ(ORDDEMO/GO)".into(),
            "MAXLEN(8)".into(),
            "MAXENTRIES(16)".into(),
            "MAXBYTES(128)".into(),
        ],
    )?;
    if database {
        for (name, fields, key) in [
            ("ORDSTOCK", "SKU:CHAR:10,QUANTITY:INT", "SKU"),
            (
                "ORDERS",
                "BATCH:CHAR:16,ORDID:CHAR:4,SKU:CHAR:8,QUANTITY:INT,PRICE:DEC:8:2",
                "BATCH,ORDID",
            ),
            (
                "ORDCLOSE",
                "BATCH:CHAR:16,PAYLOAD:CHAR:2048,RECEIPT:CHAR:31,QUEUEID:CHAR:128",
                "BATCH",
            ),
        ] {
            command(
                &mut session,
                "CRTPF",
                &[
                    format!("FILE(ORDDEMO/{name})"),
                    format!("FIELDS({fields})"),
                    format!("KEY({key})"),
                    "UNIQUE(*YES)".into(),
                ],
            )?;
        }
        command(
            &mut session,
            "STRSQL",
            &["INSERT INTO orddemo.ordstock(sku,quantity) VALUES('WIDGET',100),('TAPE',100),('NUT',100)".into()],
        )?;
        command(
            &mut session,
            "STRSQL",
            &["INSERT INTO orddemo.orders(batch,ordid,sku,quantity,price) VALUES('B01','1001','WIDGET',3,19.99),('B01','1002','TAPE',7,0.10),('B01','1003','NUT',2,1.25)".into()],
        )?;
    }
    command(
        &mut session,
        "CRTCMOD",
        &[
            "MODULE(ORDDEMO/ORDSVC)".into(),
            "SRCFILE(ORDDEMO/ORDSRC)".into(),
            "SRCMBR(ORDSVC)".into(),
        ],
    )?;
    command(
        &mut session,
        "CRTCBLPGM",
        &[
            "PGM(ORDDEMO/CLOSE)".into(),
            "SRCFILE(ORDDEMO/ORDSRC)".into(),
            "SRCMBR(CLOSE)".into(),
            "INCSRCFILE(ORDDEMO/ORDSRC)".into(),
            "INCSRCMBR(ORDERS)".into(),
            "MODULE(ORDDEMO/ORDSVC)".into(),
        ],
    )?;
    // Activation is last: a failed producer leaves explicit partial objects,
    // never a newly published driver pointing at an incomplete application.
    command(
        &mut session,
        "CRTCLPGM",
        &[
            "PGM(ORDDEMO/ORDRUN)".into(),
            "SRCFILE(ORDDEMO/ORDSRC)".into(),
            "SRCMBR(RUN)".into(),
        ],
    )?;
    Ok(())
}
fn main() -> ExitCode {
    let args = Args::parse();
    let result = load(&args.source_dir).and_then(|assets| {
        if args.install { install(&assets, args.database)?; }
        println!("{}", json!({"status":if args.install { "INSTALLED" } else { "CHECKED" },"library":"ORDDEMO","driver":"ORDDEMO/ORDRUN","database":args.database,"sources":assets.iter().map(|a|json!({"member":a.member,"type":a.kind,"sha256":a.sha256})).collect::<Vec<_>>(),"scope":"Synthetic demo; optional configured PostgreSQL orders/stock/outbox. No external printing, global transaction or installed-system acceptance"}));
        Ok(())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}
