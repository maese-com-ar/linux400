//! Explicit same-thread job lifetime. No command/socket dispatcher or installed
//! activation: the existing authenticated host supplies reviewed live code and
//! runs its job body through this scoped API, then tears it down exactly once.
#![allow(dead_code)] // Compiled installed-host hooks; activation not enabled here.
use super::super::job::Parked;
use super::*;
use crate::service::activation::binder::image::resources as images;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct JobMark {
    terminal: AtomicBool,
}
struct InvocationUnwind<'a>(&'a AtomicBool, bool);
impl Drop for InvocationUnwind<'_> {
    fn drop(&mut self) {
        if !self.1 {
            self.0.store(true, Ordering::Release);
        }
    }
}
enum Code {
    Rust,
    LinkedContext2,
    C(images::Image),
    Rpg(images::rpg::Image),
    Cobol(images::cobol::Image),
}
impl Code {
    fn close(&self) -> Result<(), Error> {
        match self {
            Self::Rust | Self::LinkedContext2 => Ok(()),
            Self::C(i) => i.close(),
            Self::Rpg(i) => i.close(),
            Self::Cobol(i) => i.close(),
        }
    }
}
/// Code ownership comes from linked Rust or an already approved Image value,
/// never catalog bytes, a supplied digest, boolean, or implicit symbol lookup.
pub(in crate::service) struct Registration {
    reference: String,
    object_id: String,
    registry: Registry<mixed::State>,
    code: Code,
}
impl Registration {
    pub(in crate::service) fn rust(
        reference: String,
        object_id: String,
        registry: Registry<mixed::State>,
    ) -> Result<Self, Error> {
        if mixed::Manifest::decode(&registry.artifact()?)?.language != mixed::Language::Rust {
            return Err(Error::Invalid(
                "Rust provenance requires linked Rust carrier",
            ));
        }
        Ok(Self {
            reference,
            object_id,
            registry,
            code: Code::Rust,
        })
    }
    pub(in crate::service) fn linked_context2(
        reference: String,
        object_id: String,
        linked: super::super::cobol_records::Linked,
    ) -> Result<Self, Error> {
        Ok(Self {
            reference,
            object_id,
            registry: linked.into_registry(),
            code: Code::LinkedContext2,
        })
    }

