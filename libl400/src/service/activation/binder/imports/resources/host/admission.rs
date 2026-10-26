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
        approval: Box<image::Approval>,
        bundle: Box<native_image::Bundle>,
        config: Box<Config>,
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
        let artifact = image::Image::reviewed_artifact(&approval, &bundle, &config)?;
        Self::new(
            reference,
            object_id,
            artifact,
            Reviewed::C {
                approval: Box::new(approval),
                bundle: Box::new(bundle),
                config: Box::new(config),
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
            Reviewed::Rust(builder) => {
                let r = builder()?;
                if r.artifact()? != self.artifact {
                    return Err(Error::VersionChanged);
                }
                Registration::rust(self.reference.clone(), self.object_id.clone(), r)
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
        let owner = session.resource_owner()?;
        Self::for_root(owner.root, owner.namespace, candidates)
    }
    pub(in crate::service) fn for_root(
        root: std::path::PathBuf,
        namespace: (u64, u64),
        candidates: Vec<Candidate>,
    ) -> Result<Self, Error> {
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
        })
    }
    fn owner(&self, session: &crate::service::Session) -> Result<Owner, Error> {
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
        let guard: Arc<dyn Fn() -> Result<(), Error> + Send + Sync> = Arc::new(move || {
            if pins
                .iter()
                .all(|(s, e)| *e != u64::MAX && e % 2 == 1 && s.load(Ordering::Acquire) == *e)
            {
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
                    registrations.push(r);
                    stages.push(stage);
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
