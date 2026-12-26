//! Fixture planner: exercise real request/config transport, never the service.
use l400::{cl, compiler::rpg};
use std::{env, fs, io::Write, path::Path};
fn plan() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 4 {
        return Err("SOURCE CONFIG CL_OPTIONS NEW_PLAN required".into());
    }
    let source = fs::read(&args[0])?;
    let config: rpg::Toolchain = serde_json::from_slice(&fs::read(&args[1])?)?;
    let fields = cl::parse_fields(&args[2])?;
    rpg::validate_options(rpg::COMMAND, &fields)?;
    let descriptor = rpg::descriptor(&fields, &l400::spool::digest(&source))?;
    let mut argv = vec![
        "--input".to_string(),
        "source.rpgle".into(),
        "--output".into(),
        "program".into(),
    ];
    argv.extend(
        config
            .arguments()
            .into_iter()
            .map(|v| v.into_string())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Non UTF8 fixture path")?,
    );
    let plan = serde_json::json!({"compiler":config.compiler,"arguments":argv,"descriptor":descriptor.manifest(),
        "source_sha256":descriptor.source_sha256,"worker_executed":false,"trusted_path_policy_exercised":false});
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(Path::new(&args[3]))?;
    out.write_all(serde_json::to_string_pretty(&plan)?.as_bytes())?;
    Ok(())
}
fn main() {
    if let Err(e) = plan() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
