//! Linux/400 bounded class extensions; immutable definitions, never identity overrides.
pub(in crate::service) mod cohort;
mod lifecycle;
#[cfg(test)]
mod namespace_tests;
#[cfg(test)]
mod queue_identity_tests;
mod revisions;
pub(super) mod routing;
use super::super::*;
use crate::{
    auth::{self, L400Authority},
    object,
    scheduler::{DefinitionRef, ExecutionPolicy},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Class {
    version: u32,
    cpu_seconds: u64,
    memory_mb: u64,
    elapsed_seconds: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run_priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous: Option<DefinitionRef>,
}
impl Class {
    fn validate(&self) -> io::Result<()> {
        let elapsed_max = if self.version >= 3 {
            crate::scheduler::execution::MAX_SECONDS
        } else {
            30
        };
        crate::scheduler::priority::validate(self.run_priority)?;
        if !matches!(self.version, 1..=4)
            || (self.version == 4) != self.run_priority.is_some()
            || (self.version == 1 && self.previous.is_some())
            || (self.version == 2 && self.previous.is_none())
            || !(1..=20).contains(&self.cpu_seconds)
            || !(64..=2048).contains(&self.memory_mb)
            || !(1..=elapsed_max).contains(&self.elapsed_seconds)
        {
            return Err(invalid("Unsupported class version or runner limits"));
        }
        if let Some(previous) = &self.previous {
            previous.validate()?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct JobDefinition {
    version: u32,
    pub queue: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    queue_id: Option<String>,
    pub priority: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aging_step: Option<u16>,
    current_library: String,
    library_list: Vec<String>,
    class: DefinitionRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous: Option<DefinitionRef>,
}
fn path(
    session: &Session,
    spec: &str,
    kind: &str,
    authority: L400Authority,
) -> io::Result<PathBuf> {
    path_for(
        &session.context.root,
        &session.context.identity,
        spec,
        kind,
        authority,
    )
}
fn path_for(
    root: &Path,
    identity: &crate::L400Identity,
    spec: &str,
    kind: &str,
    authority: L400Authority,
) -> io::Result<PathBuf> {
    let (lib, name) = spec
        .split_once('/')
        .ok_or_else(|| invalid("Explicit LIB/OBJECT required"))?;
    object::validate_object_name(lib).map_err(invalid)?;
    object::validate_object_name(name).map_err(invalid)?;
    if lib == "QTEMP" {
        return Err(invalid("Definition cannot reference QTEMP"));
    }
    let library = root.join(lib);
    if !fs::symlink_metadata(&library)?.is_dir()
        || object::describe_object(&library).map_err(invalid)?.objtype != "*LIB"
        || !auth::check_authority_for_identity(&library, identity, L400Authority::Use)
            .map_err(invalid)?
    {
        return Err(invalid("Definition library authority denied"));
    }
    let path = library.join(name);
    if kind.is_empty() {
        if !auth::check_authority_for_identity(&library, identity, L400Authority::Change)
            .map_err(invalid)?
        {
            return Err(invalid("Library *CHANGE required"));
        }
        return Ok(path);
    }
    if object::describe_object(&path).map_err(invalid)?.objtype != kind
        || !auth::check_authority_for_identity(&path, identity, authority).map_err(invalid)?
    {
        return Err(invalid("Definition authority/type denied"));
    }
    Ok(path)
}
fn read<T: DeserializeOwned>(
    session: &Session,
    spec: &str,
    kind: &str,
) -> io::Result<(T, DefinitionRef)> {
    let p = path(session, spec, kind, L400Authority::Use)?;
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&p)?;
    let m = f.metadata()?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != unsafe { libc::geteuid() }
        || m.mode() & 0o077 != 0
        || m.len() > 32768
    {
        return Err(invalid("Unsafe definition payload"));
    }
    let mut b = Vec::new();
    use std::io::Read;
    f.take(32769).read_to_end(&mut b)?;
    if b.len() > 32768 {
        return Err(invalid("Definition grew beyond payload limit"));
    }
    let value = serde_json::from_slice(&b).map_err(invalid)?;
    let r = DefinitionRef {
        spec: spec.into(),
        id: String::from_utf8(
            xattr::get(&p, object::L400_ID_ATTR)?
                .ok_or_else(|| invalid("Persistent definition ID required; no inode fallback"))?,
        )
        .map_err(|_| invalid("Invalid definition ID"))?,
        digest: crate::spool::digest(&b),
    };
    r.validate()?;
    Ok((value, r))
}
fn shape(d: &JobDefinition) -> io::Result<()> {
    crate::scheduler::aging::validate_step(d.aging_step)?;
    if !matches!(d.version, 1..=5)
        || (d.version == 4 && d.aging_step.is_none())
        || (d.version < 4 && d.aging_step.is_some())
        || (d.version < 4 && (d.version == 3) != d.previous.is_some())
        || (d.version == 1) != d.queue_id.is_none()
        || d.queue_id.as_ref().is_some_and(|id| !valid_queue_id(id))
        || !(1..=99).contains(&d.priority)
        || d.library_list.is_empty()
        || d.library_list.len() > 249
        || d.library_list
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != d.library_list.len()
    {
        return Err(invalid("Invalid job description"));
    }
    if d.version == 5 {
        crate::scheduler::registry::QualifiedName::parse(&d.queue)?;
    } else {
        object::validate_object_name(&d.queue).map_err(invalid)?;
    }
    for lib in std::iter::once(&d.current_library).chain(d.library_list.iter()) {
        object::validate_object_name(lib).map_err(invalid)?;
        if lib == "QTEMP" {
            return Err(invalid("Initial libraries must be persistent"));
        }
    }
    if let Some(previous) = &d.previous {
        previous.validate()?;
    }
    d.class.validate()
}
fn valid_queue_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_graphic())
}
fn queue_identity(root: &Path, queue: &str) -> io::Result<String> {
    let id = super::catalog_identity(root, queue, "*JOBQ")?;
    if !valid_queue_id(&id) {
        return Err(invalid("Invalid persistent JOBD queue ID"));
    }
    Ok(id)
}
fn libraries(session: &Session, d: &JobDefinition) -> io::Result<()> {
    shape(d)?;
    for lib in std::iter::once(&d.current_library).chain(d.library_list.iter()) {
        object::validate_object_name(lib).map_err(invalid)?;
        if lib == "QTEMP" {
            return Err(invalid("Initial libraries must be persistent"));
        }
        let p = session.context.root.join(lib);
        if !fs::symlink_metadata(&p)?.is_dir()
            || object::describe_object(&p).map_err(invalid)?.objtype != "*LIB"
            || !auth::check_authority_for_identity(
                &p,
                &session.context.identity,
                L400Authority::Use,
            )
            .map_err(invalid)?
        {
            return Err(invalid("Initial library authority denied"));
        }
    }
    super::Manager::authority(session, &d.queue, "*JOBQ", L400Authority::Use)?;
    if let Some(id) = &d.queue_id
        && queue_identity(&session.context.root, &d.queue)? != *id
    {
        return Err(invalid(
            "JOBD default queue identity changed; no replacement adoption",
        ));
    }
    Ok(())
}
fn load(
    session: &Session,
    spec: Option<&str>,
    admitted_legacy: bool,
) -> io::Result<(
    crate::context::ExecutionContext,
    Option<(JobDefinition, ExecutionPolicy)>,
)> {
    let mut ctx = session.context.clone();
    let Some(spec) = spec else {
        return Ok((ctx, None));
    };
    let (d, jobd) = read::<JobDefinition>(session, spec, "*JOBD")?;
    libraries(session, &d)?;
    if d.version == 1 {
        if !admitted_legacy {
            return Err(invalid(
                "Legacy JOBD has no queue ID; new admission requires a new reviewed v2 definition",
            ));
        }
        let binding = session
            .batch_binding
            .as_ref()
            .ok_or_else(|| invalid("Legacy JOBD requires its admitted durable queue binding"))?;
        if !crate::scheduler::registry::canonical_name(&binding.queue)?
            .as_str()
            .eq_ignore_ascii_case(crate::scheduler::registry::canonical_name(&d.queue)?.as_str())
        {
            return Err(invalid(
                "Legacy default queue identity unproved by admitted binding",
            ));
        }
        super::verify_binding(session, binding)?;
    }
    let (c, class) = read::<Class>(session, &d.class.spec, "*CLS")?;
    c.validate()?;
    if class != d.class {
        return Err(invalid("Job description class identity/content changed"));
    }
    let p = ExecutionPolicy {
        jobd,
        class,
        cpu_seconds: c.cpu_seconds,
        memory_mb: c.memory_mb,
        elapsed_seconds: c.elapsed_seconds,
        run_priority: c.run_priority,
        aging_step: d.aging_step,
        routing: None,
    };
    p.validate()?;
    ctx.current_library = d.current_library.clone();
    ctx.library_list = std::iter::once("QTEMP".into())
        .chain(d.library_list.clone())
        .collect();
    Ok((ctx, Some((d, p))))
}
pub(super) fn admission(
    session: &Session,
    spec: Option<&str>,
) -> io::Result<(
    crate::context::ExecutionContext,
    Option<(JobDefinition, ExecutionPolicy)>,
)> {
    load(session, spec, false)
}
pub(super) fn admitted_context(
    session: &Session,
    spec: &str,
) -> io::Result<crate::context::ExecutionContext> {
    load(session, Some(spec), true).map(|(ctx, _)| ctx)
}
pub(in crate::service) fn verify(session: &Session) -> io::Result<()> {
    if let Some(policy) = &session.batch_policy {
        if crate::identity::account_identity(session.peer.uid, session.peer.gid)?
            != session.context.identity
        {
            return Err(invalid("Class peer identity changed"));
        }
        policy.validate()?;
        let (_, d) = load(session, Some(&policy.jobd.spec), true)?;
        let mut expected = d.ok_or_else(|| invalid("Admitted JOBD missing"))?.1;
        if let Some(admitted) = &policy.routing {
            let binding = session
                .batch_binding
                .as_ref()
                .ok_or_else(|| invalid("Routing binding missing"))?;
            let rule = routing::reviewed_rule(session, &admitted.rule.spec)?;
            crate::scheduler::routing::verify_admission(policy, &rule, binding, |_| Ok(()))?;
            expected =
                crate::scheduler::routing::capture(&expected, &rule, binding, &admitted.data)?;
        }
        if expected != *policy {
            return Err(invalid(
                "Admitted definition changed; no replacement adoption",
            ));
        }
    }
    Ok(())
}
/// Conservative dependency scan: v1 JOBD stores queue names, so retain even
/// references that cannot prove a historical ID. Never returns private payload.
fn visit_payloads(
    root: &Path,
    kind: &str,
    mut matched: impl FnMut(&[u8]) -> io::Result<bool>,
) -> io::Result<bool> {
    visit_payload_paths(root, kind, |_, bytes| matched(bytes))
}
fn visit_payload_paths(
    root: &Path,
    kind: &str,
    mut matched: impl FnMut(&Path, &[u8]) -> io::Result<bool>,
) -> io::Result<bool> {
    for library in fs::read_dir(root)? {
        let library = library?;
        let name = library.file_name().to_string_lossy().into_owned();
        if object::validate_object_name(&name).is_err() {
            continue;
        }
        if library.file_type()?.is_symlink() {
            return Err(invalid("Unsafe library alias during dependency scan"));
        }
        if !library.file_type()?.is_dir() {
            continue;
        }
        if object::describe_object(&library.path())
            .map_err(|_| invalid("Invalid catalog during dependency scan"))?
            .objtype
            != "*LIB"
        {
            continue;
        }
        for entry in fs::read_dir(library.path())? {
            let entry = entry?;
            if entry.file_type()?.is_symlink() {
                return Err(invalid("Unsafe catalog alias during dependency scan"));
            }
            if object::describe_object(&entry.path())
                .map_err(|_| invalid("Invalid catalog during dependency scan"))?
                .objtype
                != kind
            {
                continue;
            }
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(entry.path())?;
            let metadata = file.metadata()?;
            if !metadata.is_file()
                || metadata.nlink() != 1
                || metadata.uid() != unsafe { libc::geteuid() }
                || metadata.mode() & 0o077 != 0
                || metadata.len() > 32768
            {
                return Err(invalid("Unsafe catalog definition dependency payload"));
            }
            use std::io::Read;
            let mut bytes = Vec::new();
            file.take(32769).read_to_end(&mut bytes)?;
            if bytes.len() > 32768 {
                return Err(invalid("Oversized catalog definition dependency payload"));
            }
            if matched(&entry.path(), &bytes)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn visit_job_definitions(
    root: &Path,
    mut matched: impl FnMut(&JobDefinition) -> bool,
) -> io::Result<bool> {
    visit_payloads(root, "*JOBD", |bytes| {
        let d: JobDefinition = serde_json::from_slice(bytes)
            .map_err(|_| invalid("Invalid JOBD dependency payload"))?;
        shape(&d).map_err(|_| invalid("Invalid JOBD dependency shape"))?;
        Ok(matched(&d))
    })
}
fn references_previous(root: &Path, target: &DefinitionRef, kind: &str) -> io::Result<bool> {
    if kind == "*JOBD" {
        visit_job_definitions(root, |d| {
            d.previous
                .as_ref()
                .is_some_and(|r| lifecycle::matches(r, target))
        })
    } else {
        visit_payloads(root, "*CLS", |bytes| {
            let c: Class = serde_json::from_slice(bytes)
                .map_err(|_| invalid("Invalid CLS dependency payload"))?;
            c.validate()
                .map_err(|_| invalid("Invalid CLS dependency shape"))?;
            Ok(c.previous
                .as_ref()
                .is_some_and(|r| lifecycle::matches(r, target)))
        })
    }
}

pub(in crate::service) fn references_library(root: &Path, library: &str) -> io::Result<bool> {
    visit_job_definitions(root, |definition| {
        definition.current_library.eq_ignore_ascii_case(library)
            || definition
                .library_list
                .iter()
                .any(|name| name.eq_ignore_ascii_case(library))
    })
}

pub(super) fn references_queue(root: &Path, queue: &str) -> io::Result<bool> {
    let id = queue_identity(root, queue)?;
    let queue = crate::scheduler::registry::canonical_name(queue)?;
    visit_job_definitions(root, |d| {
        crate::scheduler::registry::canonical_name(&d.queue)
            .is_ok_and(|name| name.as_str().eq_ignore_ascii_case(queue.as_str()))
            || d.queue_id.as_deref() == Some(id.as_str())
    })
}

/// Local payload version: explicit library/name needs its own version; legacy
/// producers remain byte/schema compatible. This grants no native-code Approval.
fn jobd_version(queue: &str, aging: Option<u16>, revision: bool) -> u32 {
    if queue.contains('/') {
        5
    } else if aging.is_some() {
        4
    } else if revision {
        3
    } else {
        2
    }
}

/// Resolve the default/override into the snapshot's exact namespace before the
/// existing SBMJOB authority/binding checks. No claim, sequence allocation or I/O.
pub(in crate::service::batch) fn queue_key(
    state: &crate::scheduler::Snapshot,
    explicit: Option<&str>,
    definition: Option<&JobDefinition>,
) -> io::Result<String> {
    if let Some(d) = definition {
        shape(d)?;
        if d.queue_id.is_none() {
            return Err(invalid(
                "Legacy JOBD has no default queue identity for new admission",
            ));
        }
    }
    let selected = explicit.unwrap_or(definition.map_or("QBATCH", |d| d.queue.as_str()));
    // Preserve existing bare CL normalization; explicit qualified names and
    // version5 payloads use the exact contract already defined for Registry.
    let key = crate::scheduler::registry::control_key(state, selected)?;
    if explicit.is_none()
        && let Some(d) = definition
        && state
            .catalog_queues
            .get(&key)
            .is_none_or(|b| Some(&b.queue_id) != d.queue_id.as_ref())
    {
        return Err(invalid(
            "JOBD default differs from registered queue identity",
        ));
    }
    Ok(key)
}

/// Read-only producer used by the real create command before its existing
/// target-authority/publication boundary. No journal, store mutation or dispatch.
fn new_jobd(
    session: &Session,
    fields: &std::collections::BTreeMap<String, String>,
) -> io::Result<JobDefinition> {
    let f = fields;
    let required = |key: &str| {
        f.get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let (c, class) = read::<Class>(session, required("CLS")?, "*CLS")?;
    c.validate()?;
    let queue = f.get("JOBQ").cloned().unwrap_or("QBATCH".into());
    super::Manager::authority(session, &queue, "*JOBQ", L400Authority::Use)?;
    let queue_id = Some(queue_identity(&session.context.root, &queue)?);
    let aging_step = f
        .get("AGESTEP")
        .map(|s| crate::scheduler::aging::parse(s))
        .transpose()?
        .flatten();
    let d = JobDefinition {
        version: jobd_version(&queue, aging_step, false),
        aging_step,
        previous: None,
        queue,
        queue_id,
        priority: f
            .get("JOBPTY")
            .map_or(Ok(50), |s| s.parse().map_err(invalid))?,
        current_library: required("CURLIB")?.clone(),
        library_list: required("INLLIBL")?
            .split_whitespace()
            .map(String::from)
            .collect(),
        class,
    };
    libraries(session, &d)?;
    Ok(d)
}

pub(in crate::service) fn handles(c: &str) -> bool {
    routing::handles(c)
        || matches!(
            c,
            "L400REVCLS"
                | "L400REVJOBD"
                | "L400CRTCLS"
                | "L400DSPCLS"
                | "L400CRTJOBD"
                | "L400DSPJOBD"
                | "L400DSPDEF"
                | "L400DLTCLS"
                | "L400DLTJOBD"
        )
}
pub(in crate::service) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    if routing::handles(&request.command.trim().to_ascii_uppercase()) {
        return routing::command(session, request);
    }
    if revisions::handles(&request.command.trim().to_ascii_uppercase()) {
        return revisions::command(session, request);
    }
    if lifecycle::handles(&request.command.trim().to_ascii_uppercase()) {
        return lifecycle::command(session, request);
    }
    let id = crate::identity::account_identity(session.peer.uid, session.peer.gid)?;
    if id != session.context.identity {
        return Err(invalid("Definition peer identity changed"));
    }
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    if request
        .arguments
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Definition requires keyword parameters"));
    }
    let f = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    let cmd = request.command.trim().to_ascii_uppercase();
    let cls = cmd.ends_with("CLS");
    let create = cmd.starts_with("L400CRT");
    let key = if cls { "CLS" } else { "JOBD" };
    let allowed: &[&str] = match cmd.as_str() {
        "L400CRTCLS" => &["CLS", "CPUSEC", "MEMMB", "TIMEOUT", "RUNPTY"],
        "L400CRTJOBD" => &[
            "JOBD", "CLS", "JOBQ", "JOBPTY", "CURLIB", "INLLIBL", "AGESTEP",
        ],
        _ => &[key],
    };
    if f.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid(
            "Unsupported definition parameter; no USER/owner override",
        ));
    }
    let required = |k: &str| {
        f.get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let spec = required(key)?;
    let bytes = if cls {
        let mut c = if create {
            Class {
                version: 1,
                previous: None,
                run_priority: f
                    .get("RUNPTY")
                    .map(|v| crate::scheduler::priority::parse(v))
                    .transpose()?
                    .flatten(),
                cpu_seconds: f
                    .get("CPUSEC")
                    .map_or(Ok(20), |s| s.parse().map_err(invalid))?,
                memory_mb: f
                    .get("MEMMB")
                    .map_or(Ok(2048), |s| s.parse().map_err(invalid))?,
                elapsed_seconds: f
                    .get("TIMEOUT")
                    .map_or(Ok(30), |s| s.parse().map_err(invalid))?,
            }
        } else {
            read::<Class>(session, spec, "*CLS")?.0
        };
        if create && c.elapsed_seconds > 30 {
            c.version = 3;
        }
        if create && c.run_priority.is_some() {
            c.version = 4;
        }
        c.validate()?;
        serde_json::to_vec(&c)?
    } else {
        let d = if create {
            new_jobd(session, &f)?
        } else {
            read::<JobDefinition>(session, spec, "*JOBD")?.0
        };
        libraries(session, &d)?;
        let (c, class) = read::<Class>(session, &d.class.spec, "*CLS")?;
        c.validate()?;
        if class != d.class {
            return Err(invalid("Referenced class changed"));
        }
        serde_json::to_vec(&d)?
    };
    if create {
        let p = path(session, spec, "", L400Authority::Change)?;
        match fs::symlink_metadata(&p) {
            Ok(_) => return Err(invalid("Definition already exists; no replacement")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        crate::context::with_context(&session.context, || {
            super::super::filesystem::create_catalog_payload(
                &session.context.root,
                &p,
                if cls { "*CLS" } else { "*JOBD" },
                key,
                "Immutable batch definition",
                &bytes,
                &cmd,
            )
        })?;
        return Ok(Response::status(
            "CPF0000",
            "Definition created durably; no jobs started",
        ));
    }
    Ok(Response::status(
        "CPF0000",
        String::from_utf8(bytes).map_err(invalid)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn execute(s: &Session, c: &str, args: &str) -> io::Result<Response> {
        command(
            s,
            &Request {
                version: PROTOCOL_VERSION,
                command: c.into(),
                arguments: crate::cl::tokenize(args).unwrap(),
                structured: true,
            },
        )
    }
    fn setup(s: &Session) {
        execute(
            s,
            "L400CRTCLS",
            "CLS(QGPL/BOUND) CPUSEC(1) MEMMB(64) TIMEOUT(1)",
        )
        .unwrap();
        execute(
            s,
            "L400CRTJOBD",
            "JOBD(QGPL/DESC) CLS(QGPL/BOUND) JOBPTY(7) CURLIB(QSYS) INLLIBL(QSYS QGPL)",
        )
        .unwrap();
    }
    #[test]
    fn extended_class_requires_v3_and_preserves_legacy_and_default_limits() {
        let mut c = Class {
            version: 1,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 30,
            run_priority: None,
            previous: None,
        };
        c.validate().unwrap();
        c.elapsed_seconds = 31;
        assert!(c.validate().is_err());
        c.version = 2;
        c.previous = Some(DefinitionRef {
            spec: "QGPL/OLD".into(),
            id: "old-id".into(),
            digest: "a".repeat(64),
        });
        assert!(c.validate().is_err());
        c.version = 3;
        for seconds in [1, 30, 45, 120] {
            c.elapsed_seconds = seconds;
            c.validate().unwrap();
        }
        for seconds in [0, 121, u64::MAX] {
            c.elapsed_seconds = seconds;
            assert!(c.validate().is_err());
        }
        let (_root, _manager, session) = super::super::tests::fixture();
        let normal = execute(&session, "L400CRTCLS", "CLS(QGPL/DEFAULT)").unwrap();
        assert!(normal.succeeded());
        let normal = read::<Class>(&session, "QGPL/DEFAULT", "*CLS").unwrap().0;
        assert_eq!(normal.version, 1);
        assert_eq!(normal.elapsed_seconds, 30);
        let extended = execute(
            &session,
            "L400CRTCLS",
            "CLS(QGPL/LONGCLS) CPUSEC(1) MEMMB(64) TIMEOUT(45)",
        )
        .unwrap();
        assert!(extended.succeeded());
        let extended = read::<Class>(&session, "QGPL/LONGCLS", "*CLS").unwrap().0;
        assert_eq!(extended.version, 3);
        assert!(extended.previous.is_none());
    }
    #[test]
    fn runtime_priority_requires_class_v4_and_is_captured_with_legacy_inheritance() {
        let (root, m, session) = super::super::tests::fixture();
        for value in ["0", "100", "-1", "bad"] {
            assert!(
                execute(
                    &session,
                    "L400CRTCLS",
                    &format!("CLS(QGPL/BADRUN) RUNPTY({value})")
                )
                .is_err()
            );
            assert!(!root.path().join("QGPL/BADRUN").exists());
        }
        execute(
            &session,
            "L400CRTCLS",
            "CLS(QGPL/RUNCLS) RUNPTY(99) CPUSEC(1) MEMMB(64) TIMEOUT(45)",
        )
        .unwrap();
        let mut c = read::<Class>(&session, "QGPL/RUNCLS", "*CLS").unwrap().0;
        assert_eq!(
            (c.version, c.run_priority, c.elapsed_seconds),
            (4, Some(99), 45)
        );
        for version in [1, 2, 3, 5] {
            c.version = version;
            assert!(c.validate().is_err());
        }
        c.version = 4;
        c.run_priority = None;
        assert!(c.validate().is_err());
        execute(&session, "L400CRTCLS", "CLS(QGPL/INHERIT) RUNPTY(*INHERIT)").unwrap();
        let inherited = read::<Class>(&session, "QGPL/INHERIT", "*CLS").unwrap().0;
        assert_eq!((inherited.version, inherited.run_priority), (1, None));
        execute(
            &session,
            "L400CRTJOBD",
            "JOBD(QGPL/RUNJOBD) CLS(QGPL/RUNCLS) CURLIB(QGPL) INLLIBL(QGPL QSYS)",
        )
        .unwrap();
        let response = super::super::tests::request(
            &m,
            &session,
            "SBMJOB",
            "CMD(CALL PGM(QGPL/TRUE)) JOBD(QGPL/RUNJOBD)",
        )
        .unwrap();
        let number = response
            .message
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap();
        assert_eq!(
            m.store.lock().unwrap().snapshot().unwrap().jobs[&number]
                .policy
                .as_ref()
                .unwrap()
                .run_priority,
            Some(99)
        );
    }

    #[test]
    fn immutable_definitions_apply_defaults_and_pin_identity_content() {
        let (_r, m, s) = super::super::tests::fixture();
        setup(&s);
        let (ctx, d) = admission(&s, Some("QGPL/DESC")).unwrap();
        let (d, p) = d.unwrap();
        assert_eq!(d.priority, 7);
        assert_eq!(ctx.current_library, "QSYS");
        assert_eq!(ctx.library_list, ["QTEMP", "QSYS", "QGPL"]);
        assert_eq!(ctx.identity, s.context.identity);
        assert_eq!(p.cpu_seconds, 1);
        assert!(execute(&s, "L400CRTCLS", "CLS(QGPL/BOUND)").is_err());
        let mut policy_session = Session::create(&m.root, s.peer, None).unwrap();
        policy_session.batch_policy = Some(p);
        verify(&policy_session).unwrap();
        xattr::set(
            m.root.join("QGPL/BOUND"),
            crate::object::L400_ID_ATTR,
            b"replacement",
        )
        .unwrap();
        assert!(verify(&policy_session).is_err());
        assert!(admission(&s, Some("QGPL/DESC")).is_err());
    }
    #[test]
    fn invalid_limits_aliases_identity_overrides_and_revocation_do_not_create_or_admit() {
        let (r, _m, s) = super::super::tests::fixture();
        for args in [
            "CLS(QGPL/BAD) CPUSEC(0)",
            "CLS(QGPL/BAD) MEMMB(2049)",
            "CLS(QGPL/BAD) TIMEOUT(121)",
            "CLS(QTEMP/BAD)",
            "CLS(QGPL/BAD) USER(ROOT)",
            "CLS(QGPL/BAD) FOO",
        ] {
            assert!(execute(&s, "L400CRTCLS", args).is_err());
            assert!(!r.path().join("QGPL/BAD").exists());
        }
        setup(&s);
        assert!(
            execute(
                &s,
                "L400CRTJOBD",
                "JOBD(QGPL/BAD) CLS(QGPL/BOUND) CURLIB(QGPL) INLLIBL(QTEMP QGPL)"
            )
            .is_err()
        );
        let other = Session::create(
            r.path(),
            PeerCredentials {
                pid: std::process::id() as i32,
                uid: 65534,
                gid: 65534,
            },
            None,
        )
        .unwrap();
        for name in ["QGPL", "QSYS/QBATCH", "QGPL/BOUND", "QGPL/DESC"] {
            auth::set_object_authorities(
                &r.path().join(name),
                &[("*PUBLIC".into(), L400Authority::Use)].into(),
            )
            .unwrap();
        }
        admission(&other, Some("QGPL/DESC")).unwrap();
        auth::set_object_authorities(
            &r.path().join("QGPL/BOUND"),
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        assert!(admission(&other, Some("QGPL/DESC")).is_err());
    }
    #[test]
    fn payload_substitution_and_symlinks_fail_closed() {
        let (r, _m, s) = super::super::tests::fixture();
        setup(&s);
        let (_, d) = admission(&s, Some("QGPL/DESC")).unwrap();
        let mut snapshot = Session::create(r.path(), s.peer, None).unwrap();
        snapshot.batch_policy = Some(d.unwrap().1);
        let path = r.path().join("QGPL/BOUND");
        let mut value: Class = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value.cpu_seconds = 2;
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(verify(&snapshot).is_err());
        fs::rename(&path, r.path().join("ORIGINAL")).unwrap();
        std::os::unix::fs::symlink(r.path().join("ORIGINAL"), &path).unwrap();
        assert!(admission(&s, Some("QGPL/DESC")).is_err());
    }
}
