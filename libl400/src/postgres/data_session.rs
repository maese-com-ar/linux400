//! Delegate the existing integrated-data implementation without opening extra sessions.
use super::{Database, Job, admin::Sql};
use crate::{
    data::{CatalogRow, CopyTarget, Engine, JobSession, Result},
    embedded_sql::wire,
    service::CommandOutput,
};
use std::sync::Arc;

impl Engine for Database {
    fn library_restore_committed(
        &self,
        tx: &crate::data::transfer::RestoreTransaction,
    ) -> Result<bool> {
        Database::library_restore_committed(self, tx)
    }
    #[cfg(test)]
    fn postgres_fixture_database(&self) -> Option<&Database> {
        Some(self)
    }
    fn open_session(
        self: Arc<Self>,
        authority: crate::service::DataAuthority,
    ) -> Result<Box<dyn JobSession>> {
        self.open_job_with_authority(authority)
            .map(|job| Box::new(job) as Box<dyn JobSession>)
    }
}
impl JobSession for Job {
    fn sign_off(&mut self, job_id: &str, uid: u32) -> Result<()> {
        self.retire_private_files(job_id, uid)
    }
    fn authorization_list(
        &self,
        request: &crate::service::catalog::autl::database::Request,
    ) -> Result<CommandOutput> {
        Job::authorization_list(self, request)
    }
    fn close(&mut self) -> Result<()> {
        Job::close(self)
    }
    fn close_observation(&self) -> Option<crate::service::SqlCloseObservation> {
        self.client.as_ref()?.observation().map(Into::into)
    }
    #[cfg(test)]
    fn postgres_fixture_driver_state(&self) -> Option<(bool, bool)> {
        self.client.as_ref().map(|c| c.fixture_driver_state())
    }
    #[cfg(test)]
    fn postgres_fixture_collect_retained(&mut self) -> Result<bool> {
        self.client
            .as_ref()
            .ok_or_else(|| super::invalid("No actual driver"))?
            .fixture_collect_retained()
    }
    fn resource_binding(&self) -> Option<crate::data::ResourceBinding> {
        Some(crate::data::ResourceBinding {
            uid: self.uid,
            job_id: self.job_id.clone(),
            dialect: crate::data::ResourceDialect::PostgreSqlJobV1,
        })
    }
    fn resource_health(&self) -> Option<crate::data::ResourceHealth> {
        Some(self.resource_health.clone())
    }
    fn catalog_backend(&self) -> &'static str {
        "postgresql"
    }
    fn execute_command(
        &mut self,
        command: &str,
        raw: &str,
        library: &str,
    ) -> Result<CommandOutput> {
        super::commands::execute(self, command, raw, library)
    }
    fn shared_command(
        &mut self,
        scope: u64,
        command: &str,
        raw: &str,
        library: &str,
    ) -> std::result::Result<crate::embedded_sql::commands::CommandReply, wire::Fault> {
        self.shared_data_command(scope, command, raw, library)
    }
    fn manages_authority(&self, raw: &str) -> Result<bool> {
        super::commands::manages_authority(self, raw)
    }
    fn embedded_exchange(&mut self, request: wire::Request, library: &str) -> wire::Envelope {
        Job::embedded_exchange(self, request, library)
    }
    fn require_empty_library(&self, library: &str) -> Result<()> {
        let library = super::name(library)?;
        let occupied: bool = self
            .admin()?
            .query_one(
                "SELECT EXISTS(SELECT FROM l400_catalog.objects WHERE library=$1)",
                &[&library],
            )?
            .get(0);
        if occupied {
            return Err(super::invalid("Library is not empty"));
        }
        Ok(())
    }
    fn catalog_rows(&self, library: &str, filter: &str) -> Result<Vec<CatalogRow>> {
        Job::catalog_rows(self, library, filter)
    }
    fn change_catalog(
        &mut self,
        library: &str,
        name: &str,
        expected_id: i64,
        command: &str,
        value: &str,
    ) -> Result<()> {
        Job::change_catalog(self, library, name, expected_id, command, value)
    }
    fn copy_file(
        &mut self,
        library: &str,
        name: &str,
        expected_id: i64,
        target: CopyTarget<'_>,
    ) -> Result<()> {
        Job::copy_file(self, library, name, expected_id, target)
    }
    fn save_files(
        &self,
        library: &str,
        selected: Option<&str>,
    ) -> Result<crate::data::transfer::FileSet> {
        Job::save_files(self, library, selected)
    }
    fn save_library(&self, library: &str) -> Result<Option<crate::data::transfer::FileSet>> {
        Job::save_library(self, library)
    }
    fn restore_library(
        &self,
        snapshot: &crate::data::transfer::FileSet,
        check: &dyn Fn() -> std::io::Result<()>,
        prepare: &crate::data::transfer::PrepareRestore<'_>,
    ) -> Result<()> {
        Job::restore_files(self, snapshot, check, Some(prepare))
    }
    fn restore_files(
        &self,
        snapshot: &crate::data::transfer::FileSet,
        check: &dyn Fn() -> std::io::Result<()>,
    ) -> Result<()> {
        Job::restore_files(self, snapshot, check, None)
    }
    fn check_integrity(
        &mut self,
        library: &str,
        name: &str,
        expected: Option<&str>,
    ) -> Result<CommandOutput> {
        Job::check_integrity(self, library, name, expected).map(|report| report.output())
    }
    fn enter_call(&mut self) {
        Job::enter_call(self);
    }
    fn leave_call(&mut self) {
        Job::leave_call(self);
    }
}
