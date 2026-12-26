//! Initial own-project service scope: technical review, explicit administrative
//! admission and execution authority are separate. No external-data approval.
#![allow(dead_code)] // Core provisioning API; installed administration not activated.
use super::lifecycle::{Completed, JobView, Registration, StartFailure};
use super::*;
use crate::{
    auth::L400Authority,
    auth_granular::Operation,
    compiler::service::resources::{Config, native_image},
    service::activation::binder::image::resources as image,
};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

type RustBuilder = dyn Fn() -> Result<Registry<mixed::State>, Error> + Send + Sync;
enum Reviewed {
    C {
        approval: Arc<image::Approval>,
        bundle: Box<native_image::Bundle>,
        config: Box<Config>,
    },
    Rpg {
        approval: Arc<image::rpg::Approval>,
        runtimes: Arc<crate::service::activation::binder::image::runtime::Approval>,
        bundle: Box<crate::compiler::service::resources::rpg::image::Bundle>,
        config: Box<crate::compiler::service::resources::rpg::Config>,
    },
    Cobol {
        approval: Box<image::cobol::Approval>,
        runtimes: Box<crate::service::activation::binder::image::runtime::Approval>,
        core: Arc<crate::service::activation::binder::cobol::runtime::Core>,
        bundle: Box<crate::compiler::service::resources::cobol::Bundle>,
        config: Box<crate::compiler::service::resources::cobol::Config>,
    },
    LinkedContext2 {
        core: Arc<crate::service::activation::binder::cobol::runtime::Core>,
        descriptor: Box<Descriptor>,
        payload: Vec<u8>,
        program: Arc<l400_rpg_frontend::cobol_records::Program>,
        entry: super::super::cobol_records::LinkedEntry,
    },
    Rust(Box<RustBuilder>),
}

