//! In-process adapter to the already authenticated job's configured SQL port.
//! Caller owns this facade for its entire scope; callees only reborrow it. No
//! connection, credential discovery, textual commands, reconnect or reset API.
//! Installed root/worker activation remains unwired and is not executed by tests.
#![allow(dead_code)] // Internal host integration port, not installed activation.
use super::*;
use crate::{
    data::{JobSession, ResourceBinding, ResourceDialect, ResourceHealth},
    embedded_sql::{JobDriver, Transport, wire},
};
pub(crate) struct BorrowedJob<'a> {
    job: &'a mut dyn JobSession,
    binding: ResourceBinding,
    library: String,
    owner: Owner,
}
impl Transport for BorrowedJob<'_> {
    fn exchange(&mut self, request: &wire::Request) -> Result<wire::Envelope, String> {
        self.owner.fresh().map_err(|e| e.to_string())?;
        if self.job.resource_binding().as_ref() != Some(&self.binding)
            || self.job.catalog_backend() != "postgresql"
        {
            return Err("Borrowed SQL job/dialect association changed; no request sent".into());
        }
        wire::encode(request).map_err(|e| e.message)?;
        // Exact typed channel, same physical job. Driver validates scope/backend/
        // envelope and preserves failed/unknown states; no translation or replay.
        Ok(self.job.embedded_exchange(request.clone(), &self.library))
    }
}
impl crate::embedded_sql::commands::CommandTransport for BorrowedJob<'_> {
    fn command(
        &mut self,
        scope: u64,
        command: &str,
        raw: &str,
    ) -> Result<crate::embedded_sql::commands::CommandReply, wire::Fault> {
        self.owner
            .fresh()
            .map_err(|e| wire::Fault::local("08003", e.to_string()))?;
        if self.job.resource_binding().as_ref() != Some(&self.binding)
            || self.job.catalog_backend() != "postgresql"
        {
            return Err(wire::Fault::local(
                "08003",
                "Shared job binding changed; not sent",
            ));
        }
        let health = self
            .job
            .resource_health()
            .ok_or_else(|| wire::Fault::local("08003", "Shared job health absent; not sent"))?;
        if !health.usable() {
            return Err(wire::Fault::local("08003", "Shared job ended; not sent"));
        }
        let result = self.job.shared_command(scope, command, raw, &self.library);
        if self.job.resource_binding().as_ref() != Some(&self.binding)
            || self.owner.fresh().is_err()
            || !self.job.resource_health().is_some_and(|h| h.same(&health))
        {
            return Err(wire::Fault::unknown(
                "Shared job association changed during command; no replay",
            ));
        }
        result
    }
}
pub(crate) struct JobLoan<'a> {
    owner: Owner,
    session: Option<Session<JobDriver<BorrowedJob<'a>>>>,
    health: ResourceHealth,
}
impl<'a> JobLoan<'a> {
    /// Root constructs exactly once and retains this facade across all service
    /// entries and caller SQL. Dropping it performs no transaction/cursor cleanup.
    /// Reconstructing it per callee is not the host contract.
    pub(crate) fn borrow(
        owner: &Owner,
        job: &'a mut dyn JobSession,
        library: &str,
    ) -> Result<Self, ActivationError> {
        owner.fresh()?;
        if crate::object::validate_object_name(library).is_err()
            || library != library.to_ascii_uppercase()
        {
            return Err(ActivationError::Invalid(
                "Canonical current SQL library required",
            ));
        }
        let binding = job.resource_binding().ok_or(ActivationError::Invalid(
            "Job has no supported resource binding",
        ))?;
        if binding.uid != owner.uid || binding.job_id != owner.job().as_str() {
            return Err(ActivationError::OwnerChanged);
        }
        if binding.dialect != ResourceDialect::PostgreSqlJobV1
            || job.catalog_backend() != "postgresql"
        {
            return Err(ActivationError::Invalid(
                "Configured SQL dialect has no resource adapter",
            ));
        }
        // Selection is explicit and restricted to the current protocol. This is
        // not a neutral SQL driver or an implementation/fallback for Db2.
        let health = job.resource_health().ok_or(ActivationError::Invalid(
            "Job has no retained SQL resource health",
        ))?;
        if !health.usable() {
            return Err(ActivationError::Unavailable);
        }
        let transport = BorrowedJob {
            job,
            binding,
            library: library.into(),
            owner: owner.clone(),
        };
        let driver = JobDriver::new(transport).map_err(|e| {
            health.poison();
            ActivationError::Provider(format!("Borrowed SQL status unavailable; no retry: {e}"))
        })?;
        Ok(Self {
            owner: owner.clone(),
            session: Some(Session::new(driver)),
            health,
        })
    }
    pub(crate) fn session(
        &mut self,
        owner: &Owner,
    ) -> Result<&mut Session<JobDriver<BorrowedJob<'a>>>, ActivationError> {
        if owner != &self.owner {
            return Err(ActivationError::OwnerChanged);
        }
        owner.fresh()?;
        self.session.as_mut().ok_or(ActivationError::Closed)
    }
}

