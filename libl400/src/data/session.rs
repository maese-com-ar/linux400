//! Internal service ports for the existing integrated-data contract, not a driver ABI.
use super::{CatalogLookup, Result};
use crate::{embedded_sql::wire, service::CommandOutput};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(crate) type CatalogRow = Vec<Option<String>>;
pub(crate) struct CopyTarget<'a> {
    pub library: &'a str,
    pub name: &'a str,
    pub data: bool,
}

/// Trusted in-process metadata, not client credentials or a driver selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResourceBinding {
    pub uid: u32,
    pub job_id: String,
    pub dialect: ResourceDialect,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResourceDialect {
    PostgreSqlJobV1,
}
/// Sticky in-process SQL resource health owned by the physical job, not a client
/// capability or native Approval. No reset, serialization, I/O or recovery API.
#[derive(Clone)]
pub(crate) struct ResourceHealth(Arc<AtomicBool>);
impl ResourceHealth {
    pub(crate) fn new() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub(crate) fn usable(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    pub(crate) fn poison(&self) {
        self.0.store(false, Ordering::Release);
    }
}
/// One configured engine. UID/job binding comes from the authenticated service.
/// No default implementation, alternative engine, retry, or credential discovery.
pub(crate) trait Engine: Send + Sync {
    #[cfg(test)]
    fn postgres_fixture_database(&self) -> Option<&crate::postgres::Database> {
        None
    }
    /// Resolve only an exact, recent transaction of this same database.
    fn library_restore_committed(&self, _tx: &super::transfer::RestoreTransaction) -> Result<bool> {
        Err(super::Error::Invalid("No library recovery support".into()))
    }
    fn open_session(
        self: Arc<Self>,
        authority: crate::service::DataAuthority,
    ) -> Result<Box<dyn JobSession>>;
}

/// One job owns one session for commands, native SQL, catalog and call scopes.
/// Commands retain the existing CL/record grammar; no Row/ToSql/native handles cross.
/// Catalog rows use the existing service columns and logical i64 object IDs.
/// Authority, transaction and resource lifetime remain the implementation's responsibility.
pub(crate) trait JobSession: CatalogLookup + Send {
    /// Explicit authenticated terminal exit. A regular close is insufficient.
    fn sign_off(&mut self, _job_id: &str, _uid: u32) -> Result<()> {
        Err(super::Error::Invalid(
            "Provider cannot retire private files".into(),
        ))
    }
    /// Explicit owned transport close. Unsupported providers cannot invent success.
    fn close(&mut self) -> Result<()> {
        Err(super::Error::Invalid(
            "Provider has no observed SQL close contract".into(),
        ))
    }
    fn close_observation(&self) -> Option<crate::service::SqlCloseObservation> {
        None
    }
    #[cfg(test)]
    fn postgres_fixture_driver_state(&self) -> Option<(bool, bool)> {
        None
    }
    #[cfg(test)]
    fn postgres_fixture_collect_retained(&mut self) -> Result<bool> {
        Err(super::Error::Invalid("No actual retained driver".into()))
    }
    /// Unknown implementations fail closed, without opening another engine.
    fn resource_binding(&self) -> Option<ResourceBinding> {
        None
    }
    /// Same retained health latch on each view of this existing job.
    fn resource_health(&self) -> Option<ResourceHealth> {
        None
    }
    fn catalog_backend(&self) -> &'static str;
    fn save_files(
        &self,
        _library: &str,
        _selected: Option<&str>,
    ) -> Result<super::transfer::FileSet> {
        Err(super::Error::Invalid(
            "Provider has no file snapshot support".into(),
        ))
    }
    fn save_library(&self, _library: &str) -> Result<Option<super::transfer::FileSet>> {
        Err(super::Error::Invalid("No library snapshot support".into()))
    }
    fn restore_library(
        &self,
        _snapshot: &super::transfer::FileSet,
        _check: &dyn Fn() -> std::io::Result<()>,
        _prepare: &super::transfer::PrepareRestore<'_>,
    ) -> Result<()> {
        Err(super::Error::Invalid(
            "No coordinated restore support".into(),
        ))
    }
    fn restore_files(
        &self,
        _snapshot: &super::transfer::FileSet,
        _check: &dyn Fn() -> std::io::Result<()>,
    ) -> Result<()> {
        Err(super::Error::Invalid(
            "Provider has no file restore support".into(),
        ))
    }
    fn execute_command(&mut self, command: &str, raw: &str, library: &str)
    -> Result<CommandOutput>;
    /// Retained-facade handoff; unsupported providers fail before dispatch.
    fn shared_command(
        &mut self,
        _scope: u64,
        _command: &str,
        _raw: &str,
        _library: &str,
    ) -> std::result::Result<crate::embedded_sql::commands::CommandReply, wire::Fault> {
        Err(wire::Fault::local(
            "0A000",
            "Shared data commands unsupported; not sent",
        ))
    }
    fn authorization_list(
        &self,
        _request: &crate::service::catalog::autl::database::Request,
    ) -> Result<CommandOutput> {
        Err(super::Error::Invalid("Database lists unavailable".into()))
    }
    fn manages_authority(&self, raw: &str) -> Result<bool>;
    fn embedded_exchange(&mut self, request: wire::Request, library: &str) -> wire::Envelope;
    /// A destructive namespace change needs the complete catalog, including
    /// objects the caller cannot enumerate. Unknown providers fail closed.
    fn require_empty_library(&self, _library: &str) -> Result<()> {
        Err(super::Error::Invalid(
            "Cannot verify an empty library".into(),
        ))
    }
    fn catalog_rows(&self, library: &str, filter: &str) -> Result<Vec<CatalogRow>>;
    fn change_catalog(
        &mut self,
        library: &str,
        name: &str,
        expected_id: i64,
        command: &str,
        value: &str,
    ) -> Result<()>;
    fn copy_file(
        &mut self,
        library: &str,
        name: &str,
        expected_id: i64,
        target: CopyTarget<'_>,
    ) -> Result<()>;
    fn check_integrity(
        &mut self,
        library: &str,
        name: &str,
        expected: Option<&str>,
    ) -> Result<CommandOutput>;
    fn enter_call(&mut self);
    fn leave_call(&mut self);
}

pub(crate) fn open_session(
    engine: Option<Arc<dyn Engine>>,
    authority: crate::service::DataAuthority,
) -> Result<Option<Box<dyn JobSession>>> {
    engine
        .map(|engine| engine.open_session(authority))
        .transpose()
}

/// Existing command routing only. A false result retains the service's other
/// handlers; selection and execution errors never fall through.
pub(crate) fn routes_command(session: &dyn JobSession, command: &str, raw: &str) -> Result<bool> {
    Ok((!matches!(
        command,
        "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT"
    ) || session.manages_authority(raw)?)
        && matches!(
            command,
            "STRSQL"
                | "CRTPF"
                | "CRTLF"
                | "DSPPFM"
                | "DSPFFD"
                | "DSPFD"
                | "DSPDBR"
                | "L400DSPJRN"
                | "L400JRNRCV"
                | "WRTPFM"
                | "ADDPFM"
                | "CLRPFM"
                | "GRTOBJAUT"
                | "RVKOBJAUT"
                | "DSPOBJAUT"
                | "CHKOBJAUT"
                | "STRCMTCTL"
                | "L400RCD"
                | "OVRDBF"
                | "DLTOVR"
                | "DSPOVR"
                | "COMMIT"
                | "ROLLBACK"
        ))
}

#[cfg(test)]
mod tests;
