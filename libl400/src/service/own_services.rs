//! Explicit own reviewed provider and the local context used by the real service
//! request entry. No file/config/client input constructs native Approval.
pub use super::activation::binder::imports::resources::host::admission::Candidate as ReviewedService;
use super::activation::{
    Error,
    binder::{
        Reply,
        imports::{
            Import, Limits, Profile,
            resources::{
                self,
                host::{
                    admission::{Active, Provisioner},
                    lifecycle::Completed,
                },
                mixed,
            },
        },
    },
};
use super::{Session, invalid};
use serde::{Deserialize, Serialize};
use std::{
    io,
    sync::{Arc, RwLock},
};
mod commands;
mod embedding;
pub mod order_adjustment;
pub mod preliminary;
pub use embedding::{ReviewedEmbedding, ScopedReviews};
pub(in crate::service) mod cl_job;
mod data;
mod display;
mod sql;
pub(super) use commands::command;
pub(super) use data::route as data_route;
pub(super) use sql::route as sql_route;

/// Trusted embedding supplies opaque, already reviewed code. Not Deserialize,
/// no path search and no "reviewed" flag. Configuring is not admitting/executing.
pub struct ReviewedServices {
    candidates: Vec<ReviewedService>,
    expected_namespace: Option<(std::path::PathBuf, (u64, u64))>,
}
impl ReviewedServices {
    pub fn new(candidates: Vec<ReviewedService>) -> Result<Self, Error> {
        if candidates.is_empty() || candidates.len() > 8 {
            return Err(Error::Capacity);
        }
        Ok(Self {
            candidates,
            expected_namespace: None,
        })
    }
    pub(super) fn bind(
        self,
        root: &std::path::Path,
        lifetime: &super::lifetime::Lease,
    ) -> io::Result<Arc<Provisioner>> {
        self.bind_scoped(root, None, lifetime)
    }
    fn bind_scoped(
        self,
        root: &std::path::Path,
        runtime: Option<&super::activation::binder::cobol::Runtime>,
        lifetime: &super::lifetime::Lease,
    ) -> io::Result<Arc<Provisioner>> {
        lifetime.check_root(root)?;
        if crate::storage::runtime_lifetime()
            .is_some_and(|current| !current.same_original(lifetime))
        {
            return Err(invalid("Provider belongs to another original scope"));
        }
        for candidate in &self.candidates {
            candidate.check_runtime_owner(runtime).map_err(invalid)?;
        }
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(root)?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(invalid("Own provider requires canonical service root"));
        }
        if self
            .expected_namespace
            .as_ref()
            .is_some_and(|(path, key)| path != root || *key != (m.dev(), m.ino()))
        {
            return Err(invalid("Reviewed set belongs to another catalog namespace"));
        }
        Provisioner::for_root(root.into(), (m.dev(), m.ino()), self.candidates, lifetime)
            .map(Arc::new)
            .map_err(invalid)
    }
}
const MAGIC: &[u8] = b"L400RESOURCEPGM3\n";
pub(super) const ATTRIBUTE: &str = "RSPGM3";
pub(super) const SERVICE_ATTRIBUTE: &str = "SRVRES3";
/// Application entry for the local native service format.
/// Data pins cannot approve code. Execution retains the caller job/SQL context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub program_version: u32,
    pub root: Import,
    pub work: u64,
    pub calls: u32,
    pub depth: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<crate::display_transport::channel::Layout>,
}
impl Program {
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        if self.program_version != 1
            || self.root.alias != "ROOT"
            || !(1..=1_000_000).contains(&self.work)
            || !(1..=4096).contains(&self.calls)
            || !(1..=8).contains(&self.depth)
        {
            return Err(Error::Invalid("Resource application version/budget"));
        }
        if let Some(layout) = &self.display {
            layout
                .plan()
                .map_err(|_| Error::Invalid("Display layout"))?;
        }
        Profile {
            profile_version: 2,
            context: resources::CONTEXT.into(),
            imports: vec![self.root.clone()],
        }
        .bytes()?;
        let mut b = MAGIC.to_vec();
        b.extend(
            serde_json::to_vec(self)
                .map_err(|_| Error::Invalid("Resource application encoding"))?,
        );
        if b.len() > 65536 {
            return Err(Error::Capacity);
        }
        Ok(b)
    }
    pub fn decode(b: &[u8]) -> Result<Self, Error> {
        if b.len() > 65536 || !b.starts_with(MAGIC) {
            return Err(Error::Invalid("Explicit resource3 program format required"));
        }
        let p: Self = serde_json::from_slice(&b[MAGIC.len()..])
            .map_err(|_| Error::Invalid("Resource application schema"))?;
        if p.bytes()? != b {
            return Err(Error::Invalid("Canonical resource application required"));
        }
        Ok(p)
    }
    pub(super) fn from_service(
        reference: String,
        object_id: String,
        bytes: &[u8],
        export: &str,
    ) -> Result<Self, Error> {
        let m = mixed::Manifest::decode(bytes)?;
        let e = m
            .descriptor
            .exports
            .iter()
            .find(|e| e.name == export)
            .cloned()
            .ok_or(Error::Invalid("Export not in resource3 descriptor"))?;
        let p = Self {
            program_version: 1,
            root: Import {
                alias: "ROOT".into(),
                service: reference,
                object_id,
                artifact_sha256: crate::spool::digest(bytes),
                export: e,
            },
            work: 1_000_000,
            calls: 4096,
            depth: 8,
            display: None,
        };
        p.bytes()?;
        Ok(p)
    }
}
/// Lives on the connection/worker thread, not in Send Session or its snapshots.
/// Explicit close at the actual job boundary. No callbacks or SQL from Drop.
#[derive(Default)]
pub(super) struct Job {
    active: Option<Active>,
    embedding: Option<embedding::Bound>,
    provider: Option<Arc<Provisioner>>,
    failed: bool,
    delivery: Option<cl_job::Delivery>,
    delivery_deadline: Option<std::time::Instant>,
    sql: Option<resources::job::Parked>,
    pub(super) display_operations: crate::display_transport::channel::Operations,
    shared_sql: bool,
    sql_scope: Option<u64>,
    sql_aliases: std::collections::BTreeMap<String, l400_sql_session::Cursor>,
}
/// Observation at the actual Resource boundary, not an Ended capability.
/// Session/QTEMP teardown and SQL settlement remain explicitly uncertified.
/// Stored diagnostically only; the worker's conservative settlement is unchanged.
pub(super) struct ResourceCleanup {
    scope_verified: bool,
    session: String,
    uid: u32,
    lifetime: super::lifetime::Lease,
    _had_active_resource: bool,
    _resource_teardown_succeeded: bool,
    _retained_cleanup: bool,
    _sql_settlement_pending: bool,
    _display_poisoned: bool,
    _session_close_pending: bool,
    _qtemp_close_pending: bool,
}
impl ResourceCleanup {
    pub(super) fn diagnostic(
        &self,
        viewer: &Session,
        session_id: &str,
        uid: u32,
    ) -> io::Result<Option<(&'static str, &'static str)>> {
        if !self.scope_verified
            || self.session != session_id
            || self.uid != uid
            || !self.lifetime.same_original(&viewer.lifetime)
        {
            return Ok(None);
        }
        self.lifetime.check()?;
        let resource = if !self._had_active_resource {
            "NO_ACTIVE_RESOURCE_OBSERVED"
        } else if !self._resource_teardown_succeeded {
            "TEARDOWN_FAILURE_OBSERVED"
        } else if self._retained_cleanup {
            "TEARDOWN_RETAINED"
        } else {
            "TEARDOWN_RETURNED_SUCCESS"
        };
        let sql = if self._sql_settlement_pending {
            "SETTLEMENT_UNCERTIFIED"
        } else {
            "NO_SQL_AT_FINISH_BOUNDARY"
        };
        Ok(Some((resource, sql)))
    }
}
fn capture_cleanup_unwind<T>(close: impl FnOnce() -> T) -> io::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(close))
        .map_err(|_| invalid("Resource cleanup unwound; effects uncertain, never replayed"))
}
fn capture_cleanup_with_checks<T>(
    check: impl Fn() -> io::Result<()>,
    close: impl FnOnce() -> T,
) -> io::Result<T> {
    check()?;
    let observation = capture_cleanup_unwind(close)?;
    check()?;
    Ok(observation)
}

