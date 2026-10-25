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
pub(crate) struct JobLoan<'a> {
    owner: Owner,
    session: Session<JobDriver<BorrowedJob<'a>>>,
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
            session: Session::new(driver),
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
        Ok(&mut self.session)
    }
}

impl Drop for JobLoan<'_> {
    fn drop(&mut self) {
        // Metadata only. An invalid/lost acknowledgement must not be healed by
        // constructing another adapter over a still-known physical transaction.
        // Never query, close, commit/rollback, reconnect, replay or invoke native.
        if !self.session.is_usable()
            || self.session.transaction_state() == sql::TransactionState::Unknown
        {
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