/// Server-owned candidate. An opaque existing technical Approval is required for
/// native code. Neither client requests, receipts, signatures nor fixture flags
/// construct that value. The trusted reviewer retains all unsafe obligations.
pub struct Candidate {
    reference: String,
    object_id: String,
    artifact: Vec<u8>,
    manifest: mixed::Manifest,
    reviewed: Reviewed,
}
impl Candidate {
    pub fn c(
        reference: String,
        object_id: String,
        approval: image::Approval,
        bundle: native_image::Bundle,
        config: Config,
    ) -> Result<Self, Error> {
        Self::c_shared(reference, object_id, Arc::new(approval), bundle, config)
    }
    pub(in crate::service) fn c_shared(
        reference: String,
        object_id: String,
        approval: Arc<image::Approval>,
        bundle: native_image::Bundle,
        config: Config,
    ) -> Result<Self, Error> {
        let artifact = image::Image::reviewed_artifact(&approval, &bundle, &config)?;
        Self::new(
            reference,
            object_id,
            artifact,
            Reviewed::C {
                approval,
                bundle: Box::new(bundle),
                config: Box::new(config),
            },
        )
    }
    /// Own RPG image and already resident runtime closure, each reviewed separately.
    pub fn rpg(
        reference: String,
        object_id: String,
        approval: image::rpg::Approval,
        runtimes: crate::service::activation::binder::image::runtime::Approval,
        bundle: crate::compiler::service::resources::rpg::image::Bundle,
        config: crate::compiler::service::resources::rpg::Config,
    ) -> Result<Self, Error> {
        Self::rpg_shared(
            reference,
            object_id,
            Arc::new(approval),
            Arc::new(runtimes),
            bundle,
            config,
        )
    }
    pub(in crate::service) fn rpg_shared(
        reference: String,
        object_id: String,
        approval: Arc<image::rpg::Approval>,
        runtimes: Arc<crate::service::activation::binder::image::runtime::Approval>,
        bundle: crate::compiler::service::resources::rpg::image::Bundle,
        config: crate::compiler::service::resources::rpg::Config,
    ) -> Result<Self, Error> {
        let artifact =
            image::rpg::Image::reviewed_artifact(&approval, &runtimes, &bundle, &config)?;
        Self::new(
            reference,
            object_id,
            artifact,
            Reviewed::Rpg {
                approval,
                runtimes,
                bundle: Box::new(bundle),
                config: Box::new(config),
            },
        )
    }
    /// The host retains the exact Runtime on its owning thread through teardown.
    /// A candidate pins its generation; an Arc is not authority to adopt another
    /// runtime/thread. Scoped embedding below owns normal initialization/close.
    pub fn cobol(
        reference: String,
        object_id: String,
        approval: image::cobol::Approval,
        runtimes: crate::service::activation::binder::image::runtime::Approval,
        scope: &crate::service::activation::binder::cobol::Runtime,
        bundle: crate::compiler::service::resources::cobol::Bundle,
        config: crate::compiler::service::resources::cobol::Config,
    ) -> Result<Self, Error> {
        let artifact =
            image::cobol::Image::reviewed_artifact(&approval, &runtimes, scope, &bundle, &config)?;
        Self::new(
            reference,
            object_id,
            artifact,
            Reviewed::Cobol {
                approval: Box::new(approval),
                runtimes: Box::new(runtimes),
                core: scope.image_core()?,
                bundle: Box::new(bundle),
                config: Box::new(config),
            },
        )
    }
    pub(in crate::service) fn check_runtime_owner(
        &self,
        runtime: Option<&crate::service::activation::binder::cobol::Runtime>,
    ) -> Result<bool, Error> {
        if let Reviewed::Cobol { core, .. } | Reviewed::LinkedContext2 { core, .. } = &self.reviewed
        {
            let expected = runtime
                .ok_or(Error::Invalid(
                    "COBOL reviewed embedding must retain its runtime owner",
                ))?
                .image_core()?;
            if !Arc::ptr_eq(core, &expected) {
                return Err(Error::OwnerChanged);
            }
            core.image_ready()?;
            return Ok(true);
        }
        Ok(false)
    }
    /// # Safety
    /// Same exact own-source/build/function/lifecycle obligations as the linked
    /// Context2 registry. This is not native review inferred from metadata.
    pub unsafe fn linked_context2(
        reference: String,
        object_id: String,
        runtime: &crate::service::activation::binder::cobol::Runtime,
        descriptor: Descriptor,
        payload: Vec<u8>,
        program: l400_rpg_frontend::cobol_records::Program,
        entry: super::super::cobol_records::LinkedEntry,
    ) -> Result<Self, Error> {
        let core = runtime.image_core()?;
        let program = Arc::new(program);
        // SAFETY: exact own-build/function obligations are required by this constructor.
        let linked = unsafe {
            super::super::cobol_records::registry_core(
                core.clone(),
                descriptor.clone(),
                payload.clone(),
                program.clone(),
                entry,
            )
        }?;
        Self::new(
            reference,
            object_id,
            linked.artifact()?,
            Reviewed::LinkedContext2 {
                core,
                descriptor: Box::new(descriptor),
                payload,
                program,
                entry,
            },
        )
    }