/// Non-serializable receipt produced only by the exact Resource owner's close.
pub(in crate::service) struct ClosedNoSql {
    pub(in crate::service) owner: super::activation::Owner,
    pub(in crate::service) mark:
        Arc<super::activation::binder::imports::resources::host::lifecycle::JobMark>,
}
impl Job {
    pub(super) fn close_for_requested_end(
        &mut self,
        session: &Session,
        claim: &crate::scheduler::ending::Claim,
    ) -> io::Result<ClosedNoSql> {
        let control = session
            .control
            .as_ref()
            .ok_or_else(|| invalid("Owned controlled worker required"))?;
        control.permit_resource_cleanup(session, claim)?;
        if self.failed
            || self.sql.is_some()
            || self.sql_scope.is_some()
            || !self.sql_aliases.is_empty()
            || self.embedding.is_some()
            || session.database.is_some()
            || self.display_poisoned()
        {
            return Err(invalid(
                "Controlled cleanup requires an open linked-Rust no-SQL Resource Job",
            ));
        }
        let owner = self
            .active
            .as_ref()
            .ok_or_else(|| invalid("Actual Resource Job absent"))?
            .no_sql_close_owner(session)
            .map_err(invalid)?;
        let mark = session
            .resource_job
            .as_ref()
            .ok_or_else(|| invalid("Resource mark absent"))?
            .clone();
        // Panic containment is not preemption or a timeout. This Job is frozen
        // and never resumed/retried, so an unwind is an uncertain effect, not a
        // recoverable producer error or successful teardown.
        let completed = capture_cleanup_with_checks(
            || control.require_cleanup_opportunity(),
            || self.finish(),
        )?
        .ok_or_else(|| invalid("Resource close did not produce an observation"))?;
        if !completed.teardown.succeeded() || completed.retained.is_some() {
            return Err(invalid(
                "Resource cleanup failed or retained work remains; not replayed",
            ));
        }
        // A callback crossing grace may already have effects; never turn its
        // late return into a cleanup receipt or replay that callback.
        control.permit_resource_cleanup(session, claim)?;
        Ok(ClosedNoSql { owner, mark })
    }

