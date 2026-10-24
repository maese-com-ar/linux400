//! Internal service ports for the existing integrated-data contract, not a driver ABI.
use super::{CatalogLookup, Result};
use crate::{embedded_sql::wire, service::CommandOutput};
use std::sync::Arc;

pub(crate) type CatalogRow = Vec<Option<String>>;
pub(crate) struct CopyTarget<'a> {
    pub library: &'a str,
    pub name: &'a str,
    pub data: bool,
}

/// One configured engine. UID/job binding comes from the authenticated service.
/// No default implementation, alternative engine, retry, or credential discovery.
pub(crate) trait Engine: Send + Sync {
    fn open_session(self: Arc<Self>, uid: u32, job_id: &str) -> Result<Box<dyn JobSession>>;
}

/// One job owns one session for commands, native SQL, catalog and call scopes.
/// Commands retain the existing CL/record grammar; no Row/ToSql/native handles cross.
/// Catalog rows use the existing service columns and logical i64 object IDs.
/// Authority, transaction and resource lifetime remain the implementation's responsibility.
pub(crate) trait JobSession: CatalogLookup + Send {
    fn catalog_backend(&self) -> &'static str;
    fn execute_command(&mut self, command: &str, raw: &str, library: &str)
    -> Result<CommandOutput>;
    fn manages_authority(&self, raw: &str) -> bool;
    fn embedded_exchange(&mut self, request: wire::Request, library: &str) -> wire::Envelope;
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
    uid: u32,
    job_id: &str,
) -> Result<Option<Box<dyn JobSession>>> {
    engine
        .map(|engine| engine.open_session(uid, job_id))
        .transpose()
}

/// Existing command routing only. A false result retains the service's other
/// handlers; an execution error from a selected provider never falls through.
pub(crate) fn routes_command(session: &dyn JobSession, command: &str, raw: &str) -> bool {
    (!matches!(
        command,
        "GRTOBJAUT" | "RVKOBJAUT" | "DSPOBJAUT" | "CHKOBJAUT"
    ) || session.manages_authority(raw))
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
        )
}

#[cfg(test)]
mod tests;
