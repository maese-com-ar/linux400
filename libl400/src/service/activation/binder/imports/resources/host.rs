//! Host-owned ABI3 admission, pinned roots and one caller-owned resource facade.
//! No catalog byte loader, installed dispatcher, global context or native trust
//! derived from an integrity check. The caller supplies live registrations.
use super::*;
use crate::service::activation::{
    Error,
    binder::{Binder, imports::Limits},
};
use std::sync::RwLock;
pub(crate) mod admission;
/// Admission consumes executable registration constructed by trusted host code.
/// Artifact decoders/CLI metadata cannot manufacture it or native Approval.
pub(crate) mod lifecycle;
pub struct Admission {
    reference: String,
    object_id: String,
    registry: Registry<mixed::State>,
}
impl Admission {
    pub fn new(
        reference: String,
        object_id: String,
        registry: Registry<mixed::State>,
    ) -> Result<Self, Error> {
        let descriptor = registry.descriptor().clone();
        let export = descriptor
            .exports
            .first()
            .ok_or(Error::Invalid("Root export required"))?
            .clone();
        let pin = Import {
            alias: "ROOT".into(),
            service: reference.clone(),
            object_id: object_id.clone(),
            artifact_sha256: crate::spool::digest(&registry.artifact()?),
            export,
        };
        profile(vec![pin]).bytes()?;
        mixed::Manifest::decode(&registry.artifact()?)?;
        Ok(Self {
            reference,
            object_id,
            registry,
        })
    }
}
/// Opaque host-minted snapshot, not deserializable client approval. Full root
/// identity/version is checked before constructors; imports have their own pins.
pub struct Root {
    host: Arc<()>,
    pin: Import,
    descriptor: Descriptor,
}
impl Root {
    pub fn reference(&self) -> &str {
        &self.pin.service
    }
    pub fn object_id(&self) -> &str {
        &self.pin.object_id
    }
    pub fn digest(&self) -> &str {
        &self.pin.artifact_sha256
    }
}
struct Invocation<'a> {
    root: &'a Root,
    export: &'a str,
    inputs: &'a [&'a str],
    limits: Limits,
}
pub struct Host {
    binder: Binder<mixed::State>,
    roots: Vec<Root>,
    identity: Arc<()>,
    catalog: Arc<RwLock<()>>,
}
pub(in crate::service) struct Effects<'a, D> {
    pub(in crate::service) display: Option<&'a mut (dyn Display + 'a)>,
    pub(in crate::service) records: Option<super::RecordCommand<D>>,
    pub(in crate::service) cl: Option<(
        &'a dyn crate::service::own_services::cl_job::Authorization,
        super::RecordCommand<D>,
    )>,
}
impl Host {
    pub fn new(
        max_jobs: usize,
        max_versions: usize,
        admissions: Vec<Admission>,
    ) -> Result<Self, Error> {
        Self::with_catalog(
            max_jobs,
            max_versions,
            admissions,
            Arc::new(RwLock::new(())),
        )
    }
    pub fn with_catalog(
        max_jobs: usize,
        max_versions: usize,
        admissions: Vec<Admission>,
        catalog: Arc<RwLock<()>>,
    ) -> Result<Self, Error> {
        let identity = Arc::new(());
        let mut roots = vec![];
        let mut registries = vec![];
        for a in admissions {
            let descriptor = a.registry.descriptor().clone();
            let pin = Import {
                alias: "ROOT".into(),
                service: a.reference,
                object_id: a.object_id,
                artifact_sha256: crate::spool::digest(&a.registry.artifact()?),
                export: descriptor.exports[0].clone(),
            };
            if roots.iter().any(|r: &Root| {
                r.pin.service == pin.service
                    && r.pin.object_id == pin.object_id
                    && r.pin.artifact_sha256 == pin.artifact_sha256
            }) {
                return Err(Error::Invalid("Duplicate host admission"));
            }
            roots.push(Root {
                host: identity.clone(),
                pin,
                descriptor,
            });
            registries.push(a.registry);
        }
        Ok(Self {
            binder: Binder::new(max_jobs, max_versions, registries)?,
            roots,
            identity,
            catalog,
        })
    }
    fn invoke_for<'a, D: Driver>(
        &self,
        owner: &Owner,
        job: &Job<mixed::State>,
        session: &'a mut Session<D>,
        invocation: Invocation<'_>,
        out: &mut [u8],
        resources: Effects<'a, D>,
    ) -> Result<usize, Error> {
        let Effects {
            display,
            records,
            cl,
        } = resources;
        let Invocation {
            root,
            export,
            inputs,
            limits,
        } = invocation;
        if !Arc::ptr_eq(&self.identity, &root.host) {
            return Err(Error::Invalid("Root belongs to another host"));
        }
        let export = root
            .descriptor
            .exports
            .iter()
            .find(|e| e.name == export)
            .ok_or(Error::Invalid("Export not in pinned root"))?;
        let mut scope = Scope::new(&self.binder, owner, job, session, display)?;
        scope.record_command = records;
        if let Some((authorization, command)) = cl {
            scope.cl_authorization = Some(authorization);
            scope.cl_command = Some(command);
        }
        let graph = Graph::link_pinned(
            &self.binder,
            owner,
            job,
            &self.catalog,
            &root.pin,
            &root.descriptor,
        )?;
        graph.invoke_with_resources(&mut scope, export, inputs, limits, out)
    }
    pub fn roots(&self) -> &[Root] {
        &self.roots
    }
    /// Catalog mutations coordinated by this host must take its write lock.
    /// This lock does not claim synchronization with an unwired installed host.
    pub fn catalog(&self) -> &RwLock<()> {
        &self.catalog
    }
    /// Trusted host has associated this existing facade with Owner. For the
    /// actual job port use borrow_job, which also checks UID/job/dialect.
    pub fn borrow<'h, 's, D: Driver>(
        &'h self,
        owner: &'h Owner,
        session: &'s mut Session<D>,
    ) -> Result<Caller<'h, 's, D>, Error> {
        Ok(Caller {
            host: self,
            owner,
            job: self.binder.open(owner)?,
            closed: false,
            session,
            records: None,
        })
    }
    #[allow(dead_code)] // Compiled adapter; installed root activation is separate.
    pub(crate) fn borrow_job<'h, 's, 'j>(
        &'h self,
        owner: &'h Owner,
        loan: &'s mut super::job::JobLoan<'j>,
    ) -> Result<Caller<'h, 's, crate::embedded_sql::JobDriver<super::job::BorrowedJob<'j>>>, Error>
    {
        let mut caller = self.borrow(owner, loan.session(owner)?)?;
        enable_record_commands(&mut caller);
        Ok(caller)
    }
}
pub struct Caller<'h, 's, D: Driver> {
    host: &'h Host,
    owner: &'h Owner,
    job: Job<mixed::State>,
    closed: bool,
    session: &'s mut Session<D>,
    records: Option<super::RecordCommand<D>>,
}
impl<D: Driver> Caller<'_, '_, D> {
    /// Caller/callee share explicit transaction/cursor scope and sticky uncertainty.
    pub fn session(&mut self) -> &mut Session<D> {
        self.session
    }
    pub fn invoke<'a>(
        &'a mut self,
        root: &Root,
        export: &str,
        inputs: &[&str],
        limits: Limits,
        out: &mut [u8],
        display: Option<&'a mut (dyn Display + 'a)>,
    ) -> Result<usize, Error> {
        if self.closed {
            return Err(Error::Invalid("Caller already closed"));
        }
        if !Arc::ptr_eq(&self.host.identity, &root.host) {
            return Err(Error::Invalid("Root belongs to another host"));
        }
        self.host.invoke_for(
            self.owner,
            &self.job,
            self.session,
            Invocation {
                root,
                export,
                inputs,
                limits,
            },
            out,
            Effects {
                display,
                records: self.records,
                cl: None,
            },
        )
    }

    /// Return ownership for explicit native disposal. No SQL operation/rollback,
    /// replay or compensation on close or Drop. Busy/error leaves states resident.
    pub fn close(&mut self) -> Result<Vec<mixed::State>, Error> {
        if self.closed {
            return Err(Error::Invalid("Caller already closed"));
        }
        let states = self.host.binder.close(self.owner, &self.job)?;
        self.closed = true;
        Ok(states)
    }
}
#[cfg(test)]
pub(in crate::service::activation::binder) mod tests;

pub(in crate::service) fn enable_record_commands<D>(caller: &mut Caller<'_, '_, D>)
where
    D: for<'c> l400_sql_session::CommandDriver<
            crate::embedded_sql::commands::Command<'c>,
            Output = crate::service::CommandOutput,
        >,
{
    caller.records = Some(super::record_command::<D>);
}

mod cl_only;