    /// Exactly the existing explicit finish path, once, with observations only.
    /// Never creates a transaction, invokes SQL, or certifies Session/QTEMP close.
    pub(super) fn finish_with_report(
        &mut self,
        session: &Session,
    ) -> (Option<Completed<()>>, ResourceCleanup) {
        let had_active = self.active.is_some() || self.embedding.is_some();
        // A supplied Session is not itself proof that an active Resource belongs
        // to it. Unsupported/SQL/embedding scopes stay diagnostically unknown.
        let scope_verified = self.embedding.is_none()
            && self.sql.is_none()
            && self.sql_scope.is_none()
            && self.sql_aliases.is_empty()
            && session.database.is_none()
            && self
                .active
                .as_ref()
                .is_none_or(|active| active.no_sql_close_owner(session).is_ok());
        let sql_pending = self.sql.is_some()
            || self.sql_scope.is_some()
            || !self.sql_aliases.is_empty()
            || session.database.is_some();
        let display_poisoned = self.display_poisoned();
        let completed = self.finish();
        let report = ResourceCleanup {
            scope_verified,
            session: session.job_id.clone(),
            uid: session.peer.uid,
            lifetime: session.lifetime.clone(),
            _had_active_resource: had_active,
            _resource_teardown_succeeded: had_active
                && completed.as_ref().is_none_or(|c| c.teardown.succeeded()),
            _retained_cleanup: completed.as_ref().is_some_and(|c| c.retained.is_some()),
            _sql_settlement_pending: sql_pending,
            _display_poisoned: display_poisoned,
            _session_close_pending: true,
            _qtemp_close_pending: true,
        };
        (completed, report)
    }

