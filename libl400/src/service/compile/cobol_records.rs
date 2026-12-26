//! Context2 construction input, on the EXISTING authenticated compiler path.
//! Data preparation/revalidation only. No worker, publication, CALL or admission.
use super::{invalid, io};
use crate::service::{
    Session,
    source::{self, compilation::Pinned},
};
use l400_rpg_frontend::cobol_records::{Config, Program};
use std::collections::BTreeMap;
pub(in crate::service) mod entry;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Owner {
    job: String,
    root: std::path::PathBuf,
    qtemp: std::path::PathBuf,
    identity: crate::auth::L400Identity,
    pid: i32,
    uid: u32,
    gid: u32,
}
fn owner(session: &Session) -> Owner {
    Owner {
        job: session.job_id.clone(),
        root: session.context.root.clone(),
        qtemp: session.context.qtemp.clone(),
        identity: session.context.identity.clone(),
        pid: session.peer.pid,
        uid: session.peer.uid,
        gid: session.peer.gid,
    }
}
fn gate(session: &Session) -> io::Result<()> {
    if crate::cancellation::requested() {
        return Err(invalid("Context2 source snapshot cancelled"));
    }
    let current = crate::context::current()
        .ok_or_else(|| invalid("Authenticated compiler execution context required"))?;
    if current.root != session.context.root
        || current.qtemp != session.context.qtemp
        || current.identity != session.context.identity
    {
        return Err(invalid("Compiler context belongs to another session"));
    }
    super::super::command_catalog::authorize_compiled(session, "CRTCBLMOD")
}
pub(super) struct Snapshot {
    owner: Owner,
    main: Pinned,
    config: Pinned,
    bytes: Vec<u8>,
    entry: String,
    contract_sha256: String,
}
impl Snapshot {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
fn qualified(value: &str) -> bool {
    value.split_once('/').is_some_and(|(l, n)| {
        !n.contains('/')
            && crate::object::validate_object_name(l).is_ok()
            && crate::object::validate_object_name(n).is_ok()
    })
}
fn selection<'a>(
    f: &'a BTreeMap<String, String>,
    command: &str,
) -> io::Result<Option<(&'a str, &'a str)>> {
    match (f.get("RCDSRCFILE"), f.get("RCDSRCMBR")) {
        (None, None) => Ok(None),
        (Some(file), Some(member)) => {
            if command != "CRTCBLMOD"
                || [
                    "PGM",
                    "RPTSRCFILE",
                    "RPTSRCMBR",
                    "INCSRCFILE",
                    "INCSRCMBR",
                    "ENTRY",
                ]
                .iter()
                .any(|k| f.contains_key(*k))
                || f.get("SQLPREFIX")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*NONE"))
                || f.get("SRCFMT")
                    .is_some_and(|s| !s.eq_ignore_ascii_case("*FREE"))
                || !qualified(file)
                || crate::object::validate_object_name(member).is_err()
                || !f.get("SRCFILE").is_some_and(|s| qualified(s))
                || !f
                    .get("SRCMBR")
                    .is_some_and(|s| crate::object::validate_object_name(s).is_ok())
            {
                return Err(invalid(
                    "COBRECSQL1 requires free CRTCBLMOD, qualified SRCFILE/RCDSRCFILE, explicit members; no SQLPREFIX/report/includes/program entry",
                ));
            }
            Ok(Some((file, member)))
        }
        _ => Err(invalid("RCDSRCFILE and RCDSRCMBR required together")),
    }
}
pub(super) fn read(
    session: &Session,
    f: &BTreeMap<String, String>,
    command: &str,
    main: &source::CompilationMember,
) -> io::Result<Option<Snapshot>> {
    let Some((file, member)) = selection(f, command)? else {
        return Ok(None);
    };
    gate(session)?;
    let pinned = source::compilation::read(&f["SRCFILE"], &f["SRCMBR"]).map_err(invalid)?;
    if pinned.source != *main {
        return Err(invalid("Main source changed before Context2 capture"));
    }
    let config = source::compilation::read(file, member).map_err(invalid)?;
    if pinned.source.reference == config.source.reference {
        return Err(invalid(
            "Program and Context2 config require distinct members",
        ));
    }
    let c = Config::decode(config.source.content.as_bytes()).map_err(invalid)?;
    if c.version != "COBRECSQL1" {
        return Err(invalid(
            "CRTCBLMOD record profile requires explicit COBRECSQL1/ABI2",
        ));
    }
    let bytes = serde_json::to_vec(&c).map_err(invalid)?;
    let program = Program::compile(&pinned.source.content, c).map_err(invalid)?;
    gate(session)?;
    Ok(Some(Snapshot {
        owner: owner(session),
        main: pinned,
        config,
        bytes,
        entry: program.entry(),
        contract_sha256: crate::spool::digest(program.contract()),
    }))
}
pub(super) fn revalidate(
    session: &Session,
    f: &BTreeMap<String, String>,
    command: &str,
    old: Option<&Snapshot>,
) -> io::Result<()> {
    if let Some(old) = old {
        gate(session)?;
        if old.owner != owner(session) {
            return Err(invalid(
                "Context2 snapshot belongs to another compile session",
            ));
        }
        if selection(f, command)?.is_none() {
            return Err(invalid("Context2 profile disappeared"));
        }
        let main = source::read_for_compilation(&f["SRCFILE"], &f["SRCMBR"]).map_err(invalid)?;
        let now = read(session, f, command, &main)?
            .ok_or_else(|| invalid("Context2 profile disappeared"))?;
        if now.owner != old.owner
            || now.main != old.main
            || now.config != old.config
            || now.bytes != old.bytes
            || now.entry != old.entry
            || now.contract_sha256 != old.contract_sha256
        {
            return Err(invalid(
                "Context2 source/config origin, ownership or revision changed; rebuild explicitly",
            ));
        }
    } else if matches!(command, "CRTCBLMOD" | "CRTCBLPGM") && selection(f, command)?.is_some() {
        return Err(invalid("Missing captured Context2 source"));
    }
    Ok(())
}
pub(super) fn manifest(
    snapshot: Option<&Snapshot>,
    manifest: &mut Option<String>,
) -> io::Result<()> {
    if let Some(s) = snapshot {
        let text = manifest
            .as_mut()
            .ok_or_else(|| invalid("Missing Context2 main provenance"))?;
        text.push_str(&format!("module_context_profile=COBRECSQL1\nmodule_context_abi=2\nmodule_context_entry={}\nmodule_context_program_revision={}\nmodule_context_program_owner_sha256={}\nmodule_context_config_source={}\nmodule_context_config_file_id={}\nmodule_context_config_source_sha256={}\nmodule_context_config_revision={}\nmodule_context_config_owner_sha256={}\nmodule_context_config_sha256={}\nmodule_context_contract_sha256={}\n",s.entry,s.main.revision,s.main.ownership_sha256,s.config.source.reference,s.config.source.file_id,crate::spool::digest(s.config.source.content.as_bytes()),s.config.revision,s.config.ownership_sha256,crate::spool::digest(&s.bytes),s.contract_sha256));
        if text.len() > 3072 {
            return Err(invalid("Context2 input descriptor exceeds3072 bytes"));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