    /// Only already linked own Rust functions supplied by trusted host code.
    pub fn rust(
        reference: String,
        object_id: String,
        builder: impl Fn() -> Result<Registry<mixed::State>, Error> + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        let registry = builder()?;
        let artifact = registry.artifact()?;
        if mixed::Manifest::decode(&artifact)?.language != mixed::Language::Rust {
            return Err(Error::Invalid("Linked own Rust provenance required"));
        }
        Self::new(
            reference,
            object_id,
            artifact,
            Reviewed::Rust(Box::new(builder)),
        )
    }
    fn new(
        reference: String,
        object_id: String,
        artifact: Vec<u8>,
        reviewed: Reviewed,
    ) -> Result<Self, Error> {
        let manifest = mixed::Manifest::decode(&artifact)?;
        let first = manifest
            .descriptor
            .exports
            .first()
            .ok_or(Error::Invalid("Candidate needs exports"))?
            .clone();
        profile(vec![Import {
            alias: "CANDIDATE".into(),
            service: reference.clone(),
            object_id: object_id.clone(),
            artifact_sha256: crate::spool::digest(&artifact),
            export: first,
        }])
        .bytes()?;
        Ok(Self {
            reference,
            object_id,
            artifact,
            manifest,
            reviewed,
        })
    }
    pub fn artifact(&self) -> &[u8] {
        &self.artifact
    }
    fn provision(&self, private: &Path) -> Result<Registration, Error> {
        match &self.reviewed {
            Reviewed::LinkedContext2 {
                core,
                descriptor,
                payload,
                program,
                entry,
            } => {
                // SAFETY: this immutable private variant can only be built by
                // linked_context2's unsafe reviewed constructor, with this Core.
                let linked = unsafe {
                    super::super::cobol_records::registry_core(
                        core.clone(),
                        descriptor.as_ref().clone(),
                        payload.clone(),
                        program.clone(),
                        *entry,
                    )
                }?;
                if linked.artifact()? != self.artifact {
                    return Err(Error::VersionChanged);
                }
                Registration::linked_context2(
                    self.reference.clone(),
                    self.object_id.clone(),
                    linked,
                )
            }
            Reviewed::Rust(builder) => {
                let r = builder()?;
                if r.artifact()? != self.artifact {
                    return Err(Error::VersionChanged);
                }
                Registration::rust(self.reference.clone(), self.object_id.clone(), r)
            }
            Reviewed::Rpg {
                approval,
                runtimes,
                bundle,
                config,
            } => {
                let mapped = image::rpg::Image::open(approval, runtimes, bundle, config, private)?;
                if mapped.mixed_registry()?.artifact()? != self.artifact {
                    let _ = mapped.close();
                    return Err(Error::VersionChanged);
                }
                Registration::rpg(self.reference.clone(), self.object_id.clone(), mapped)
            }
            Reviewed::Cobol {
                approval,
                runtimes,
                core,
                bundle,
                config,
            } => {
                let mapped = image::cobol::Image::open_core(
                    approval,
                    runtimes,
                    core.clone(),
                    bundle,
                    config,
                    private,
                )?;
                if mapped.mixed_registry()?.artifact()? != self.artifact {
                    let _ = mapped.close();
                    return Err(Error::VersionChanged);
                }
                Registration::cobol(self.reference.clone(), self.object_id.clone(), mapped)
            }
            Reviewed::C {
                approval,
                bundle,
                config,
            } => {
                let mapped = image::Image::open(approval, bundle, config, private)?;
                if mapped.mixed_registry()?.artifact()? != self.artifact {
                    let _ = mapped.close();
                    return Err(Error::VersionChanged);
                }
                Registration::c(self.reference.clone(), self.object_id.clone(), mapped)
            }
        }
    }
}
/// Admission epochs only: no native images, runtime owner, factory or Approval.
/// Used by the trusted embedding to retain explicit admission across job scopes
/// only when namespace, reference, OBJID and complete reviewed artifact match.
pub(in crate::service) struct SharedAdmissions {
    original: crate::service::lifetime::WeakOriginal,
    root: std::path::PathBuf,
    namespace: (u64, u64),
    entries: Vec<(String, String, String, Arc<AtomicU64>)>,
}
struct Slot {
    candidate: Candidate,
    epoch: Arc<AtomicU64>,
}
/// No serialized approval store. A new instance starts unadmitted, including
/// after process restart/restore. Immutable reviewed candidates, <=8 services.
pub(in crate::service) struct Provisioner {
    root: std::path::PathBuf,
    namespace: (u64, u64),
    slots: Vec<Slot>,
    // Last: slots/code/configuration die before the original root lock.
    lifetime: crate::service::lifetime::Lease,
}
#[derive(Debug)]
pub(in crate::service) struct AdmissionObservation {
    pub reference: String,
    pub object_id: String,
    pub artifact_sha256: String,
    pub epoch: u64,
    pub administrator_uid: u32,
}
impl Provisioner {
    pub(in crate::service) fn new(
        session: &crate::service::Session,
        candidates: Vec<Candidate>,
    ) -> Result<Self, Error> {
        super::lifecycle::verify_original(&session.lifetime, session)?;
        let owner = session.resource_owner()?;
        Self::for_root(owner.root, owner.namespace, candidates, &session.lifetime)
    }
    pub(in crate::service) fn for_root(
        root: std::path::PathBuf,
        namespace: (u64, u64),
        candidates: Vec<Candidate>,
        lifetime: &crate::service::lifetime::Lease,
    ) -> Result<Self, Error> {
        lifetime.check_root(&root)?;
        if crate::storage::runtime_lifetime()
            .is_some_and(|current| !current.same_original(lifetime))
        {
            return Err(Error::OwnerChanged);
        }
        if candidates.is_empty() || candidates.len() > 8 {
            return Err(Error::Capacity);
        }
        let mut names = std::collections::BTreeSet::new();
        for c in &candidates {
            if !names.insert(&c.reference) {
                return Err(Error::Invalid("Ambiguous own candidate reference"));
            }
        }
        Ok(Self {
            root,
            namespace,
            slots: candidates
                .into_iter()
                .map(|candidate| Slot {
                    candidate,
                    epoch: Arc::new(AtomicU64::new(0)),
                })
                .collect(),
            lifetime: lifetime.clone(),
        })
    }
    pub(in crate::service) fn share_admissions(
        &mut self,
        shared: &Option<SharedAdmissions>,
    ) -> SharedAdmissions {
        if let Some(old) = shared.as_ref()
            && old.original.matches(&self.lifetime)
            && old.root == self.root
            && old.namespace == self.namespace
        {
            for slot in &mut self.slots {
                let c = &slot.candidate;
                let digest = crate::spool::digest(&c.artifact);
                if let Some((_, _, _, epoch)) = old
                    .entries
                    .iter()
                    .find(|(r, id, d, _)| r == &c.reference && id == &c.object_id && d == &digest)
                {
                    slot.epoch = epoch.clone();
                }
            }
        }
        SharedAdmissions {
            original: self.lifetime.downgrade(),
            root: self.root.clone(),
            namespace: self.namespace,
            entries: self
                .slots
                .iter()
                .map(|s| {
                    (
                        s.candidate.reference.clone(),
                        s.candidate.object_id.clone(),
                        crate::spool::digest(&s.candidate.artifact),
                        s.epoch.clone(),
                    )
                })
                .collect(),
        }
    }
    pub(in crate::service) fn same_namespace(&self, root: &Path) -> Result<bool, Error> {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(root)?;
        Ok(root == self.root
            && m.is_dir()
            && !m.file_type().is_symlink()
            && (m.dev(), m.ino()) == self.namespace)
    }
    pub(in crate::service) fn owner(
        &self,
        session: &crate::service::Session,
    ) -> Result<Owner, Error> {
        super::lifecycle::verify_original(&self.lifetime, session)?;
        let o = session.resource_owner()?;
        if o.root != self.root || o.namespace != self.namespace {
            return Err(Error::OwnerChanged);
        }
        Ok(o)
    }
    fn index(&self, reference: &str) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.candidate.reference == reference)
    }
    fn version(&self, owner: &Owner, index: usize) -> Result<(), Error> {
        let c = &self.slots[index].candidate;
        let image = owner.image(&c.reference)?;
        if image.version().object_id() != c.object_id || image.bytes() != c.artifact {
            return Err(Error::VersionChanged);
        }
        Ok(())
    }
    fn administer(
        &self,
        session: &crate::service::Session,
        reference: &str,
        catalog: &RwLock<()>,
        enable: bool,
    ) -> Result<AdmissionObservation, Error> {
        let owner = self.owner(session)?;
        let _read = catalog.try_read().map_err(|_| Error::Busy)?;
        let index = self
            .index(reference)
            .ok_or(Error::Invalid("No reviewed own service candidate"))?;
        self.version(&owner, index)?;
        let path = owner.root.join(reference);
        let parent = path
            .parent()
            .ok_or(Error::Invalid("Service library missing"))?;
        let reader = crate::service::service_program::Reader {
            root: &owner.root,
            identity: &owner.identity,
        };
        reader.allowed(parent, L400Authority::Use, Operation::Read)?;
        reader.allowed(&path, L400Authority::All, Operation::Admin)?;
        owner.fresh()?;
        self.version(&owner, index)?;
        if self.owner(session)? != owner {
            return Err(Error::OwnerChanged);
        }
        let slot = &self.slots[index];
        let epoch = slot
            .epoch
            .try_update(Ordering::AcqRel, Ordering::Acquire, |e| {
                if (e % 2 == 1) == enable {
                    Some(e)
                } else {
                    e.checked_add(1)
                }
            })
            .map_err(|_| Error::Capacity)?;
        let epoch = if (epoch % 2 == 1) == enable {
            epoch
        } else {
            epoch + 1
        };
        if epoch == u64::MAX {
            return Err(Error::Capacity);
        } // Permanent disabled sentinel; no wrap/ABA.
        #[cfg(test)]
        original_tests::after_epoch();
        let accepted = (|| {
            if self.owner(session)? != owner {
                return Err(Error::OwnerChanged);
            }
            reader.allowed(parent, L400Authority::Use, Operation::Read)?;
            reader.allowed(&path, L400Authority::All, Operation::Admin)?;
            self.version(&owner, index)?;
            Ok::<(), Error>(())
        })();
        if let Err(error) = accepted {
            return Err(Error::Provider(format!(
                "Administrative epoch operation completed; final validation failed, no rollback or replay: {error}"
            )));
        }
        Ok(AdmissionObservation {
            reference: reference.into(),
            object_id: slot.candidate.object_id.clone(),
            artifact_sha256: crate::spool::digest(&slot.candidate.artifact),
            epoch,
            administrator_uid: owner.uid,
        })
    }
    /// Existing object Admin authority, no adopted admin identity on execution.
    pub(in crate::service) fn admit(
        &self,
        session: &crate::service::Session,
        reference: &str,
        catalog: &RwLock<()>,
    ) -> Result<AdmissionObservation, Error> {
        self.administer(session, reference, catalog, true)
    }
    pub(in crate::service) fn revoke(
        &self,
        session: &crate::service::Session,
        reference: &str,
        catalog: &RwLock<()>,
    ) -> Result<AdmissionObservation, Error> {
        self.administer(session, reference, catalog, false)
    }
    fn resolve(
        &self,
        owner: &Owner,
        index: usize,
        nodes: &mut Vec<(usize, u64)>,
        stack: &mut std::collections::BTreeSet<usize>,
    ) -> Result<(), Error> {
        if stack.contains(&index) {
            return Err(Error::Invalid("Cyclic reviewed dependencies"));
        }
        if nodes.iter().any(|(i, _)| *i == index) {
            return Ok(());
        }
        if nodes.len() >= 8 {
            return Err(Error::Capacity);
        }
        let slot = &self.slots[index];
        let epoch = slot.epoch.load(Ordering::Acquire);
        if epoch == u64::MAX || epoch.is_multiple_of(2) {
            return Err(Error::Denied);
        }
        self.version(owner, index)?;
        nodes.push((index, epoch));
        stack.insert(index);
        for import in &slot.candidate.manifest.profile.imports {
            let child = self
                .index(&import.service)
                .ok_or(Error::Invalid("Dependency has no reviewed own candidate"))?;
            let c = &self.slots[child].candidate;
            if c.object_id != import.object_id
                || crate::spool::digest(&c.artifact) != import.artifact_sha256
                || !c.manifest.descriptor.exports.contains(&import.export)
            {
                return Err(Error::VersionChanged);
            }
            self.resolve(owner, child, nodes, stack)?;
        }
        stack.remove(&index);
        Ok(())
    }
}
fn provision_failure(
    error: Error,
    registrations: Vec<Registration>,
    stages: Vec<tempfile::TempDir>,
    uncertain: bool,
) -> StartFailure {
    let teardown = lifecycle::retire(registrations);
    if uncertain || !teardown.succeeded() {
        for stage in stages {
            let _ = stage.keep();
        }
    }
    StartFailure { error, teardown }
}
pub(in crate::service) enum Selected<R> {
    Legacy,
    Own(Box<Completed<R>>),
}
/// Per-job local owner for actual request dispatch. Staging outlives explicit
/// image retirement and is preserved on uncertain teardown, never retried in Drop.
pub(in crate::service) struct Active {
    running: Option<lifecycle::RunningJob>,
    stages: Option<Vec<tempfile::TempDir>>,
}
impl Active {
    pub(in crate::service) fn no_sql_close_owner(
        &self,
        session: &crate::service::Session,
    ) -> Result<Owner, Error> {
        self.running
            .as_ref()
            .ok_or(Error::Closed)?
            .no_sql_close_owner(session)
    }
    pub(in crate::service) fn enter<R>(
        &mut self,
        session: &mut crate::service::Session,
        body: impl FnOnce(&mut JobView<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.running
            .as_mut()
            .ok_or(Error::Closed)?
            .enter(session, body)
    }
    pub(in crate::service) fn complete<R>(mut self, value: Result<R, Error>) -> Completed<R> {
        let c = self
            .running
            .take()
            .expect("Active owns running job")
            .complete(value);
        let stages = self.stages.take().unwrap_or_default();
        if !c.teardown.succeeded() || c.retained.is_some() {
            for stage in stages {
                let _ = stage.keep();
            }
        }
        c
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        // Abandonment is uncertain: metadata-only quarantine, no callbacks or
        // recursive deletion of ancestry containing retained native mappings.
        if let Some(stages) = self.stages.take() {
            for stage in stages {
                let _ = stage.keep();
            }
        }
    }
}
impl Provisioner {
    pub(in crate::service) fn check_pin(&self, pin: &Import) -> Result<(), Error> {
        self.check_pin_with_display(pin, None)
    }
    pub(in crate::service) fn required_display(
        &self,
        pin: &Import,
    ) -> Result<Option<DisplayContract>, Error> {
        let mut display = None;
        self.application_pin(pin, &mut std::collections::BTreeSet::new(), &mut display)?;
        Ok(display)
    }
    pub(in crate::service) fn check_pin_with_display(
        &self,
        pin: &Import,
        available: Option<&DisplayContract>,
    ) -> Result<(), Error> {
        let required = self.required_display(pin)?;
        if required.as_ref() != available {
            return Err(Error::Invalid(
                "Installed terminal resource handoff not configured or contract differs",
            ));
        }
        Ok(())
    }
    fn application_pin(
        &self,
        pin: &Import,
        seen: &mut std::collections::BTreeSet<usize>,
        display: &mut Option<DisplayContract>,
    ) -> Result<(), Error> {
        let i = self.index(&pin.service).ok_or(Error::Denied)?;
        let c = &self.slots[i].candidate;
        if c.object_id != pin.object_id
            || crate::spool::digest(&c.artifact) != pin.artifact_sha256
            || !c.manifest.descriptor.exports.contains(&pin.export)
        {
            return Err(Error::VersionChanged);
        }
        if !seen.insert(i) {
            return Ok(());
        }
        if let Some(d) = &c.manifest.requirements.display {
            if display.as_ref().is_some_and(|old| old != d) {
                return Err(Error::Invalid(
                    "One caller display contract required; incompatible graph displays",
                ));
            }
            *display = Some(d.clone());
        }
        for child in &c.manifest.profile.imports {
            self.application_pin(child, seen, display)?;
        }
        Ok(())
    }
    pub(in crate::service) fn contains(&self, reference: &str) -> bool {
        self.index(reference).is_some()
    }
    pub(in crate::service) fn start(
        &self,
        session: &mut crate::service::Session,
        reference: &str,
        catalog: Arc<RwLock<()>>,
    ) -> Result<Active, StartFailure> {
        self.start_with_sql(session, reference, catalog, &mut None)
    }
    pub(in crate::service) fn start_with_sql(
        &self,
        session: &mut crate::service::Session,
        reference: &str,
        catalog: Arc<RwLock<()>>,
        sql_slot: &mut Option<super::super::job::Parked>,
    ) -> Result<Active, StartFailure> {
        let fail = |error| StartFailure {
            error,
            teardown: Default::default(),
        };
        super::lifecycle::verify_original(&session.lifetime, session).map_err(fail)?;
        let lifetime = session.lifetime.clone();
        let context = session.context.clone();
        crate::storage::with_runtime_lifetime(&lifetime, || {
            crate::context::with_context(&context, || {
                self.start_in_original_scope(session, reference, catalog, sql_slot)
            })
        })
        .map_err(|error| fail(Error::Io(error)))?
    }
    // Provisioning builders are real trusted callbacks too: no standalone
    // storage/context fallback before the RunningJob constructor is reached.
    fn start_in_original_scope(
        &self,
        session: &mut crate::service::Session,
        reference: &str,
        catalog: Arc<RwLock<()>>,
        sql_slot: &mut Option<super::super::job::Parked>,
    ) -> Result<Active, StartFailure> {
        let fail = |error| StartFailure {
            error,
            teardown: Default::default(),
        };
        let owner = self.owner(session).map_err(fail)?;
        let root = self
            .index(reference)
            .ok_or_else(|| fail(Error::Invalid("Unknown reviewed service")))?;
        if session.resource_job.is_some() {
            return Err(fail(Error::Invalid("Job host already bound")));
        }
        if session
            .writer_catalog
            .as_ref()
            .is_some_and(|c| !Arc::ptr_eq(c, &catalog))
        {
            return Err(fail(Error::Invalid("Existing catalog lock required")));
        }
        let mut nodes = vec![];
        {
            let _read = catalog.try_read().map_err(|_| fail(Error::Busy))?;
            self.resolve(
                &owner,
                root,
                &mut nodes,
                &mut std::collections::BTreeSet::new(),
            )
            .map_err(fail)?;
        }
        let pins: Vec<_> = nodes
            .iter()
            .map(|(i, e)| (self.slots[*i].epoch.clone(), *e))
            .collect();
        let lifetime = session.lifetime.clone();
        let root = session.context.root.clone();
        let guard: Arc<dyn Fn() -> Result<(), Error> + Send + Sync> = Arc::new(move || {
            lifetime.check_root(&root)?;
            if pins
                .iter()
                .all(|(s, e)| *e != u64::MAX && e % 2 == 1 && s.load(Ordering::Acquire) == *e)
            {
                lifetime.check_root(&root)?;
                Ok(())
            } else {
                Err(Error::Denied)
            }
        });
        let mut stages = vec![];
        let mut registrations = vec![];
        for (index, _) in nodes {
            if let Err(error) = guard() {
                return Err(provision_failure(error, registrations, stages, false));
            }
            let stage = match tempfile::tempdir() {
                Ok(s) => s,
                Err(e) => {
                    return Err(provision_failure(
                        Error::Io(e),
                        registrations,
                        stages,
                        false,
                    ));
                }
            };
            match self.slots[index].candidate.provision(stage.path()) {
                Ok(r) => {
                    // Save ownership before the postcheck, so a revoked builder
                    // cannot lose its code/stage or skip local error cleanup.
                    registrations.push(r);
                    stages.push(stage);
                    if let Err(error) = guard().and_then(|()| {
                        super::lifecycle::verify_original(&session.lifetime, session)
                    }) {
                        return Err(provision_failure(error, registrations, stages, true));
                    }
                }
                Err(error) => {
                    stages.push(stage);
                    return Err(provision_failure(error, registrations, stages, true));
                }
            }
        }
        match session.start_resource_host_with_sql(registrations, catalog, Some(guard), sql_slot) {
            Ok(running) => Ok(Active {
                running: Some(running),
                stages: Some(stages),
            }),
            Err(e) => {
                if !e.teardown.succeeded() {
                    for stage in stages {
                        let _ = stage.keep();
                    }
                }
                Err(e)
            }
        }
    }
}
impl crate::service::Session {
    pub(in crate::service) fn with_selected_own_services<R>(
        &mut self,
        provider: &Provisioner,
        reference: &str,
        catalog: Arc<RwLock<()>>,
        body: impl FnOnce(&mut JobView<'_>) -> Result<R, Error>,
    ) -> Result<Selected<R>, StartFailure> {
        provider.owner(self).map_err(|error| StartFailure {
            error,
            teardown: Default::default(),
        })?;
        if !provider.contains(reference) {
            return Ok(Selected::Legacy);
        }
        let mut active = provider.start(self, reference, catalog)?;
        let value = active.enter(self, body);
        Ok(Selected::Own(Box::new(active.complete(value))))
    }
}

#[cfg(test)]
mod original_tests;
