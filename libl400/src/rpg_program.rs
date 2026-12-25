//! Generated CRTRPGPGM record entry. Same caller transport/transaction; never
//! starts a service, opens a database, retries or cleans up effects on Drop.
use crate::{
    embedded_sql::{InheritedJob, JobDriver, RecordChannel},
    rpg_records::{CallerRecords, Commands, Target},
};
use l400_rpg_frontend::record_program::{Build, NativeBody};
use l400_sql_session::{Session, TransactionState};
use std::{collections::BTreeMap, ffi::OsString};
pub(crate) fn run<C: Commands + ?Sized>(
    build: &Build,
    native: &NativeBody,
    caller: &mut C,
    inputs: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    build.validate_native(native).map_err(|e| e.to_string())?;
    if build.files().iter().any(|f| f.update())
        && caller.state().map_err(|e| e.to_string())? != TransactionState::Active
    {
        return Err(
            "Update RPG program requires caller commitment control; no BEGIN inferred".into(),
        );
    }
    let mut port = CallerRecords::new(caller);
    for (f, config) in build.files().iter().zip(&build.config().files) {
        let (library, file) = config
            .target
            .split_once('/')
            .ok_or("Qualified record target required")?;
        port.open(
            f,
            Target {
                cursor: &config.cursor,
                library,
                file,
                member: &config.member,
            },
        )
        .map_err(|e| e.to_string())?;
    }
    let messages = build
        .execute_native(native, &mut port, inputs)
        .map_err(|e| e.to_string())?;
    // Explicit successful-path program policy only. A failed OPEN/body/CLOSE keeps
    // acknowledged handles/effects; no cleanup/replay/transaction action on Drop.
    for f in build.files() {
        port.close(f.binding().file()).map_err(|e| e.to_string())?;
    }
    Ok(messages)
}
/// One client facade over the already inherited authenticated caller channel.
/// No second physical job/SQL connection, discovery or socket fallback. Not run
/// by isolated tests: those reborrow an existing Session through run().
pub fn run_inherited(
    build: &Build,
    native: &NativeBody,
    args: impl IntoIterator<Item = OsString>,
) -> Result<Vec<String>, String> {
    if std::env::var_os(crate::compiler::ARTIFACT_ONLY_ENV).is_some() {
        return Err("Artifact-only compiler context cannot execute a record program".into());
    }
    build.validate_native(native).map_err(|e| e.to_string())?;
    let inputs = build.arguments(args).map_err(|e| e.to_string())?;
    let channel = RecordChannel::new(InheritedJob::configured().map_err(|e| e.to_string())?);
    let mut session = Session::new(JobDriver::new(channel).map_err(|e| e.to_string())?);
    run(build, native, &mut session, &inputs)
}
