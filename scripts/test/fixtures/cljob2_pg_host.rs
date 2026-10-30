//! Own linked fixture host; no changes to the normal runtime's reviewed set.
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

const REFERENCE: &str = "QGPL/CLPSRV";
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
    if !(0..=4).contains(&mode) || !(0..=3).contains(&count) {
        return Err("Own fixture modes0..4/counts0..3 only; no request sent".into());
    }
    let mut frame = if mode == 2 {
        cl::CallerFrame::new(cl::Scope::new())
    } else {
        context.cl_frame().map_err(|e| e.to_string())?
    };
    frame
        .define("&N", cl::Width::Int4, i64::from(count))
        .map_err(|e| format!("{e:?}"))?;
    let arguments = match mode {
        1 => vec![cl::Argument::Integer(i64::from(count), cl::Width::Int4); 2],
        3 => vec![cl::Argument::Integer(i64::from(count), cl::Width::Int2); 2],
        _ => cl::arguments("&N &N").map_err(|e| format!("{e:?}"))?,
    };
    let target = if mode == 4 {
        "QGPL/CLLIMIT"
    } else {
        "QGPL/CLSTEP"
    };
    context
        .call_cl_with(target, &mut frame, &arguments)
        .map_err(|e| format!("{e:?}"))?;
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
        native_symbol: "own_cljob2_pg_probe_v1".into(),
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
            "CLPSRV".into(),
            "own-cljob2-pg-probe-v1".into(),
            vec![export],
        ),
        resources::profile(vec![]),
        resources::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        include_bytes!("cljob2_pg_host.rs").to_vec(),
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
        "CLPPKG",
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
        serde_json::json!({"construction":"QGPL/CLPPKG", "metadata_only":true, "bytes":bytes.len()})
    );
    Ok(())
}

#[derive(Parser)]
#[command(about = "Explicit own CLJOB2 acceptance fixture; no default runtime activation")]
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
        service_id: String,
        #[arg(long)]
        database_config: Option<PathBuf>,
        #[arg(long)]
        toolchain_config: PathBuf,
    },
}
fn main() -> io::Result<()> {
    unsafe {
        libc::umask(0o077);
        libc::signal(libc::SIGTERM, stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, stop as *const () as libc::sighandler_t);
    }
    match Args::parse().action {
        Action::Describe => describe(),
        Action::Prepare { root } => prepare(&root),
        Action::Serve {
            root,
            socket,
            service_id,
            database_config,
            toolchain_config,
        } => {
            let candidate =
                ReviewedService::rust(REFERENCE.into(), service_id, registry).map_err(invalid)?;
            let mut service =
                l400::service::Service::bind(&root, &socket)?.with_toolchain(&toolchain_config)?;
            if let Some(config) = database_config {
                service = service.with_database(&config)?;
            }
            service = service.with_reviewed_own_services(
                ReviewedServices::new(vec![candidate]).map_err(invalid)?,
            )?;
            println!(
                "Linux/400 CLJOB2 fixture runtime ready: {}",
                socket.display()
            );
            service.run(&STOP)
        }
    }
}
