//! Explicit CL-only own Resource fixture. No SQL Driver, SQL Session or display.
//! Metadata/IDs neither approve code nor replace explicit administrative admission.
use clap::{Parser, Subcommand};
use l400::compiler::cl_dynamic as cl;
use l400::service::activation::{
    Error,
    binder::{
        Arguments, Export, Mode, Parameter, Registry, Scalar,
        imports::resources::{self, Context, mixed},
    },
};
use l400::service::own_services::{ReviewedService, ReviewedServices};
use std::{
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const REFERENCE: &str = "QGPL/CLCSRV";
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
fn entry(
    _: &mut (),
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let mode = args.get(0)?.parse::<i16>().map_err(|e| e.to_string())?;
    let count = args.get(1)?.parse::<i16>().map_err(|e| e.to_string())?;
    if !(0..=23).contains(&mode) || !(0..=3).contains(&count) {
        return Err("Own text fixture modes0..23/counts0..3 only".into());
    }
    let mut frame = if mode == 2 {
        cl::CallerFrame::new(cl::Scope::new())
    } else {
        context.cl_frame().map_err(|e| e.to_string())?
    };
    let width = if matches!(mode, 6 | 7 | 13 | 23) {
        cl::Width::Int2
    } else {
        cl::Width::Int4
    };
    frame
        .define("&N", width, i64::from(count))
        .map_err(|e| format!("{e:?}"))?;
    let reference = match mode {
        6 | 7 | 13 | 23 => "QGPL/CLT2",
        8 => "QGPL/CLTLIMIT",
        11 => "QGPL/CLTSQL",
        _ => "QGPL/CLT4",
    };
    let parameters = match mode {
        1 | 12 | 17 | 18 | 19 | 21 | 22 => format!("({count} (*INT 4)) ({count} (*INT 4))"),
        3 | 7 | 13 | 23 => format!("({count} (*INT 2)) ({count} (*INT 2))"),
        5 => "&N &UNKNOWN".into(),
        9 | 15 => "'3' '3'".into(),
        10 | 16 => "3 3".into(),
        _ => "&N &N".into(),
    };
    let text = if mode == 4 {
        format!("PGM({reference}) PGM({reference}) PARM({parameters})")
    } else {
        format!("PGM({reference}) PARM({parameters}) DSPMODE(*NONE)")
    };
    let result: Result<String, String> = if mode >= 12 {
        let request = l400::service::Request {
            version: if mode == 17 || mode == 21 {
                l400::service::PROTOCOL_VERSION + 1
            } else {
                l400::service::PROTOCOL_VERSION
            },
            command: if mode == 18 || mode == 22 {
                "STRSQL".into()
            } else {
                "CALL".into()
            },
            arguments: l400::cl::tokenize(&text).map_err(|e| e.to_string())?,
            structured: true,
        };
        if mode >= 19 {
            let response = context.respond_cl_wire_candidate(&request);
            let accepted = response.succeeded();
            eprintln!(
                "CL_WIRE_RESPONSE {}",
                serde_json::json!({"mode":mode,"response":response})
            );
            if accepted {
                Ok(response.message)
            } else {
                Err(response.message)
            }
        } else {
            context
                .call_cl_wire_candidate(&request)
                .map_err(|e| format!("{e:?}"))
        }
    } else {
        context
            .call_cl_invocation(&text, &mut frame)
            .map_err(|e| format!("{e:?}"))
    };
    eprintln!(
        "CL_TEXT_OBSERVATION {}",
        serde_json::json!({
            "mode": mode, "count": count, "after": frame.value("&N").map_err(|e| format!("{e:?}"))?,
            "outcome": format!("{result:?}"), "database_required": false,
        })
    );
    if result.is_err() {
        // Catch deliberately: the real shared rejection must still forbid output acceptance.
        args.set(2, "99".into())?;
        return Ok(Some("99".into()));
    }
    let after = frame.value("&N").map_err(|e| format!("{e:?}"))?.to_string();
    args.set(2, after.clone())?;
    Ok(Some(after))
}
fn registry() -> Result<Registry<mixed::State>, Error> {
    let parameter = |name: &str, mode| Parameter {
        name: name.into(),
        mode,
        scalar: Scalar::Int16,
    };
    let export = Export {
        name: "RUN".into(),
        native_symbol: "own_cl_only_probe_v1".into(),
        semantic_version: 1,
        parameters: vec![
            parameter("MODE", Mode::Value),
            parameter("INPUT", Mode::Value),
            parameter("AFTER", Mode::CopyOut),
        ],
        result: Some(Scalar::Int16),
        context: resources::CONTEXT.into(),
    };
    mixed::rust_registry(
        resources::descriptor(
            "CLCSRV".into(),
            "own-cl-only-probe-v1".into(),
            vec![
                export,
                Export {
                    name: "CL_REQUEST".into(),
                    native_symbol: "own_cl_request_context_v1".into(),
                    semantic_version: 1,
                    parameters: vec![],
                    result: None,
                    context: resources::CONTEXT.into(),
                },
            ],
        ),
        resources::profile(vec![]),
        resources::Requirements {
            cl: true,
            sql: false,
            display: None,
        },
        include_bytes!("cl_only_host.rs").to_vec(),
        entry,
        || Ok(()),
    )
}
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn describe() -> io::Result<()> {
    let bytes = registry().map_err(invalid)?.artifact().map_err(invalid)?;
    let manifest = mixed::Manifest::decode(&bytes).map_err(invalid)?;
    println!(
        "{}",
        serde_json::json!({
            "service": REFERENCE, "export": "RUN", "metadata_only": true,
            "context": resources::CONTEXT, "contract": l400::compiler::service::contract_digest(&manifest.descriptor)?,
            "artifact_hex": bytes.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "wire_cljob2_parm_enabled": false,
            "cl_capability": manifest.requirements.cl, "sql_capability": manifest.requirements.sql, "display_capability": manifest.requirements.display.is_some(),
        })
    );
    Ok(())
}
fn prepare(root: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(root)?;
    if !m.is_dir()
        || m.file_type().is_symlink()
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
    {
        return Err(invalid("Owned private fixture root required"));
    }
    let bytes = registry().map_err(invalid)?.artifact().map_err(invalid)?;
    let path = l400::object::create_object_with_metadata(
        &root.join("QGPL"),
        "CLCPKG",
        "*FILE",
        Some("SRVRES3"),
        Some("Own fixture metadata; not native approval"),
    )
    .map_err(invalid)?;
    fs::write(&path, &bytes)?;
    l400::object::catalog_object(
        &path,
        "*FILE",
        Some("SRVRES3"),
        Some("Own fixture metadata; not native approval"),
    )
    .map_err(invalid)?;
    println!(
        "{}",
        serde_json::json!({"construction":"QGPL/CLCPKG", "metadata_only":true, "bytes":bytes.len()})
    );
    Ok(())
}

#[derive(Parser)]
#[command(about = "Explicit CL-only typed-text fixture; no default daemon or wire activation")]
struct Args {
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    Describe,
    Prepare {
        #[arg(long)]
        root: PathBuf,
    },
    Serve {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        socket: PathBuf,
        #[arg(long)]
        service_id: Option<String>,
        #[arg(long)]
        candidate_ingress: bool,
        /// Fixture-owned pipe only: EOF requests normal Service shutdown.
        #[arg(long)]
        shutdown_stdin: bool,
        #[arg(long)]
        toolchain_config: PathBuf,
    },
}
fn main() -> io::Result<()> {
    let action = Args::parse().action;
    let cooperative = matches!(
        &action,
        Action::Serve {
            shutdown_stdin: true,
            ..
        }
    );
    unsafe {
        libc::umask(0o077);
        if !cooperative {
            libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
            libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
        }
    }
    match action {
        Action::Describe => describe(),
        Action::Prepare { root } => prepare(&root),
        Action::Serve {
            root,
            socket,
            service_id,
            candidate_ingress,
            shutdown_stdin,
            toolchain_config,
        } => {
            if shutdown_stdin {
                std::thread::spawn(|| {
                    use std::io::Read;
                    let mut byte = [0u8; 1];
                    let _ = io::stdin().lock().read(&mut byte);
                    STOP.store(true, Ordering::Release);
                });
            }
            let mut service =
                l400::service::Service::bind(&root, &socket)?.with_toolchain(&toolchain_config)?;
            if let Some(service_id) = service_id {
                let candidate = ReviewedService::rust(REFERENCE.into(), service_id, registry)
                    .map_err(invalid)?;
                service = service.with_reviewed_own_services(
                    ReviewedServices::new(vec![candidate]).map_err(invalid)?,
                )?;
            }
            if candidate_ingress {
                service = service.with_candidate_cl_ingress("QGPL/CLDIRECT")?;
            }
            println!(
                "Linux/400 CLJOB2 fixture runtime ready: {}",
                socket.display()
            );
            service.run(&STOP)
        }
    }
}