    /// Metadata-only constructor for the already authenticated connection loop.
    pub(super) fn for_channel() -> Self {
        Self {
            shared_sql: true,
            ..Self::default()
        }
    }
    /// Lazy, before the real own-entry dispatch. Metadata/legacy requests do not
    /// initialize libcob. No caller data is passed to the trusted review factory.
    pub(super) fn prepare_embedding(&mut self, session: &mut Session) -> io::Result<()> {
        if self.failed {
            return Err(invalid("Resource job closed; no embedding recreation"));
        }
        if let Some(scope) = &self.embedding {
            let result = scope.verify(session);
            // A cancelled job must not re-enter a previously opened provider
            // after the caller's cancellation scope unwinds. Keep the original
            // error and let the job owner perform the one explicit teardown.
            if result.is_err() && crate::cancellation::requested() {
                self.failed = true;
            }
            return result;
        }
        if session.own_services.is_none()
            && let Some(factory) = session.own_embedding.clone()
        {
            crate::service::activation::binder::imports::resources::host::lifecycle::verify_original(
                &session.lifetime, session,
            ).map_err(invalid)?;
            native_identity(session)?;
            session.resource_owner().map_err(invalid)?;
            // A callback error or unwind may already have effects. Only an
            // accepted Bound clears this; same Job cannot replay the factory.
            self.failed = true;
            let scope = match factory.open(session) {
                Ok(scope) => scope,
                Err(e) => {
                    self.failed = true;
                    return Err(e);
                }
            };
            session.own_services = Some(scope.provider.clone());
            self.embedding = Some(scope);
            self.failed = false;
        }
        Ok(())
    }
    pub(super) fn bound(&self) -> bool {
        self.active.is_some() || self.sql.is_some() || self.failed
    }
    /// Permit only the original, parked SQL job. Active in-process hosts and
    /// resource deliveries cannot lend the job to a broker or a catalog query.
    pub(super) fn check_parked_job(&self, session: &Session) -> io::Result<()> {
        if !self.shared_sql
            || self.failed
            || self.active.is_some()
            || self.embedding.is_some()
            || session.resource_job.is_some()
            || self.delivery.is_some()
        {
            return Err(invalid(
                "Resource job cannot enter legacy ELF/second SQL context",
            ));
        }
        resources::host::lifecycle::verify_original(&session.lifetime, session).map_err(invalid)?;
        let owner = session.resource_owner().map_err(invalid)?;
        let database = session
            .database
            .as_deref()
            .ok_or_else(|| invalid("No caller database"))?;
        self.sql
            .as_ref()
            .ok_or_else(|| invalid("No parked caller SQL facade"))?
            .validate(&owner, database, &session.context.current_library)
            .map_err(invalid)
    }
    pub(super) fn invoke(
        &mut self,
        session: &mut Session,
        program: &Program,
        values: &[String],
        catalog: Arc<RwLock<()>>,
    ) -> io::Result<String> {
        self.invoke_with_display(session, program, values, catalog, None)
    }
    pub(super) fn invoke_with_display(
        &mut self,
        session: &mut Session,
        program: &Program,
        values: &[String],
        catalog: Arc<RwLock<()>>,
        display: Option<&mut dyn resources::Display>,
    ) -> io::Result<String> {
        self.prepare_program(
            session,
            program,
            catalog.clone(),
            display.as_ref().map(|d| d.contract()),
        )?;
        let mut display = display.map(resources::host::lifecycle::ForwardDisplay);
        let refs: Vec<_> = values.iter().map(String::as_str).collect();
        let value = self.active.as_mut().unwrap().enter(session, |v| {
            if !Arc::ptr_eq(v.catalog(), &catalog) {
                return Err(Error::OwnerChanged);
            }
            let (index, _) = v
                .roots()
                .iter()
                .enumerate()
                .find(|(_, r)| {
                    r.reference() == program.root.service
                        && r.object_id() == program.root.object_id
                        && r.digest() == program.root.artifact_sha256
                })
                .ok_or(Error::VersionChanged)?;
            let mut out = vec![0u8; super::activation::MAX_COPY_OUT];
            let n = v.invoke(
                index,
                &program.root.export.name,
                &refs,
                Limits {
                    work: program.work,
                    calls: program.calls,
                    depth: program.depth,
                },
                &mut out,
                display.as_mut().map(|d| d as &mut dyn resources::Display),
            )?;
            let reply: Reply = serde_json::from_slice(&out[..n])
                .map_err(|_| Error::Invalid("Resource reply schema"))?;
            serde_json::to_string(&reply).map_err(|_| Error::Invalid("Resource reply encoding"))
        });
        native_identity(session)?;
        value.map_err(invalid)
    }
    fn prepare_program(
        &mut self,
        session: &mut Session,
        program: &Program,
        catalog: Arc<RwLock<()>>,
        display: Option<&resources::DisplayContract>,
    ) -> io::Result<()> {
        program.bytes().map_err(invalid)?;
        self.prepare_embedding(session)?;
        native_identity(session)?;
        if self.failed {
            return Err(invalid("Resource job unusable; no recreation"));
        }
        let provider = session
            .own_services
            .clone()
            .ok_or_else(|| invalid("No explicitly reviewed own provider configured"))?;
        if !provider.contains(&program.root.service) {
            return Err(invalid(
                "Program has no reviewed own service; no legacy fallback",
            ));
        }
        if self
            .provider
            .as_ref()
            .is_some_and(|p| !Arc::ptr_eq(p, &provider))
        {
            return Err(invalid("Resource job provider changed; no adoption"));
        }
        if display.is_none() {
            provider.check_pin(&program.root).map_err(invalid)?;
        } else {
            provider
                .check_pin_with_display(&program.root, display)
                .map_err(invalid)?;
        }
        if self.active.is_none() {
            if let Some(sql) = self.sql.as_ref() {
                sql.validate(
                    &session.resource_owner().map_err(invalid)?,
                    session
                        .database
                        .as_deref()
                        .ok_or_else(|| invalid("Resource SQL port unavailable"))?,
                    &session.context.current_library,
                )
                .map_err(invalid)?;
            }
            self.active = Some(
                provider
                    .start_with_sql(
                        session,
                        &program.root.service,
                        catalog.clone(),
                        &mut self.sql,
                    )
                    .map_err(|e| invalid(format!("{}; teardown {:?}", e.error, e.teardown)))?,
            );
        }
        self.provider = Some(provider);
        Ok(())
    }
    pub(super) fn invoke_cl_request(
        &mut self,
        session: &mut Session,
        program: &Program,
        request: &super::Request,
        selected: cl_job::Selected,
        catalog: Arc<RwLock<()>>,
    ) -> io::Result<super::Response> {
        self.prepare_program(session, program, catalog.clone(), None)?;
        let response = self
            .active
            .as_mut()
            .unwrap()
            .enter(session, |view| {
                if !Arc::ptr_eq(view.catalog(), &catalog) {
                    return Err(Error::OwnerChanged);
                }
                let (index, _) = view
                    .roots()
                    .iter()
                    .enumerate()
                    .find(|(_, root)| {
                        root.reference() == program.root.service
                            && root.object_id() == program.root.object_id
                            && root.digest() == program.root.artifact_sha256
                    })
                    .ok_or(Error::VersionChanged)?;
                view.respond_cl_request(
                    index,
                    &program.root.export.name,
                    Limits {
                        work: program.work,
                        calls: program.calls,
                        depth: program.depth,
                    },
                    request,
                    selected,
                )
            })
            .map_err(invalid)?;
        native_identity(session)?;
        Ok(response)
    }
    pub(in crate::service) fn take_cl_delivery_deadline(&mut self) -> Option<std::time::Instant> {
        self.delivery_deadline.take()
    }
    pub(in crate::service) fn verify_cl_delivery(
        &mut self,
        session: &mut Session,
        catalog: &RwLock<()>,
        guard: Option<&super::KernelGuard>,
        response: &mut super::Response,
    ) {
        if let Some(pin) = self.delivery.take() {
            let result = pin.verify(self, session, catalog, guard);
            if let Err(error) = result {
                *response = super::call::completion(Err(error));
            }
        }
    }
    pub(super) fn with_sql<R>(
        &mut self,
        session: &mut Session,
        body: impl FnOnce(
            &mut l400_sql_session::Session<
                crate::embedded_sql::JobDriver<resources::job::BorrowedJob<'_>>,
            >,
        ) -> Result<R, Error>,
    ) -> Result<R, Error> {
        if self.failed {
            return Err(Error::Closed);
        }
        if let Some(active) = self.active.as_mut() {
            return active.enter(session, |v| v.with_sql(body));
        }
        if session.resource_job.is_some() {
            return Err(Error::OwnerChanged);
        }
        let owner = session.resource_owner()?;
        if self.sql.is_none() {
            self.sql = Some(session.borrow_resource_sql(&owner)?.park()?);
        }
        let job = session.database.as_deref_mut().ok_or(Error::Unavailable)?;
        let parked = self.sql.as_mut().ok_or(Error::Unavailable)?;
        parked.validate(&owner, job, &session.context.current_library)?;
        parked.with_job(&owner, job, body)
    }
    pub(super) fn change_context(
        &mut self,
        session: &mut Session,
        next: crate::context::ExecutionContext,
    ) -> Result<(), Error> {
        if self.failed {
            return Err(Error::Closed);
        }
        if let Some(active) = self.active.as_mut() {
            return active.enter(session, |v| v.change_context(next));
        }
        if session.resource_job.is_some() {
            return Err(Error::OwnerChanged);
        }
        if let Some(parked) = self.sql.as_mut() {
            let owner = session.resource_owner()?;
            let job = session.database.as_deref_mut().ok_or(Error::Unavailable)?;
            parked.change_library(
                &owner,
                job,
                &session.context.current_library,
                &next.current_library,
            )?;
        }
        session.library_use.update(&next);
        session.context = next;
        Ok(())
    }
    pub(super) fn display_poisoned(&self) -> bool {
        self.display_operations.is_poisoned()
    }
    pub(super) fn finish(&mut self) -> Option<Completed<()>> {
        self.failed = true;
        let mut completed = self.active.take().map(|a| a.complete(Ok(())));
        if let Some(scope) = self.embedding.take() {
            let clean = completed.as_ref().is_none_or(|c| c.teardown.succeeded());
            let close = match completed.as_mut().and_then(|c| c.retained.as_mut()) {
                Some(pending) => scope.retain(pending),
                None => scope.finish(clean),
            };
            if let Err(e) = close {
                let c = completed.get_or_insert_with(|| Completed {
                    value: Ok(()),
                    teardown: Default::default(),
                    retained: None,
                });
                c.teardown
                    .errors
                    .push(format!("Embedding/libcob closure, not retried: {e}"));
            }
        }
        completed
    }
}
/// Existing command/object gates precede lazy native runtime initialization for
/// administrative admission; the actual command revalidates again afterward.
pub(super) fn prepare_admission_embedding(
    job: &mut Job,
    session: &mut Session,
    request: &super::Request,
    catalog: &RwLock<()>,
    guard: Option<&super::KernelGuard>,
) -> io::Result<Option<Arc<Provisioner>>> {
    if session.own_embedding.is_none()
        || session.own_services.is_some()
        || !request.command.eq_ignore_ascii_case("L400BNDSRV")
    {
        return Ok(None);
    }
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    if !fields
        .get("ACTION")
        .is_some_and(|a| a.eq_ignore_ascii_case("*ADMIT") || a.eq_ignore_ascii_case("*REVOKE"))
    {
        return Ok(None);
    }
    {
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy before embedding admission"))?;
        if let Some(g) = guard {
            g.check()?;
        }
        if super::filesystem::pending(&session.context.root)? {
            return Err(invalid("Catalog pending; embedding not started"));
        }
        super::command_catalog::authorize_compiled(session, "L400BNDSRV")?;
        let reference = fields
            .get("SRVPGM")
            .ok_or_else(|| invalid("SRVPGM required"))?;
        let path = super::service_program::path(session, reference)?;
        super::service_program::allowed(
            session,
            &path,
            crate::auth::L400Authority::All,
            crate::auth_granular::Operation::Admin,
        )?;
        super::service_program::capture(session, &path, "*SRVPGM", SERVICE_ATTRIBUTE)?;
    }
    if let Some(factory) = session.own_embedding.as_ref()
        && let Some(provider) = factory.metadata_provider(session)?
    {
        return Ok(Some(provider));
    }
    job.prepare_embedding(session)?;
    Ok(None)
}

