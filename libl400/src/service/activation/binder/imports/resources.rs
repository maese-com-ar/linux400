//! Explicit Rust-only caller resource loans, no native ABI2 reinterpretation.
//! Trusted host supplies an already associated session and reviewed display.
use super::{
    Arguments, Budget, Descriptor, EntryPoint, Export, Graph, Import, Job, MAX_COPY_OUT, Owner,
    Profile, Registry, Reply, ResolvedExport, Target,
};
use crate::{display_exchange as display, service::activation::Error as ActivationError};
use l400_dspf::{DisplayError, FieldError, Submission};
use l400_rpg_frontend::sql::{HostFrame, SqlPlan};
use l400_sql_session::{self as sql, Driver, Session};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, fmt, sync::Arc};
pub mod host;
pub(crate) mod job;
pub mod mixed;
pub const ABI: &str = "l400-service-borrowed-resources-v1";
pub const CONTEXT: &str = "borrowed-resources-v1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayContract {
    pub alias: String,
    pub reference: String,
    pub object_id: String,
    pub manifest_sha256: String,
}
impl DisplayContract {
    fn validate(&self) -> Result<(), ActivationError> {
        let (lib, name) = self
            .reference
            .split_once('/')
            .ok_or(ActivationError::Invalid(
                "Explicit display reference required",
            ))?;
        l400_format_file::FileName::new(lib, name)
            .map_err(|_| ActivationError::Invalid("Canonical display reference required"))?;
        if lib == "QTEMP"
            || !super::super::name(&self.alias)
            || self.object_id.is_empty()
            || self.object_id.len() > 128
            || !self.object_id.bytes().all(|b| b.is_ascii_graphic())
            || !crate::compiler::rpg_descriptor::sha256_text(&self.manifest_sha256)
        {
            return Err(ActivationError::Invalid(
                "Display loan identity/alias/digest",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    #[serde(default, skip_serializing_if = "is_false")]
    pub cl: bool,
    pub sql: bool,
    pub display: Option<DisplayContract>,
}
fn is_false(value: &bool) -> bool {
    !*value
}
impl Requirements {
    pub fn validate(&self) -> Result<(), ActivationError> {
        if !self.cl && !self.sql && self.display.is_none() {
            return Err(ActivationError::Invalid(
                "At least one explicit resource capability required",
            ));
        }
        if let Some(d) = &self.display {
            d.validate()?;
        }
        Ok(())
    }
}
pub fn descriptor(provider: String, producer: String, exports: Vec<Export>) -> Descriptor {
    Descriptor {
        descriptor_version: 3,
        abi: ABI.into(),
        provider,
        producer,
        target: Target::current(),
        exports,
    }
}
pub fn profile(imports: Vec<Import>) -> Profile {
    Profile {
        profile_version: 2,
        context: CONTEXT.into(),
        imports,
    }
}
pub type Entry<S> =
    fn(&mut S, &mut Arguments<'_>, &mut Context<'_, '_, S>) -> Result<Option<String>, String>;
pub struct LinkedExport<S> {
    pub contract: Export,
    pub entry: Entry<S>,
}
pub fn registry<S>(
    descriptor: Descriptor,
    profile: Profile,
    requirements: Requirements,
    payload: Vec<u8>,
    exports: Vec<LinkedExport<S>>,
    factory: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<S>, ActivationError> {
    descriptor.validate()?;
    profile.bytes()?;
    requirements.validate()?;
    if descriptor.descriptor_version != 3
        || profile.profile_version != 2
        || profile.context != CONTEXT
        || payload.is_empty()
        || exports.len() != descriptor.exports.len()
        || !exports
            .iter()
            .zip(&descriptor.exports)
            .all(|(a, b)| a.contract == *b)
    {
        return Err(ActivationError::Invalid(
            "Typed resource registration/profile/entry table",
        ));
    }
    let metadata = serde_json::to_vec(&requirements)
        .map_err(|_| ActivationError::Invalid("Resource requirement encoding"))?;
    let mut body = b"L400RESOURCECAPS1".to_vec();
    body.extend((metadata.len() as u32).to_le_bytes());
    body.extend(metadata);
    body.extend(payload);
    let bound = super::bound_payload(&profile, &body)?;
    super::super::Artifact::encode(&descriptor, &bound)?;
    Ok(Registry {
        descriptor,
        payload: bound,
        exports: exports
            .into_iter()
            .map(|e| ResolvedExport {
                contract: e.contract,
                entry: EntryPoint::Resources(e.entry),
            })
            .collect(),
        profile: Some(profile),
        resource_requirements: Some(requirements),
        factory: Box::new(factory),
    })
}
#[derive(Debug)]
pub enum Error {
    Activation(ActivationError),
    Sql(sql::Failure),
    Display(display::Error),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Activation(e) => write!(f, "{e}"),
            Self::Sql(e) => write!(f, "{e}"),
            Self::Display(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<ActivationError> for Error {
    fn from(e: ActivationError) -> Self {
        Self::Activation(e)
    }
}
mod sealed {
    pub trait Display {}
}
/// Only an existing CatalogedExchange may provide display admission. Channel
/// authentication remains the trusted host/catalog's responsibility, not metadata.
pub trait Display: sealed::Display {
    fn contract(&self) -> &DisplayContract;
    fn owner(&self) -> &display::Owner;
    fn run(
        &mut self,
        data: &mut display::ProgramData,
        validator: &mut dyn FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, display::Error>;
}
type DisplayFinish<T> =
    fn(&mut T, Result<&display::Completion, &display::Error>) -> Result<(), String>;
pub struct DisplayLoan<'a, C, T> {
    contract: DisplayContract,
    owner: display::Owner,
    prepared: Option<display::CatalogedExchange>,
    catalog: &'a mut C,
    transport: &'a mut T,
    finish: Option<DisplayFinish<T>>,
}
impl<'a, C: display::CatalogSession, T: display::DisplayTransport> DisplayLoan<'a, C, T> {
    pub fn new(
        alias: String,
        prepared: display::CatalogedExchange,
        catalog: &'a mut C,
        transport: &'a mut T,
    ) -> Result<Self, ActivationError> {
        let (id, digest) = prepared.identity();
        let contract = DisplayContract {
            alias,
            reference: prepared.model().file().to_string(),
            object_id: id.into(),
            manifest_sha256: digest.into(),
        };
        contract.validate()?;
        Ok(Self {
            contract,
            owner: prepared.owner().clone(),
            prepared: Some(prepared),
            catalog,
            transport,
            finish: None,
        })
    }
    /// Trusted host completion barrier: stage program records until an explicit
    /// transport finish succeeds. Does not authenticate the supplied channel.
    pub fn with_completion(mut self, finish: DisplayFinish<T>) -> Self {
        self.finish = Some(finish);
        self
    }
}
impl<C, T> sealed::Display for DisplayLoan<'_, C, T> {}
impl<C: display::CatalogSession, T: display::DisplayTransport> Display for DisplayLoan<'_, C, T> {
    fn contract(&self) -> &DisplayContract {
        &self.contract
    }
    fn owner(&self) -> &display::Owner {
        &self.owner
    }
    fn run(
        &mut self,
        data: &mut display::ProgramData,
        validator: &mut dyn FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, display::Error> {
        let operation = self.prepared.take().ok_or_else(|| {
            display::Error::Configuration(
                "Display loan consumed; prepare explicitly, no replay".into(),
            )
        })?;
        let mut staged = data.clone();
        let result = operation.run(self.catalog, &mut staged, self.transport, validator);
        if let Some(finish) = self.finish {
            finish(self.transport, result.as_ref())
                .map_err(|e| display::Error::Channel(std::io::Error::other(e)))?;
        }
        if result.is_ok() {
            *data = staged;
        }
        result
    }
}
/// Borrow one caller-owned SQL Session and optional single-use display. No new
/// physical connection, driver/session reconstruction, END/cleanup on return.
/// This trusted constructor associates resources supplied by the host; it cannot
/// authenticate an arbitrary Driver or CatalogSession supplied by untrusted code.
pub struct Scope<'a, D> {
    owner: Owner,
    job_identity: Arc<()>,
    sql: RefCell<&'a mut Session<D>>,
    display: RefCell<Option<&'a mut dyn Display>>,
    display_contract: Option<DisplayContract>,
    record_command: Option<RecordCommand<D>>,
    cl_authorization: Option<&'a dyn crate::service::own_services::cl_job::Authorization>,
    cl_command: Option<RecordCommand<D>>,
}
pub(crate) type RecordCommand<D> =
    fn(&mut Session<D>, &str) -> Result<crate::service::CommandOutput, sql::Failure>;
pub(crate) fn record_command<D>(
    session: &mut Session<D>,
    raw: &str,
) -> Result<crate::service::CommandOutput, sql::Failure>
where
    D: for<'c> sql::CommandDriver<
            crate::embedded_sql::commands::Command<'c>,
            Output = crate::service::CommandOutput,
        >,
{
    session.execute_command(crate::embedded_sql::commands::Command {
        name: "L400RCD",
        raw,
    })
}
pub(crate) fn cl_command<D>(
    session: &mut Session<D>,
    raw: &str,
) -> Result<crate::service::CommandOutput, sql::Failure>
where
    D: for<'c> sql::CommandDriver<
            crate::embedded_sql::commands::Command<'c>,
            Output = crate::service::CommandOutput,
        >,
{
    session.execute_command(crate::embedded_sql::commands::Command {
        name: "STRSQL",
        raw,
    })
}
impl<'a, D: Driver> Scope<'a, D> {
    pub fn new<S>(
        binder: &super::super::Binder<S>,
        owner: &Owner,
        job: &Job<S>,
        sql: &'a mut Session<D>,
        display: Option<&'a mut dyn Display>,
    ) -> Result<Self, ActivationError> {
        owner.fresh()?;
        let j = binder.manager.job(owner, &job.handle, false)?;
        if let Some(d) = display.as_ref()
            && (d.owner().session != *owner.job()
                || d.owner().uid != owner.uid
                || d.owner().profile != owner.identity.profile)
        {
            return Err(ActivationError::OwnerChanged);
        }
        let display_contract = display.as_ref().map(|d| d.contract().clone());
        Ok(Self {
            owner: owner.clone(),
            job_identity: j.resource_identity.clone(),
            sql: RefCell::new(sql),
            display: RefCell::new(display),
            display_contract,
            record_command: None,
            cl_authorization: None,
            cl_command: None,
        })
    }
    /// Existing caller may perform explicit operations outside a service call.
    pub fn session(&mut self) -> &mut Session<D> {
        self.sql.get_mut()
    }
}
// Shared access allows nested services to reborrow the same loan. Each actual
// backend operation has a short exclusive dynamic borrow; reentry fails Busy.
pub(super) trait Access {
    fn cl_authorization(&self) -> Option<&dyn crate::service::own_services::cl_job::Authorization> {
        None
    }
    fn cl_sql(&self, _: &str) -> Result<crate::service::CommandOutput, Error> {
        Err(ActivationError::Invalid("Authenticated CL command port absent").into())
    }
    fn verify(&self, owner: &Owner, job_identity: &Arc<()>) -> Result<(), ActivationError>;
    fn usable(&self) -> Result<bool, ActivationError>;
    fn record(&self, raw: &str) -> Result<crate::service::CommandOutput, Error>;
    fn reject_record(&self) -> Result<(), Error>;
    fn sql_run(&self, plan: &SqlPlan, frame: &mut HostFrame) -> Result<sql::Completion, Error>;
    fn transaction(&self, operation: sql::Transaction)
    -> Result<sql::TransactionCompletion, Error>;
    fn transaction_state(&self) -> Result<sql::TransactionState, Error>;
    fn open_cursor(&self, plan: &SqlPlan, frame: &HostFrame) -> Result<sql::Cursor, Error>;
    fn fetch_next(
        &self,
        cursor: &sql::Cursor,
        frame: &mut HostFrame,
    ) -> Result<sql::Completion, Error>;
    fn fetch_into(
        &self,
        cursor: &sql::Cursor,
        output: &l400_rpg_frontend::sql::RowBinding,
        frame: &mut HostFrame,
    ) -> Result<sql::Completion, Error>;
    fn owns_cursor(&self, cursor: &sql::Cursor) -> Result<bool, Error>;
    fn close_cursor(&self, cursor: &sql::Cursor) -> Result<sql::Completion, Error>;
    fn display_contract(&self) -> Option<&DisplayContract>;
    fn display(
        &self,
        data: &mut display::ProgramData,
        validator: &mut dyn FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, Error>;
}
impl<D: Driver> Scope<'_, D> {
    fn with_sql<T>(
        &self,
        op: impl FnOnce(&mut Session<D>) -> Result<T, sql::Failure>,
    ) -> Result<T, Error> {
        let mut session = self
            .sql
            .try_borrow_mut()
            .map_err(|_| ActivationError::Busy)?;
        op(&mut session).map_err(Error::Sql)
    }
}
impl<D: Driver> Access for Scope<'_, D> {
    fn cl_authorization(&self) -> Option<&dyn crate::service::own_services::cl_job::Authorization> {
        self.cl_authorization
    }
    fn cl_sql(&self, raw: &str) -> Result<crate::service::CommandOutput, Error> {
        let command = self
            .cl_command
            .ok_or(ActivationError::Invalid("Authenticated CL SQL port absent"))?;
        self.with_sql(|sql| command(sql, raw))
    }
    fn verify(&self, owner: &Owner, token: &Arc<()>) -> Result<(), ActivationError> {
        if self.owner != *owner || !Arc::ptr_eq(token, &self.job_identity) {
            return Err(ActivationError::OwnerChanged);
        }
        if !self.usable()? {
            return Err(ActivationError::Unavailable);
        }
        Ok(())
    }
    fn usable(&self) -> Result<bool, ActivationError> {
        Ok(self
            .sql
            .try_borrow()
            .map_err(|_| ActivationError::Busy)?
            .is_usable())
    }
    fn record(&self, raw: &str) -> Result<crate::service::CommandOutput, Error> {
        let command = self.record_command.ok_or(ActivationError::Invalid(
            "Caller record capability unavailable",
        ))?;
        self.with_sql(|s| command(s, raw))
    }
    fn reject_record(&self) -> Result<(), Error> {
        self.with_sql(|s| {
            s.reject_uncertain();
            Ok(())
        })
    }
    fn sql_run(&self, p: &SqlPlan, f: &mut HostFrame) -> Result<sql::Completion, Error> {
        self.with_sql(|s| s.run(p, f))
    }
    fn transaction(&self, o: sql::Transaction) -> Result<sql::TransactionCompletion, Error> {
        self.with_sql(|s| s.transaction(o))
    }
    fn transaction_state(&self) -> Result<sql::TransactionState, Error> {
        Ok(self
            .sql
            .try_borrow()
            .map_err(|_| ActivationError::Busy)?
            .transaction_state())
    }
    fn open_cursor(&self, p: &SqlPlan, f: &HostFrame) -> Result<sql::Cursor, Error> {
        self.with_sql(|s| s.open_cursor(p, f))
    }
    fn fetch_next(&self, c: &sql::Cursor, f: &mut HostFrame) -> Result<sql::Completion, Error> {
        self.with_sql(|s| s.fetch_next(c, f))
    }
    fn fetch_into(
        &self,
        c: &sql::Cursor,
        o: &l400_rpg_frontend::sql::RowBinding,
        f: &mut HostFrame,
    ) -> Result<sql::Completion, Error> {
        self.with_sql(|s| s.fetch_next_into(c, o, f))
    }
    fn owns_cursor(&self, c: &sql::Cursor) -> Result<bool, Error> {
        Ok(self
            .sql
            .try_borrow()
            .map_err(|_| ActivationError::Busy)?
            .owns_cursor(c))
    }
    fn close_cursor(&self, c: &sql::Cursor) -> Result<sql::Completion, Error> {
        self.with_sql(|s| s.close_cursor(c))
    }
    fn display_contract(&self) -> Option<&DisplayContract> {
        self.display_contract.as_ref()
    }
    fn display(
        &self,
        data: &mut display::ProgramData,
        v: &mut dyn FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, Error> {
        self.display
            .try_borrow_mut()
            .map_err(|_| ActivationError::Busy)?
            .as_deref_mut()
            .ok_or_else(|| display::Error::Configuration("No caller display loan".into()))
            .map_err(Error::Display)?
            .run(data, v)
            .map_err(Error::Display)
    }
}
pub struct Context<'a, 'g, S> {
    pub(in crate::service::activation::binder) inner: super::Context<'a, 'g, S>,
}
impl<S> Context<'_, '_, S> {
    pub fn work(&mut self, units: u64) -> Result<(), String> {
        self.inner.work(units)
    }
    pub fn enter_local(&mut self) -> Result<(), String> {
        self.inner.enter_local()
    }
    pub fn leave_local(&mut self) {
        self.inner.leave_local()
    }
    pub fn invoke(
        &mut self,
        alias: &str,
        input: &[&str],
        accept: impl FnOnce(Reply),
    ) -> Result<(), String> {
        self.inner.invoke(alias, input, accept)
    }
    fn access<T>(
        &mut self,
        sql: bool,
        alias: Option<&str>,
        op: impl FnOnce(&dyn Access) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.inner.budget.work(1)?;
        self.inner.graph.check()?;
        let requirements = self.inner.graph.nodes[self.inner.node]
            .service
            .registry
            .resource_requirements
            .as_ref()
            .ok_or(ActivationError::Invalid("Missing resource requirements"))?;
        let token = self
            .inner
            .graph
            .binder
            .manager
            .job(self.inner.graph.owner, &self.inner.graph.job.handle, false)?
            .resource_identity
            .clone();
        let Some(access) = self.inner.resources else {
            self.inner.budget.rejected = true;
            return Err(ActivationError::Invalid("Missing caller resources").into());
        };
        if let Err(e) = access.verify(self.inner.graph.owner, &token) {
            self.inner.budget.rejected = true;
            return Err(e.into());
        }
        if sql && !requirements.sql
            || alias.is_some_and(|a| {
                requirements
                    .display
                    .as_ref()
                    .is_none_or(|d| d.alias != a || access.display_contract() != Some(d))
            })
        {
            self.inner.budget.rejected = true;
            return Err(
                ActivationError::Invalid("Undeclared or incompatible resource capability").into(),
            );
        }
        let outcome = op(access);
        // A caught uncertain SQL outcome can never publish a successful reply.
        if !access.usable()? {
            self.inner.budget.rejected = true;
        }
        self.inner.graph.check()?;
        outcome
    }
    pub fn sql(&mut self, plan: &SqlPlan, frame: &mut HostFrame) -> Result<sql::Completion, Error> {
        self.access(true, None, |r| r.sql_run(plan, frame))
    }
    pub fn transaction(
        &mut self,
        op: sql::Transaction,
    ) -> Result<sql::TransactionCompletion, Error> {
        self.access(true, None, |r| r.transaction(op))
    }
    pub fn transaction_state(&mut self) -> Result<sql::TransactionState, Error> {
        self.access(true, None, |r| r.transaction_state())
    }
    pub fn open_cursor(&mut self, plan: &SqlPlan, frame: &HostFrame) -> Result<sql::Cursor, Error> {
        self.access(true, None, |r| r.open_cursor(plan, frame))
    }
    pub fn fetch_next(
        &mut self,
        cursor: &sql::Cursor,
        frame: &mut HostFrame,
    ) -> Result<sql::Completion, Error> {
        self.access(true, None, |r| r.fetch_next(cursor, frame))
    }
    pub fn fetch_into(
        &mut self,
        cursor: &sql::Cursor,
        output: &l400_rpg_frontend::sql::RowBinding,
        frame: &mut HostFrame,
    ) -> Result<sql::Completion, Error> {
        self.access(true, None, |r| r.fetch_into(cursor, output, frame))
    }
    pub fn owns_cursor(&mut self, cursor: &sql::Cursor) -> Result<bool, Error> {
        self.access(true, None, |r| r.owns_cursor(cursor))
    }
    pub fn close_cursor(&mut self, cursor: &sql::Cursor) -> Result<sql::Completion, Error> {
        self.access(true, None, |r| r.close_cursor(cursor))
    }
    pub fn display(
        &mut self,
        alias: &str,
        data: &mut display::ProgramData,
        mut validator: impl FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<display::Completion, Error> {
        self.access(false, Some(alias), |r| r.display(data, &mut validator))
    }
}
impl<S> Graph<'_, S> {
    pub fn invoke_with_resources<D: Driver>(
        &self,
        scope: &mut Scope<'_, D>,
        export: &Export,
        inputs: &[&str],
        limits: super::Limits,
        output: &mut [u8],
    ) -> Result<usize, ActivationError> {
        self.invoke_with_access(scope, export, inputs, limits, output)
    }
    fn invoke_with_access(
        &self,
        scope: &dyn Access,
        export: &Export,
        inputs: &[&str],
        limits: super::Limits,
        output: &mut [u8],
    ) -> Result<usize, ActivationError> {
        if self.nodes[0].service.registry.descriptor.descriptor_version != 3 {
            return Err(ActivationError::Invalid(
                "Explicit Rust resource profile3 required; ABI2 unchanged",
            ));
        }
        if output.len() > MAX_COPY_OUT {
            return Err(ActivationError::Capacity);
        }
        let _read = self.catalog.try_read().map_err(|_| ActivationError::Busy)?;
        self.check()?;
        let token = self
            .binder
            .manager
            .job(self.owner, &self.job.handle, false)?
            .resource_identity
            .clone();
        scope.verify(self.owner, &token)?;
        let mut budget = Budget::new(limits)?;
        let mut length = 0;
        self.run(
            0,
            export,
            inputs,
            output.len(),
            (&mut budget, Some(scope)),
            |bytes, _| {
                output[..bytes.len()].copy_from_slice(bytes);
                length = bytes.len();
            },
        )?;
        Ok(length)
    }
}
#[cfg(test)]
pub(in crate::service::activation::binder) mod tests;

mod cl_program;
pub use cl_program::{ClCallError, ClCallResult};
pub mod cobol_records;
mod record_program;

mod cl_ingress;