pub(crate) struct Parked {
    owner: Owner,
    binding: ResourceBinding,
    library: String,
    health: ResourceHealth,
    facade: Option<Session<crate::embedded_sql::ParkedDriver>>,
}
impl JobLoan<'_> {
    pub(crate) fn park(mut self) -> Result<Parked, ActivationError> {
        let facade = self.session.take().ok_or(ActivationError::Closed)?;
        let mut transport = None;
        let facade = facade.map_driver(|d| {
            let (p, t) = d.park();
            transport = Some(t);
            p
        });
        let t = transport.ok_or(ActivationError::Unavailable)?;
        Ok(Parked {
            owner: self.owner.clone(),
            binding: t.binding,
            library: t.library,
            health: self.health.clone(),
            facade: Some(facade),
        })
    }
}
impl Parked {
    pub(crate) fn poison(&self) {
        self.health.poison();
    }
    pub(crate) fn validate(
        &self,
        owner: &Owner,
        job: &dyn JobSession,
        library: &str,
    ) -> Result<(), ActivationError> {
        owner.fresh()?;
        if &self.owner != owner
            || self.library != library
            || job.resource_binding().as_ref() != Some(&self.binding)
            || job.catalog_backend() != "postgresql"
            || !job.resource_health().is_some_and(|h| h.same(&self.health))
        {
            return Err(ActivationError::OwnerChanged);
        }
        if !self.health.usable() {
            return Err(ActivationError::Unavailable);
        }
        Ok(())
    }
    pub(in crate::service) fn change_library(
        &mut self,
        owner: &Owner,
        job: &mut dyn JobSession,
        old: &str,
        next: &str,
    ) -> Result<(), ActivationError> {
        self.validate(owner, job, old)?;
        self.with_job(owner, job, |s| {
            if s.is_usable() && s.transaction_state() != sql::TransactionState::Unknown {
                Ok(())
            } else {
                Err(ActivationError::Unavailable)
            }
        })?;
        if crate::object::validate_object_name(next).is_err() || next != next.to_ascii_uppercase() {
            return Err(ActivationError::Invalid("Canonical SQL library required"));
        }
        // Transport context only; existing SQL portals and pinned record handles
        // keep their original identity. Search path is applied on next statement.
        self.library = next.into();
        Ok(())
    }
    pub(crate) fn library_matches(&self, library: &str) -> bool {
        self.library == library
    }
    pub(crate) fn with_job<R>(
        &mut self,
        owner: &Owner,
        job: &mut dyn JobSession,
        body: impl FnOnce(&mut Session<JobDriver<BorrowedJob<'_>>>) -> Result<R, ActivationError>,
    ) -> Result<R, ActivationError> {
        owner.fresh()?;
        if &self.owner != owner
            || job.resource_binding().as_ref() != Some(&self.binding)
            || job.catalog_backend() != "postgresql"
            || !job.resource_health().is_some_and(|h| h.same(&self.health))
        {
            return Err(ActivationError::OwnerChanged);
        }
        if !self.health.usable() {
            return Err(ActivationError::Unavailable);
        }
        let parked = self.facade.take().ok_or(ActivationError::Busy)?;
        // If trusted host code unwinds before returning the facade, this guard
        // poisons metadata only; no recovery/SQL/native call in Drop.
        struct Guard(ResourceHealth, bool);
        impl Drop for Guard {
            fn drop(&mut self) {
                if !self.1 {
                    self.0.poison();
                }
            }
        }
        let mut guard = Guard(self.health.clone(), false);
        let t = BorrowedJob {
            job,
            binding: self.binding.clone(),
            library: self.library.clone(),
            owner: owner.clone(),
        };
        let mut facade = parked.map_driver(|p| p.attach(t));
        let result = body(&mut facade);
        if !facade.is_usable() || facade.transaction_state() == sql::TransactionState::Unknown {
            self.health.poison();
        }
        self.facade = Some(facade.map_driver(|d| d.park().0));
        guard.1 = true;
        result
    }
}

impl Drop for JobLoan<'_> {
    fn drop(&mut self) {
        // Metadata only. An invalid/lost acknowledgement must not be healed by
        // constructing another adapter over a still-known physical transaction.
        // Never query, close, commit/rollback, reconnect, replay or invoke native.
        if self.session.as_ref().is_some_and(|s| {
            !s.is_usable() || s.transaction_state() == sql::TransactionState::Unknown
        }) {
            self.health.poison();
        }
    }
}

impl crate::service::Session {
    /// Compiled host connection only; installation/worker entry does not call it
    /// yet. A writer snapshot has no database and is rejected. This method borrows
    /// the exact database field, never its clone, and validates the Session owner.
    pub(in crate::service) fn borrow_resource_sql(
        &mut self,
        owner: &Owner,
    ) -> Result<JobLoan<'_>, ActivationError> {
        let actual = Owner::from_authenticated_parts(
            self.context.root.clone(),
            crate::scheduler::SessionId::try_from(self.job_id.clone())
                .map_err(|_| ActivationError::OwnerChanged)?,
            self.peer,
            self.context.identity.clone(),
        )?;
        if &actual != owner {
            return Err(ActivationError::OwnerChanged);
        }
        let job = self
            .database
            .as_deref_mut()
            .ok_or(ActivationError::Invalid(
                "Caller has no configured SQL job session",
            ))?;
        JobLoan::borrow(owner, job, &self.context.current_library)
    }
}