/// In-process native code must not silently inherit another principal's OS
/// credentials. No setuid/setgid/initgroups, privilege adoption or host change.
/// Native review remains responsible for ambient process capabilities and code;
/// matching these credentials is not a sandbox or a memory-safety proof.
pub(super) fn native_identity(session: &Session) -> io::Result<()> {
    let (mut ruid, mut euid, mut suid) = (0, 0, 0);
    let (mut rgid, mut egid, mut sgid) = (0, 0, 0);
    // SAFETY: valid initialized output pointers, read-only credential queries.
    if unsafe { libc::getresuid(&mut ruid, &mut euid, &mut suid) } != 0
        || unsafe { libc::getresgid(&mut rgid, &mut egid, &mut sgid) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    if [ruid, euid, suid].iter().any(|u| *u != session.peer.uid)
        || [rgid, egid, sgid].iter().any(|g| *g != session.peer.gid)
    {
        return Err(invalid(
            "Own in-process native entry requires matching real/effective/saved caller credentials; no adoption",
        ));
    }
    // SAFETY: size0 probes only; second call is bounded by allocated gid_t slots.
    let n = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    if !(0..=65536).contains(&n) {
        return Err(invalid(
            "Native process group inventory unavailable/bounded",
        ));
    }
    let mut groups = vec![0; n as usize];
    if unsafe { libc::getgroups(n, groups.as_mut_ptr()) } != n {
        return Err(invalid("Native process groups changed/unavailable"));
    }
    groups.push(egid);
    groups.sort_unstable();
    groups.dedup();
    let mut expected = session.context.identity.group_ids.clone();
    expected.push(session.peer.gid);
    expected.sort_unstable();
    expected.dedup();
    if groups != expected {
        return Err(invalid(
            "Own native caller/process supplementary groups differ; no adoption",
        ));
    }
    Ok(())
}
/// Active facade must remain the sole SQL/transaction owner. Metadata-only
/// queries and admission epochs are safe; publication may query the data engine.
pub(super) fn allowed_while_bound(request: &super::Request) -> bool {
    let name = request.command.trim().to_ascii_uppercase();
    if crate::embedded_sql::commands::handles(&name)
        || data::context_command(&name)
        || crate::cmd::application_command(&name).is_some()
    {
        return true;
    }
    match name.as_str() {
        "CALL" | "DSPSRVPGM" | "DSPPGM" | "RUNSQL" | "SESSION" | "STRCMTCTL" | "COMMIT"
        | "ROLLBACK" => true,
        "L400BNDSRV" => crate::cl::parse_fields(&request.arguments.join(" "))
            .ok()
            .is_some_and(|f| {
                ["*CHECK", "*ADMIT", "*REVOKE"].contains(
                    &f.get("ACTION")
                        .map_or("*CHECK", String::as_str)
                        .to_ascii_uppercase()
                        .as_str(),
                )
            }),
        _ => false,
    }
}
/// Safe catalog selection before the legacy ELF path. A known resource program
/// always returns Some(Result): unavailable/invalid must never run as an ELF.
pub(super) struct SelectedProgram {
    pub path: std::path::PathBuf,
    pub object_id: String,
    pub bytes: Vec<u8>,
    pub program: Program,
    pub values: Vec<String>,
}
pub(super) fn select(
    session: &Session,
    arguments: &[String],
) -> io::Result<Option<SelectedProgram>> {
    use std::os::unix::fs::OpenOptionsExt;
    use xattr::FileExt;
    let (name, lib, values) = super::call::parameters(arguments)?;
    let path = crate::context::with_context(&session.context, || {
        crate::object::resolve_typed_object_path(
            &session.context.root,
            &name,
            lib.as_deref(),
            "*PGM",
        )
    })
    .map_err(invalid)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    if file.get_xattr(crate::object::L400_OBJATTR_ATTR)?.as_deref() != Some(ATTRIBUTE.as_bytes()) {
        return Ok(None);
    }
    let bytes = super::service_program::capture(session, &path, "*PGM", ATTRIBUTE)?;
    super::service_program::allowed(
        session,
        &path,
        crate::auth::L400Authority::Use,
        crate::auth_granular::Operation::Execute,
    )?;
    let p = Program::decode(&bytes).map_err(invalid)?;
    let id = super::filesystem::object_id(&path)?;
    let from_handle = file
        .get_xattr(crate::object::L400_ID_ATTR)?
        .ok_or_else(|| invalid("Resource program OBJID missing"))?;
    if id.as_bytes() != from_handle {
        return Err(invalid("Resource program changed during selection"));
    }
    Ok(Some(SelectedProgram {
        path,
        object_id: id,
        bytes,
        program: p,
        values,
    }))
}
pub(super) fn execute_call(
    job: &mut Job,
    session: &mut Session,
    arguments: &[String],
    catalog: &RwLock<()>,
    guard: Option<&super::KernelGuard>,
    channel: Option<&mut dyn crate::display_transport::channel::Duplex>,
) -> Option<io::Result<String>> {
    if let Some(result) = cl_job::execute_call(job, session, arguments, catalog, guard) {
        return Some(result);
    }
    let selected = (|| {
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy before resource program selection"))?;
        if let Some(g) = guard {
            g.check()?;
        }
        if super::filesystem::pending(&session.context.root)? {
            return Err(invalid("Catalog pending; resource entry not executed"));
        }
        select(session, arguments)
    })();
    let selected = match selected {
        Ok(None) => {
            if display::requested(arguments).unwrap_or(true) {
                return Some(Err(invalid(
                    "Channel DSPF requires explicit resource3 application; no legacy handoff",
                )));
            }
            return if job.bound() || session.resource_job.is_some() {
                // Explicit same-job dispatch, never a second Session/connection.
                Some(super::call::execute_with_resources(
                    session, arguments, catalog, guard, job,
                ))
            } else {
                None
            };
        }
        Err(e) => return Some(Err(e)),
        Ok(Some(s)) => s,
    };
    Some((|| {
        let SelectedProgram {
            path,
            object_id: id,
            bytes,
            program: p,
            values,
        } = selected;
        let shared = session
            .writer_catalog
            .clone()
            .ok_or_else(|| invalid("Resource entry requires actual job catalog Arc"))?;
        if !std::ptr::eq(catalog, shared.as_ref()) {
            return Err(invalid("Resource entry catalog mismatch"));
        }
        super::command_catalog::authorize_compiled(session, "CALL")?;
        super::batch::definitions::verify(session)?;
        if let Some(binding) = &session.batch_binding {
            super::batch::verify_binding(session, binding)?;
        }
        job.prepare_embedding(session)?;
        let result = display::invoke(job, session, &p, &values, shared, arguments, channel)?;
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("Catalog busy at resource program acceptance"))?;
        if super::service_program::capture(session, &path, "*PGM", ATTRIBUTE)? != bytes
            || super::filesystem::object_id(&path)? != id
        {
            return Err(invalid("Resource program replaced before acceptance"));
        }
        super::service_program::allowed(
            session,
            &path,
            crate::auth::L400Authority::Use,
            crate::auth_granular::Operation::Execute,
        )?;
        Ok(result)
    })())
}