    pub(in crate::service) fn c(
        reference: String,
        object_id: String,
        image: images::Image,
    ) -> Result<Self, Error> {
        Ok(Self {
            reference,
            object_id,
            registry: image.mixed_registry()?,
            code: Code::C(image),
        })
    }
    pub(in crate::service) fn rpg(
        reference: String,
        object_id: String,
        image: images::rpg::Image,
    ) -> Result<Self, Error> {
        Ok(Self {
            reference,
            object_id,
            registry: image.mixed_registry()?,
            code: Code::Rpg(image),
        })
    }
    pub(in crate::service) fn cobol(
        reference: String,
        object_id: String,
        image: images::cobol::Image,
    ) -> Result<Self, Error> {
        Ok(Self {
            reference,
            object_id,
            registry: image.mixed_registry()?,
            code: Code::Cobol(image),
        })
    }
}
#[derive(Default, Debug)]
pub(in crate::service) struct Teardown {
    pub states_attempted: usize,
    pub images_attempted: usize,
    pub errors: Vec<String>,
}
impl Teardown {
    pub(in crate::service) fn succeeded(&self) -> bool {
        self.errors.is_empty()
    }
}
pub(in crate::service) struct Completed<R> {
    pub value: Result<R, Error>,
    pub teardown: Teardown,
    pub retained: Option<Retained>,
}
pub(in crate::service) struct StartFailure {
    pub error: Error,
    pub teardown: Teardown,
}
fn close_codes(codes: &[Code], report: &mut Teardown) {
    for code in codes {
        if !matches!(code, Code::Rust | Code::LinkedContext2) {
            report.images_attempted += 1;
        }
        if let Err(e) = code.close() {
            report.errors.push(format!("image close: {e}"));
        }
    }
}
pub(in crate::service) fn retire(registrations: Vec<Registration>) -> Teardown {
    let codes: Vec<_> = registrations.into_iter().map(|r| r.code).collect();
    let mut report = Teardown::default();
    close_codes(&codes, &mut report);
    report
}
/// Not Send: Host owns native residences/libcob leases. Session stores only the
/// Send identity marker; snapshots do not inherit code, facade, or native state.
pub(in crate::service) struct Retained {
    // Drop an optional retained runtime before JobContext's last original lease.
    runtime: Option<crate::service::activation::binder::cobol::Runtime>,
    context: JobContext,
}
impl Retained {
    pub(in crate::service) fn matches_original_owner(
        &self,
        owner: &Owner,
        lifetime: &crate::service::lifetime::Lease,
    ) -> bool {
        &self.context.owner == owner && self.context.lifetime.same_original(lifetime)
    }
    /// Explicit retry only of a known Busy residence drain. Once disposal/image
    /// close was attempted, finished forbids replay of any foreign callback.
    pub(in crate::service) fn finish_pending(&mut self) -> Teardown {
        let mut report = self.context.finish();
        if report.succeeded()
            && let Some(runtime) = self.runtime.as_mut()
        {
            match runtime.close() {
                Ok(()) => {
                    self.runtime.take();
                }
                Err(e) => report
                    .errors
                    .push(format!("Retained libcob close failed, not replayed: {e}")),
            }
        }
        report
    }
    pub(in crate::service) fn retain_runtime(
        &mut self,
        runtime: crate::service::activation::binder::cobol::Runtime,
    ) -> Result<(), Error> {
        if self.runtime.is_some() {
            return Err(Error::Invalid("Retained runtime owner already present"));
        }
        self.runtime = Some(runtime);
        Ok(())
    }
}
struct JobContext {
    host: Host,
    job: Job<mixed::State>,
    owner: Owner,
    sql: Option<Parked>,
    library: String,
    codes: Vec<Code>,
    mark: Arc<JobMark>,
    finished: bool,
    // Keep the original root lock until all host/state/code fields are destroyed.
    lifetime: crate::service::lifetime::Lease,
}
impl Drop for JobContext {
    fn drop(&mut self) {
        if !self.finished {
            self.mark.terminal.store(true, Ordering::Release);
            if let Some(sql) = self.sql.as_ref() {
                sql.poison();
            }
        }
        // No foreign calls, SQL cleanup, waits or recovery in Drop. An abandoned
        // context is unusable; explicit normal teardown below is the only close.
    }
}
// An authenticated Session supplies a real original lease, never a path-based
// reconstruction. A foreign ambient original must not be silently replaced.
pub(in crate::service) fn verify_original(
    lifetime: &crate::service::lifetime::Lease,
    session: &crate::service::Session,
) -> Result<(), Error> {
    lifetime.check_root(&session.context.root)?;
    if !lifetime.same_original(&session.lifetime) {
        return Err(Error::OwnerChanged);
    }
    if let Some(current) = crate::storage::runtime_lifetime() {
        if !lifetime.same_original(&current) {
            return Err(Error::OwnerChanged);
        }
        if let Some(context) = crate::context::current()
            && (context.root != session.context.root
                || context.identity != session.context.identity
                || context.qtemp != session.context.qtemp
                || context.current_library != session.context.current_library
                || context.library_list != session.context.library_list)
        {
            return Err(Error::OwnerChanged);
        }
    }
    Ok(())
}
impl JobContext {
    fn finish(&mut self) -> Teardown {
        let mut report = Teardown::default();
        if self.finished {
            report
                .errors
                .push("Job already finished; teardown not repeated".into());
            return report;
        }
        // A busy close has not run native disposal; caller retains this context.
        let states = match self.host.binder.close(&self.owner, &self.job) {
            Ok(s) => s,
            Err(e) => {
                report.errors.push(format!("residence close: {e}"));
                return report;
            }
        };
        self.finished = true;
        self.mark.terminal.store(true, Ordering::Release);
        for state in states {
            report.states_attempted += 1;
            if let Err(e) = state.dispose() {
                report
                    .errors
                    .push(format!("state disposal (not replayed): {e}"));
            }
        }
        close_codes(&self.codes, &mut report);
        report
    }
    fn verify(&self, session: &crate::service::Session) -> Result<(), Error> {
        verify_original(&self.lifetime, session)?;
        if self.library != session.context.current_library
            || self
                .sql
                .as_ref()
                .is_some_and(|sql| !sql.library_matches(&session.context.current_library))
            || self.sql.is_none() && session.database.is_some()
        {
            return Err(Error::OwnerChanged);
        }
        if self.finished || self.mark.terminal.load(Ordering::Acquire) {
            return Err(Error::Closed);
        }
        if session
            .writer_catalog
            .as_ref()
            .is_some_and(|c| !Arc::ptr_eq(c, &self.host.catalog))
        {
            return Err(Error::OwnerChanged);
        }
        if !session
            .resource_job
            .as_ref()
            .is_some_and(|m| Arc::ptr_eq(m, &self.mark))
            || session.resource_owner()? != self.owner
        {
            return Err(Error::OwnerChanged);
        }
        Ok(())
    }
}
/// Only sanctioned operations are exposed while the context owns the job body.
/// The full Session (including its other SQL command paths) is mutably borrowed,
/// so caller SQL and nested services use the same exact facade here.
pub(in crate::service) struct JobView<'a> {
    session: &'a mut crate::service::Session,
    context: &'a mut JobContext,
}
// Reborrow the same sealed capability with the short attached-transport lifetime.
// No new transport, ownership adoption, events or duplicate completion.
pub(in crate::service) struct ForwardDisplay<'a>(pub(in crate::service) &'a mut (dyn Display + 'a));
impl super::super::sealed::Display for ForwardDisplay<'_> {}
impl Display for ForwardDisplay<'_> {
    fn contract(&self) -> &DisplayContract {
        self.0.contract()
    }
    fn owner(&self) -> &crate::display_exchange::Owner {
        self.0.owner()
    }
    fn run(
        &mut self,
        data: &mut crate::display_exchange::ProgramData,
        validator: &mut dyn FnMut(
            &l400_dspf::Submission,
        )
            -> Result<Vec<l400_dspf::FieldError>, l400_dspf::DisplayError>,
    ) -> Result<crate::display_exchange::Completion, crate::display_exchange::Error> {
        self.0.run(data, validator)
    }
}
impl JobView<'_> {
    pub(in crate::service) fn roots(&self) -> &[Root] {
        self.context.host.roots()
    }
    pub(in crate::service) fn catalog(&self) -> &Arc<RwLock<()>> {
        &self.context.host.catalog
    }
    pub(in crate::service) fn change_context(
        &mut self,
        next: crate::context::ExecutionContext,
    ) -> Result<(), Error> {
        self.context.verify(self.session)?;
        let job = self
            .session
            .database
            .as_deref_mut()
            .ok_or(Error::Unavailable)?;
        self.context
            .sql
            .as_mut()
            .ok_or(Error::Unavailable)?
            .change_library(
                &self.context.owner,
                job,
                &self.session.context.current_library,
                &next.current_library,
            )?;
        let previous = self.session.context.clone();
        self.context.library = next.current_library.clone();
        self.session.library_use.update(&next);
        self.session.context = next;
        // Keep the entry's authenticated ambient scope current after a genuine
        // library transition. Failure is partial/uncertain, never rollback.
        crate::context::update_scoped_context(&previous, &self.session.context)?;
        self.context.verify(self.session)
    }
    pub(in crate::service) fn with_sql<R>(
        &mut self,
        body: impl FnOnce(
            &mut Session<crate::embedded_sql::JobDriver<super::super::job::BorrowedJob<'_>>>,
        ) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.context.verify(self.session)?;
        let job = self
            .session
            .database
            .as_deref_mut()
            .ok_or(Error::Unavailable)?;
        let result = self
            .context
            .sql
            .as_mut()
            .ok_or(Error::Unavailable)?
            .with_job(&self.context.owner, job, body);
        self.context.verify(self.session)?;
        result
    }
    /// Trusted host body may run typed RPG record programs over this exact
    /// caller facade. Handles are explicitly opened/closed by the body; returning
    /// performs no cursor cleanup, commit, reconnection or installed dispatch.
    pub(in crate::service) fn with_rpg_records<R>(
        &mut self,
        body: impl FnOnce(
            &mut crate::rpg_records::CallerRecords<
                '_,
                Session<crate::embedded_sql::JobDriver<super::super::job::BorrowedJob<'_>>>,
            >,
        ) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.with_sql(|sql| body(&mut crate::rpg_records::CallerRecords::new(sql)))
    }
    pub(in crate::service) fn respond_cl_request(
        &mut self,
        index: usize,
        export: &str,
        limits: Limits,
        request: &crate::service::Request,
        selected: crate::service::own_services::cl_job::Selected,
    ) -> Result<crate::service::Response, Error> {
        self.context.verify(self.session)?;
        if self.context.sql.is_some() || self.session.database.is_some() {
            return Err(Error::Invalid("Direct candidate CL has no SQL port"));
        }
        let root = self
            .context
            .host
            .roots
            .get(index)
            .ok_or(Error::Invalid("Unknown admitted CL root"))?;
        let authorization = crate::service::own_services::cl_job::Borrowed::new(
            self.session,
            &self.context.host.catalog,
        );
        let mut unwind = InvocationUnwind(&self.context.mark.terminal, false);
        let result = self.context.host.respond_cl_request_for(
            &self.context.owner,
            &self.context.job,
            super::cl_only::DirectCall {
                root,
                export,
                limits,
                request,
                selected,
            },
            &authorization,
        );
        unwind.1 = true;
        result
    }
    pub(in crate::service) fn verify_cl_delivery(
        &mut self,
        pin: &super::super::super::Import,
    ) -> Result<(), Error> {
        self.context.verify(self.session)?;
        if let Some(guard) = &self.context.host.binder.admission_guard {
            guard()?;
        }
        let root = self
            .context
            .host
            .roots
            .iter()
            .find(|r| {
                r.reference() == pin.service
                    && r.object_id() == pin.object_id
                    && r.digest() == pin.artifact_sha256
                    && r.descriptor.exports.contains(&pin.export)
            })
            .ok_or(Error::VersionChanged)?;
        Graph::<mixed::State>::preflight(
            &self.context.host.binder,
            &self.context.owner,
            &self.context.host.catalog,
            &root.pin,
            &root.descriptor,
        )
    }
    pub(in crate::service) fn invoke<'a>(
        &'a mut self,
        index: usize,
        export: &str,
        inputs: &[&str],
        limits: Limits,
        out: &mut [u8],
        display: Option<&'a mut (dyn Display + 'a)>,
    ) -> Result<usize, Error> {
        self.context.verify(self.session)?;
        let root = self
            .context
            .host
            .roots
            .get(index)
            .ok_or(Error::Invalid("Unknown admitted root"))?;
        let owner = &self.context.owner;
        let host = &self.context.host;
        let residence = &self.context.job;
        let mut display = display.map(ForwardDisplay);
        if self.context.sql.is_none() {
            if display.is_some() {
                return Err(Error::Invalid("CL-only invocation has no display loan"));
            }
            let authorization =
                crate::service::own_services::cl_job::Borrowed::new(self.session, &host.catalog);
            let mut unwind = InvocationUnwind(&self.context.mark.terminal, false);
            let result = host.invoke_cl_only_for(
                owner,
                residence,
                Invocation {
                    root,
                    export,
                    inputs,
                    limits,
                },
                out,
                &authorization,
            );
            unwind.1 = true;
            return result;
        }
        // Move only the existing DB box into a short loan guard, leaving the
        // same Session available immutably for live authority checks. Restore
        // the exact box on success, error or unwind; Drop makes no SQL call.
        struct DatabaseLoan<'a> {
            session: &'a mut crate::service::Session,
            database: Option<Box<dyn crate::data::JobSession>>,
        }
        impl Drop for DatabaseLoan<'_> {
            fn drop(&mut self) {
                self.session.database = self.database.take();
            }
        }
        let database = self.session.database.take().ok_or(Error::Unavailable)?;
        let mut loan = DatabaseLoan {
            session: self.session,
            database: Some(database),
        };
        let session = &*loan.session;
        let job = loan.database.as_deref_mut().ok_or(Error::Unavailable)?;
        self.context
            .sql
            .as_mut()
            .ok_or(Error::Unavailable)?
            .with_job(owner, job, |sql| {
                let loan = display.as_mut().map(|d| d as &mut dyn Display);
                let authorization =
                    crate::service::own_services::cl_job::Borrowed::new(session, &host.catalog);
                host.invoke_for(
                    owner,
                    residence,
                    sql,
                    Invocation {
                        root,
                        export,
                        inputs,
                        limits,
                    },
                    out,
                    super::Effects {
                        display: loan,
                        records: Some(super::super::record_command),
                        cl: Some((&authorization, super::super::cl_command)),
                    },
                )
            })
    }
}
/// Connection-thread owner. Explicitly retained between requests; never stored
/// in Send Session/snapshots or thread-local globals. Drop performs no callbacks.
pub(in crate::service) struct RunningJob(JobContext);
impl RunningJob {
    pub(in crate::service) fn no_sql_close_owner(
        &self,
        session: &crate::service::Session,
    ) -> Result<Owner, Error> {
        // This only associates already-owned local teardown. It intentionally
        // does not require a live invocation/cancellation permit: controlled
        // cleanup has its own stricter opportunity checks, outside this gate.
        if !self.0.lifetime.same_original(&session.lifetime)
            || self.0.finished
            || self.0.sql.is_some()
            || session.database.is_some()
            || !session
                .resource_job
                .as_ref()
                .is_some_and(|mark| Arc::ptr_eq(mark, &self.0.mark))
            || self.0.codes.iter().any(|code| !matches!(code, Code::Rust))
            || session.resource_owner()? != self.0.owner
        {
            return Err(Error::Invalid(
                "Exact live linked-Rust no-SQL Resource owner required",
            ));
        }
        Ok(self.0.owner.clone())
    }
    pub(in crate::service) fn enter<R>(
        &mut self,
        session: &mut crate::service::Session,
        body: impl FnOnce(&mut JobView<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.0.verify(session)?;
        let lifetime = self.0.lifetime.clone();
        let context = session.context.clone();
        crate::storage::with_runtime_lifetime(&lifetime, || {
            crate::context::with_context(&context, || {
                let mark = self.0.mark.clone();
                let mut unwind = InvocationUnwind(&mark.terminal, false);
                let value = body(&mut JobView {
                    session,
                    context: &mut self.0,
                });
                self.0.verify(session)?;
                unwind.1 = true;
                value
            })
        })?
    }
    pub(in crate::service) fn complete<R>(mut self, value: Result<R, Error>) -> Completed<R> {
        let teardown = self.0.finish();
        if !teardown.succeeded()
            && let Some(sql) = self.0.sql.as_ref()
        {
            sql.poison();
        }
        let retained = if teardown.succeeded() {
            None
        } else {
            Some(Retained {
                context: self.0,
                runtime: None,
            })
        };
        Completed {
            value,
            teardown,
            retained,
        }
    }
}
impl crate::service::Session {
    pub(in crate::service) fn resource_owner(&self) -> Result<Owner, Error> {
        Owner::from_authenticated_parts(
            self.context.root.clone(),
            crate::scheduler::SessionId::try_from(self.job_id.clone())
                .map_err(|_| Error::OwnerChanged)?,
            self.peer,
            self.context.identity.clone(),
        )
    }
    /// One lexical job body, many entries. No new endpoint/dispatcher and no
    /// implicit installed activation. Root retains host/facade throughout body.
    pub(in crate::service) fn with_resource_host<R>(
        &mut self,
        registrations: Vec<Registration>,
        catalog: Arc<RwLock<()>>,
        body: impl FnOnce(&mut JobView<'_>) -> Result<R, Error>,
    ) -> Result<Completed<R>, StartFailure> {
        self.with_resource_host_guarded(registrations, catalog, None, body)
    }
    pub(in crate::service) fn with_resource_host_guarded<R>(
        &mut self,
        registrations: Vec<Registration>,
        catalog: Arc<RwLock<()>>,
        guard: Option<Arc<dyn Fn() -> Result<(), Error> + Send + Sync>>,
        body: impl FnOnce(&mut JobView<'_>) -> Result<R, Error>,
    ) -> Result<Completed<R>, StartFailure> {
        let mut running = self.start_resource_host_guarded(registrations, catalog, guard)?;
        let value = running.enter(self, body);
        Ok(running.complete(value))
    }
    pub(in crate::service) fn start_resource_host_guarded(
        &mut self,
        registrations: Vec<Registration>,
        catalog: Arc<RwLock<()>>,
        guard: Option<Arc<dyn Fn() -> Result<(), Error> + Send + Sync>>,
    ) -> Result<RunningJob, StartFailure> {
        self.start_resource_host_with_sql(registrations, catalog, guard, &mut None)
    }
    pub(in crate::service) fn start_resource_host_with_sql(
        &mut self,
        registrations: Vec<Registration>,
        catalog: Arc<RwLock<()>>,
        guard: Option<Arc<dyn Fn() -> Result<(), Error> + Send + Sync>>,
        sql_slot: &mut Option<Parked>,
    ) -> Result<RunningJob, StartFailure> {
        let mut codes = vec![];
        let mut candidates = vec![];
        for r in registrations {
            codes.push(r.code);
            candidates.push((r.reference, r.object_id, r.registry));
        }
        let lifetime = self.lifetime.clone();
        let context = self.context.clone();
        let admitted_lifetime = lifetime.clone();
        let admitted_root = context.root.clone();
        let guard: Arc<dyn Fn() -> Result<(), Error> + Send + Sync> = Arc::new(move || {
            admitted_lifetime.check_root(&admitted_root)?;
            if let Some(check) = &guard {
                check()?;
            }
            admitted_lifetime.check_root(&admitted_root)?;
            Ok(())
        });
        let prepared = (|| {
            verify_original(&lifetime, self)?;
            crate::storage::with_runtime_lifetime(&lifetime, || {
                crate::context::with_context(&context, || {
                    if self.resource_job.is_some() {
                        return Err(Error::Invalid("Job host already bound; no recreation"));
                    }
                    if self
                        .writer_catalog
                        .as_ref()
                        .is_some_and(|installed| !Arc::ptr_eq(installed, &catalog))
                    {
                        return Err(Error::Invalid(
                            "Host must use the existing job catalog lock",
                        ));
                    }
                    guard()?;
                    let owner = self.resource_owner()?;
                    let admissions = {
                        let _read = catalog.try_read().map_err(|_| Error::Busy)?;
                        let mut admissions = vec![];
                        let mut cl_only = true;
                        // Complete catalog/provenance checks before STATUS or factories.
                        for (reference, object_id, registry) in candidates {
                            let image = owner.image(&reference)?;
                            if image.version().object_id() != object_id
                                || image.bytes() != registry.artifact()?
                            {
                                return Err(Error::VersionChanged);
                            }
                            let manifest = mixed::Manifest::decode(image.bytes())?;
                            cl_only &= manifest.language == mixed::Language::Rust
                                && manifest.requirements.cl
                                && !manifest.requirements.sql
                                && manifest.requirements.display.is_none();
                            admissions.push(Admission::new(
                                reference,
                                image.version().object_id().into(),
                                registry,
                            )?);
                        }
                        (admissions, cl_only)
                    };
                    let (admissions, cl_only) = admissions;
                    let mut host = Host::with_catalog(1, 8, admissions, catalog)?;
                    host.binder.admission_guard = Some(guard.clone());
                    for r in host.roots() {
                        Graph::<mixed::State>::preflight(
                            &host.binder,
                            &owner,
                            &host.catalog,
                            &r.pin,
                            &r.descriptor,
                        )?;
                    }
                    let job = host.binder.open(&owner)?;
                    let sql = if let Some(parked) = sql_slot.as_ref() {
                        parked.validate(
                            &owner,
                            self.database.as_deref().ok_or(Error::Unavailable)?,
                            &self.context.current_library,
                        )?;
                        Some(sql_slot.take().ok_or(Error::Unavailable)?)
                    } else if self.database.is_none() && cl_only {
                        None
                    } else {
                        Some(self.borrow_resource_sql(&owner)?.park()?)
                    };
                    guard()?;
                    Ok((host, job, owner, sql))
                })
            })?
        })();
        let (host, job, owner, sql) = match prepared {
            Ok(p) => p,
            Err(error) => {
                let mut teardown = Teardown::default();
                close_codes(&codes, &mut teardown);
                return Err(StartFailure { error, teardown });
            }
        };
        let mark = Arc::new(JobMark {
            terminal: AtomicBool::new(false),
        });
        self.resource_job = Some(mark.clone());
        Ok(RunningJob(JobContext {
            host,
            job,
            owner,
            sql,
            library: self.context.current_library.clone(),
            codes,
            mark,
            finished: false,
            lifetime,
        }))
    }
}

/// Explicit retention, not namespace deletion or full Session closure. A path
/// check followed by recursive path removal cannot certify the same directory
/// under replacement. This receipt grants no Ended or cache-retirement authority.
pub(in crate::service) struct RetainedSession {
    owner: Owner,
    directory: (u64, u64),
}
impl crate::service::Session {
    pub(in crate::service) fn close_resources_for_requested_end(
        &mut self,
        resources: &mut crate::service::own_services::Job,
        claim: &crate::scheduler::ending::Claim,
    ) -> std::io::Result<crate::service::own_services::ClosedNoSql> {
        if !self.end_cleanup_claimed || self.resource_cleanup_attempted {
            return Err(std::io::Error::other(
                "Cleanup not frozen or already attempted; no replay",
            ));
        }
        self.resource_cleanup_attempted = true;
        resources.close_for_requested_end(self, claim)
    }
    pub(in crate::service) fn retain_requested_no_sql(
        &mut self,
        closed: crate::service::own_services::ClosedNoSql,
        claim: &crate::scheduler::ending::Claim,
        catalog: &std::sync::RwLock<()>,
    ) -> std::io::Result<RetainedSession> {
        use std::os::unix::fs::MetadataExt;
        let invalid = |message| std::io::Error::other(message);
        // Claim once before any callback/cache/namespace effect. On any error,
        // Drop preserves the directory instead of silently retrying cleanup.
        if !self.end_cleanup_claimed || self.session_cleanup_attempted {
            return Err(invalid("Session retention absent or already attempted"));
        }
        self.session_cleanup_attempted = true;
        if !self.owns_directory
            || self.database.is_some()
            || self.writer_channel.is_some()
            || self.call_depth != 0
            || self.interactive_log.is_some()
        {
            return Err(invalid("Owned noninteractive no-SQL Session required"));
        }
        let control = self
            .control
            .as_ref()
            .ok_or_else(|| invalid("Actual Control absent"))?
            .clone();
        // The Resource receipt was produced at CleanupClaimed. The caller must
        // persist ResourcesClosed and observe/persist the actual child wait
        // before presenting it here; an absent PID is never a reap.
        control.permit_session_cleanup(self, claim)?;
        let owner = self
            .resource_owner()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        if owner != closed.owner
            || !self
                .resource_job
                .as_ref()
                .is_some_and(|mark| Arc::ptr_eq(mark, &closed.mark))
        {
            return Err(invalid("Resource close receipt belongs to another Session"));
        }
        if !self
            .writer_catalog
            .as_ref()
            .is_some_and(|installed| std::ptr::eq(installed.as_ref(), catalog))
        {
            return Err(invalid(
                "Exact existing catalog lock required for Session retention",
            ));
        }
        let expected = self
            .directory_identity
            .ok_or_else(|| invalid("Original Session directory identity absent"))?;
        let verify = || -> std::io::Result<()> {
            let metadata = self.directory.symlink_metadata()?;
            if !metadata.is_dir()
                || metadata.file_type().is_symlink()
                || metadata.uid() != self.peer.uid
                || (metadata.dev(), metadata.ino()) != expected
            {
                return Err(invalid(
                    "Owned Session directory changed; preserved for recovery",
                ));
            }
            Ok(())
        };
        verify()?;
        // No recursive delete, writer join or cache eviction by a mutable
        // pathname. These require a separately qualified descriptor/tree lifetime
        // boundary. Preserve all remaining handles/files for reconciliation.
        control.require_cleanup_opportunity()?;
        self.owns_directory = false;
        Ok(RetainedSession {
            owner,
            directory: expected,
        })
    }
}
