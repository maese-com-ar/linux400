//! Own statically linked Context2 module on the actual borrowed resource graph.
//! No second Session, loader lookup, client pointer or installed dispatcher.
use super::*;
use crate::{
    cobol_records::{Caller, CombinedReport, RecordSession},
    service::activation::{
        Error as ActivationError,
        binder::{
            Scalar,
            cobol::{
                Runtime,
                runtime::{Core, Lease},
            },
        },
    },
};
use l400_rpg_frontend::cobol_records::{Context2, Fault, Program};
use sql::{Effect, Failure, Origin, ProgramBinding, ProgramPort};
use std::sync::Arc;
pub type LinkedEntry = unsafe extern "C" fn(*const *mut Context2) -> i32;
/// Opaque own-code witness; manifest bytes cannot reconstruct this value.
pub struct Linked {
    registry: Registry<mixed::State>,
}
impl Linked {
    pub fn artifact(&self) -> Result<Vec<u8>, ActivationError> {
        self.registry.artifact()
    }
    pub fn into_registry(self) -> Registry<mixed::State> {
        self.registry
    }
}

struct Port<'a, 'b, 'c, S> {
    context: &'a mut Context<'b, 'c, S>,
    state: sql::TransactionState,
    usable: bool,
}
impl<S> Port<'_, '_, '_, S> {
    fn failure(&mut self, e: Error) -> Failure {
        match e {
            Error::Sql(e) => e,
            // A guard can fail after an operation. Do not falsely claim NotSent
            // or undo its effects. No SQLSTATE/CPF mapping is invented here.
            e => {
                self.usable = false;
                self.context.inner.budget.rejected = true;
                Failure::new(
                    None,
                    Origin::Session,
                    Effect::Unknown,
                    format!("Resource acceptance unavailable: {e}; no replay"),
                )
            }
        }
    }
    fn cancelled(&mut self, effect: Effect) -> Failure {
        self.usable = false;
        self.context.inner.budget.rejected = true;
        Failure::new(
            Some(sql::SqlState::parse("57014").expect("constant SQLSTATE")),
            Origin::Session,
            effect,
            "Context2 cooperative cancellation; prior effects retained, no replay",
        )
    }
    fn operation<T>(
        &mut self,
        op: impl FnOnce(&mut Context<'_, '_, S>) -> Result<T, Error>,
    ) -> Result<T, Failure> {
        if !self.usable {
            return Err(Failure::new(
                None,
                Origin::Session,
                Effect::NotSent,
                "Context2 resource scope closed; no request",
            ));
        }
        if crate::cancellation::requested() {
            return Err(self.cancelled(Effect::NotSent));
        }
        let result = op(self.context).map_err(|e| self.failure(e));
        if crate::cancellation::requested() {
            let cancelled = self.cancelled(Effect::Completed);
            return match result {
                Err(original) => Err(original),
                Ok(_) => Err(cancelled),
            };
        }
        match self.context.transaction_state() {
            Ok(s) => {
                self.state = s;
                self.usable &= matches!(
                    s,
                    sql::TransactionState::Idle | sql::TransactionState::Active
                );
            }
            Err(e) => {
                self.usable = false;
                self.state = sql::TransactionState::Unknown;
                let guard = self.failure(e);
                return match result {
                    Err(original) => Err(original),
                    Ok(_) => Err(guard),
                };
            }
        }
        result
    }
    fn reject(&mut self) {
        self.usable = false;
        self.state = sql::TransactionState::Unknown;
        self.context.inner.budget.rejected = true;
        if let Some(access) = self.context.inner.resources {
            let _ = access.reject_record();
        }
    }
}
impl<S> ProgramPort for Port<'_, '_, '_, S> {
    fn statement(&mut self, p: &SqlPlan, f: &mut HostFrame) -> Result<sql::Completion, Failure> {
        let mut staged = f.clone();
        let result = self.operation(|c| c.sql(p, &mut staged));
        if result.is_ok() {
            *f = staged;
        }
        result
    }
    fn control(&mut self, o: sql::Transaction) -> Result<sql::TransactionCompletion, Failure> {
        self.operation(|c| c.transaction(o))
    }
    fn open(&mut self, p: &SqlPlan, f: &HostFrame) -> Result<sql::Cursor, Failure> {
        self.operation(|c| c.open_cursor(p, f))
    }
    fn fetch(
        &mut self,
        cursor: &sql::Cursor,
        o: &l400_rpg_frontend::sql::RowBinding,
        f: &mut HostFrame,
    ) -> Result<sql::Completion, Failure> {
        let mut staged = f.clone();
        let result = self.operation(|c| c.fetch_into(cursor, o, &mut staged));
        if result.is_ok() {
            *f = staged;
        }
        result
    }
    fn close(&mut self, cursor: &sql::Cursor) -> Result<sql::Completion, Failure> {
        self.operation(|c| c.close_cursor(cursor))
    }
    fn owns(&mut self, cursor: &sql::Cursor) -> Result<bool, Failure> {
        self.operation(|c| c.owns_cursor(cursor))
    }
}
struct Borrowed<'a, 'b, 'c, 'd, 'e, S> {
    port: Port<'a, 'b, 'c, S>,
    program: &'d l400_rpg_frontend::cobol_sql::CobolSqlProgram,
    binding: &'e mut ProgramBinding,
    steps: Vec<sql::cobol::Step>,
    errors: Vec<String>,
}
impl<S> RecordSession for Borrowed<'_, '_, '_, '_, '_, S> {
    fn transaction_state(&self) -> sql::TransactionState {
        self.port.state
    }
    fn is_usable(&self) -> bool {
        self.port.usable
    }
    fn record_command(&mut self, raw: &str) -> Result<crate::service::CommandOutput, Failure> {
        self.port
            .operation(|c| c.access(true, None, |r| r.record(raw)))
    }
    fn reject_uncertain(&mut self) {
        self.port.reject();
    }
    fn sql(&mut self, index: usize, bytes: &mut [u8]) -> Result<(u32, bool), Fault> {
        if !self.port.usable {
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: "Resource Context2 unavailable; no replay".into(),
            });
        }
        let outcome = sql::cobol::record_step(self.program, index, bytes, |i, f| {
            self.binding.step(&mut self.port, i, f)
        });
        let transaction = outcome
            .step
            .as_ref()
            .is_some_and(|s| matches!(s.result, Ok(sql::StepCompletion::Transaction(_))));
        let failure = outcome.step.as_ref().and_then(|s| s.result.as_ref().err());
        let fatal = outcome.code > 1
            || !self.port.usable
            || failure.is_some_and(|e| {
                e.effect == Effect::Unknown || e.state.is_some_and(|s| s.as_str() == "57014")
            });
        let message = failure
            .map(ToString::to_string)
            .or_else(|| outcome.local_error.clone());
        if let Some(step) = outcome.step {
            self.steps.push(step);
        }
        if let Some(error) = outcome.local_error {
            self.errors.push(error);
        }
        if fatal {
            self.port.usable = false;
            return Err(Fault {
                status: *b"30",
                fatal: true,
                message: message.unwrap_or_else(|| "Resource SQL unavailable; no replay".into()),
            });
        }
        Ok((outcome.code, transaction))
    }
}
fn with_graph<S, T>(
    program: &Program,
    binding: &mut ProgramBinding,
    context: &mut Context<'_, '_, S>,
    call: impl FnOnce(&mut Context2) -> T,
) -> Result<CombinedReport<T>, String> {
    let sql = program.sql().ok_or("COBRECSQL1 required")?;
    let state = context.transaction_state().map_err(|e| e.to_string())?;
    let mut borrowed = Borrowed {
        port: Port {
            context,
            state,
            usable: matches!(
                state,
                sql::TransactionState::Idle | sql::TransactionState::Active
            ),
        },
        program: sql,
        binding,
        steps: vec![],
        errors: vec![],
    };
    let mut records = Caller::new(program, &mut borrowed);
    let native = l400_rpg_frontend::cobol_records::with_io_sql(program, &mut records, call)
        .map_err(|e| e.to_string())?;
    let retained_record = records.retained_handle().map(str::to_owned);
    drop(records);
    Ok(CombinedReport {
        native,
        sql: sql::cobol::Report {
            returned: (),
            steps: borrowed.steps,
            local_errors: borrowed.errors,
            open_cursors: borrowed.binding.open_cursors().clone(),
        },
        retained_record,
    })
}
struct Instance {
    program: Arc<Program>,
    binding: ProgramBinding,
    entry: LinkedEntry,
    lease: Lease,
    valid: bool,
}
fn invoke(
    s: &mut Instance,
    _a: &mut Arguments<'_>,
    c: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    if !s.valid {
        return Err("Context2 instance failed; no replay/recreation".into());
    }
    if crate::cancellation::requested() {
        s.valid = false;
        c.inner.budget.rejected = true;
        return Err("Context2 cancelled before entry; no replay".into());
    }
    let _guard = s
        .lease
        .enter(&s.program.entry())
        .map_err(|e| e.to_string())?;
    let report = with_graph(&s.program, &mut s.binding, c, |ctx| {
        let p = ctx as *mut Context2;
        // SAFETY: only the reviewed own linked entry accepted by registry below.
        unsafe { (s.entry)(&p) }
    });
    if crate::cancellation::requested() {
        s.valid = false;
        c.inner.budget.rejected = true;
        return Err(
            "Context2 cancelled at native return; prior effects retained, no replay".into(),
        );
    }
    match report {
        Ok(r)
            if r.native.succeeded()
                && r.retained_record.is_none()
                && r.sql.local_errors.is_empty() =>
        {
            let value = r
                .native
                .program_return
                .ok_or("Missing logical Context2 return")?;
            i16::try_from(value).map_err(|_| "Context2 return outside INT16".to_string())?;
            Ok(Some(value.to_string()))
        }
        Ok(r) => {
            s.valid = false;
            Err(format!(
                "Context2 logical return {:?}, faults {:?}, retained record {:?}, SQL steps {:?}, SQL errors {:?}; effects retained, no replay",
                r.native.program_return,
                r.native.faults,
                r.retained_record,
                r.sql.steps,
                r.sql.local_errors
            ))
        }
        Err(e) => {
            s.valid = false;
            Err(e)
        }
    }
}
/// # Safety
/// `entry` must be an OWN reviewed, permanently linked GnuCOBOL Context2 function
/// built from this exact Program and payload. Review source/compiler/dependency
/// closure, generated shims and synchronous lifetimes/aliasing/no unwinding.
/// ALL libcob users must use this Runtime; no client bytes/hash/config may supply
/// the function or discharge these obligations. No dynamic symbol resolution.
pub unsafe fn registry(
    runtime: &Runtime,
    descriptor: Descriptor,
    payload: Vec<u8>,
    program: Program,
    entry: LinkedEntry,
) -> Result<Linked, ActivationError> {
    // SAFETY: the public caller provides the exact linked-build obligations.
    unsafe {
        registry_core(
            runtime.image_core()?,
            descriptor,
            payload,
            Arc::new(program),
            entry,
        )
    }
}
// Same own-code obligations as registry, carried by the private reviewed
// Candidate variant when provisioned again. Core alone is not code approval.
pub(in crate::service::activation::binder) unsafe fn registry_core(
    core: Arc<Core>,
    descriptor: Descriptor,
    payload: Vec<u8>,
    program: Arc<Program>,
    entry: LinkedEntry,
) -> Result<Linked, ActivationError> {
    descriptor.validate()?;
    core.image_ready()?;
    if program.abi_version() != 2
        || program.sql().is_none()
        || payload.is_empty()
        || payload.len() > crate::compiler::MAX_NATIVE_PROGRAM as usize
        || descriptor.exports.len() != 1
    {
        return Err(ActivationError::Invalid("Linked COBRECSQL1 build required"));
    }
    let e = &descriptor.exports[0];
    if e.native_symbol != format!("own_context2_{}", program.entry().to_ascii_lowercase())
        || !e.parameters.is_empty()
        || e.result != Some(Scalar::Int16)
        || e.context != CONTEXT
    {
        return Err(ActivationError::Invalid(
            "Linked Context2 exact no-argument INT16 signature required",
        ));
    }
    let mut recipe = b"L400COBRESOURCEIMAGE1\nLINKED-CONTEXT2-1\n".to_vec();
    let config = serde_json::to_vec(program.config())
        .map_err(|_| ActivationError::Invalid("Context2 config"))?;
    for bytes in [program.contract(), config.as_slice(), payload.as_slice()] {
        let length = u32::try_from(bytes.len()).map_err(|_| ActivationError::Capacity)?;
        recipe.extend(length.to_le_bytes());
        recipe.extend(bytes);
    }
    let export = LinkedExport {
        contract: e.clone(),
        entry: |_, _, _| Err("Source-only Context2 registration".into()),
    };
    let source = super::registry(
        descriptor,
        profile(vec![]),
        Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        recipe,
        vec![export],
        move || {
            let lease = core.instance().map_err(|e| e.to_string())?;
            let binding =
                ProgramBinding::new(program.sql().ok_or("Context2 SQL missing")?.sql_program());
            Ok(Instance {
                program: program.clone(),
                binding,
                entry,
                lease,
                valid: true,
            })
        },
    )?;
    mixed::compose(source, mixed::Language::Cobol, invoke, |_| Ok(()))
        .map(|registry| Linked { registry })
}

#[cfg(all(test, feature = "native-cobol-record-tests"))]
mod tests;