#[cfg(test)]
mod controlled_cleanup_review_tests {
    #[test]
    fn cleanup_unwind_is_uncertain_and_not_retried_by_capture() {
        let calls = std::cell::Cell::new(0);
        let result: std::io::Result<()> = super::capture_cleanup_with_checks(
            || Ok(()),
            || {
                calls.set(calls.get() + 1);
                panic!("synthetic disposal unwind");
            },
        );
        assert!(result.is_err());
        assert_eq!(calls.get(), 1);
        // This proves panic containment only, not callback preemption or a real
        // Resource lifecycle. Blocking destructors remain an explicit open gate.
    }
    #[test]
    fn policy_rejection_before_disposal_never_calls_the_callback() {
        let calls = std::cell::Cell::new(0);
        let result = super::capture_cleanup_with_checks(
            || Err(std::io::Error::other("expired before callback")),
            || {
                calls.set(calls.get() + 1);
                7u32
            },
        );
        assert!(result.is_err());
        assert_eq!(calls.get(), 0);
    }
    #[test]
    fn policy_rejection_after_disposal_never_returns_a_success_observation() {
        let permitted = std::cell::Cell::new(true);
        let calls = std::cell::Cell::new(0);
        let checks = std::cell::Cell::new(0);
        let result = super::capture_cleanup_with_checks(
            || {
                checks.set(checks.get() + 1);
                if permitted.get() {
                    Ok(())
                } else {
                    Err(std::io::Error::other("expired during callback"))
                }
            },
            || {
                calls.set(calls.get() + 1);
                permitted.set(false);
                7u32
            },
        );
        assert!(result.is_err());
        assert_eq!(checks.get(), 2);
        assert_eq!(calls.get(), 1);
        // Policy-wrapper semantics only, not a fabricated Resource/Owner receipt.
    }
}
