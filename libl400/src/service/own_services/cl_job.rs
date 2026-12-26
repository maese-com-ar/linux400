//! Closed CL interpreter on the authenticated caller's actual retained job.
//! CLJOB1 is selected explicitly; known invalid data never falls through to ELF.
use super::{Job, Session, data, invalid};
use crate::service::{self, KernelGuard, Request};
use crate::{
    auth::L400Authority,
    auth_granular::Operation,
    compiler::cl_plan::{self, Host, Plan},
};
use std::{io, path::PathBuf, sync::RwLock};
use xattr::FileExt;

#[derive(Clone)]
pub(in crate::service) struct Selected {
    path: PathBuf,
    logical_reference: Option<String>,
    id: String,
    bytes: Vec<u8>,
    attribute: &'static str,
    plan: Option<Plan>,
}
impl Selected {
    pub(in crate::service) fn matches_reference(&self, reference: &str) -> bool {
        self.logical_reference.as_deref() == Some(reference)
    }

    pub(in crate::service) fn template(&self) -> io::Result<crate::compiler::cl_dynamic::Template> {
        if self.attribute == crate::compiler::cl_dynamic::artifact::ATTRIBUTE {
            return crate::compiler::cl_dynamic::artifact::decode(&self.bytes)
                .map_err(|e| invalid(format!("CL parameter artifact: {e:?}")));
        }
        let raw = self
            .bytes
            .strip_prefix(b"L400CLJOB1\n")
            .ok_or_else(|| invalid("Explicit CLJOB1 source required"))?;
        let source = std::str::from_utf8(raw).map_err(invalid)?;
        crate::compiler::cl_dynamic::Template::parse(source)
            .map_err(|e| invalid(format!("CL Resource subset: {e:?}")))
    }

    pub(in crate::service) fn check(
        &self,
        session: &Session,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        let _read = catalog
            .try_read()
            .map_err(|_| invalid("CL job catalog busy"))?;
        check_caller(session, catalog, guard)?;
        if service::service_program::capture(session, &self.path, "*PGM", self.attribute)?
            != self.bytes
            || service::filesystem::object_id(&self.path)? != self.id
        {
            return Err(invalid(
                "CL job program changed; inspect effects before retry",
            ));
        }
        crate::storage::verify_toolchain_manifest(&self.path).map_err(invalid)?;
        complete_authorization(|| {
            service::service_program::allowed(
                session,
                &self.path,
                L400Authority::Use,
                Operation::Execute,
            )
        })
    }

    fn authorize(
        &self,
        session: &Session,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
        command: &str,
    ) -> io::Result<()> {
        self.check(session, catalog, guard)?;
        complete_authorization(|| service::command_catalog::authorize_compiled(session, command))
    }
}

fn complete_authorization(validate: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    // Identity, manifest and authority checks can block. Respect a stop
    // received since check_caller, without masking a validation failure or
    // manufacturing an owned stop acknowledgement after the fact.
    validate()?;
    if crate::cancellation::requested() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "CL job cancelled during authorization; inspect effects before retry",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod authorization_tests;

struct Caller<'a> {
    selected: &'a Selected,
    job: &'a mut Job,
    session: &'a mut Session,
    catalog: &'a RwLock<()>,
    guard: Option<&'a KernelGuard>,
    output: String,
}
impl Host for Caller<'_> {
    type Error = io::Error;
    fn run_sql(&mut self, sql: &str) -> io::Result<()> {
        // Recheck both definitions for each statement on this retained job.
        self.selected
            .authorize(self.session, self.catalog, self.guard, "RUNSQL")?;
        self.selected
            .authorize(self.session, self.catalog, self.guard, "STRSQL")?;
        let request = Request {
            version: service::PROTOCOL_VERSION,
            command: "STRSQL".into(),
            arguments: vec![sql.into()],
            structured: false,
        };
        let response = data::integrated(self.job, self.session, &request, self.catalog, self.guard)
            .ok_or_else(|| {
                invalid("CL job requires the configured shared data adapter; no legacy fallback")
            })??;
        if !response.succeeded() {
            return Err(service::call::propagated(response.code, response.message));
        }
        Ok(())
    }
    fn send_message(&mut self, text: &str) -> io::Result<()> {
        self.selected
            .authorize(self.session, self.catalog, self.guard, "SNDPGMMSG")?;
        // Same immediate compiled CL output as l400_sndpgmmsg, not TOMSGQ or
        // a fabricated durable message delivery. Keep the existing output cap.
        append_output(&mut self.output, text);
        Ok(())
    }
}

/// Explicit preflight for an already resolved batch target. This validates data,
/// never mints native admission; the actual caller reselects/checks before effect.
pub(in crate::service) fn admit_closed_batch_plan(
    session: &Session,
    path: &std::path::Path,
    values: &[String],
) -> io::Result<bool> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    match file.get_xattr(crate::object::L400_OBJATTR_ATTR)?.as_deref() {
        Some(a) if a == crate::compiler::cl_dynamic::artifact::ATTRIBUTE.as_bytes() => {
            return Err(invalid(
                "CLJOB2 batch admission requires a qualified caller frame; disabled",
            ));
        }
        Some(a) if a == cl_plan::ATTRIBUTE.as_bytes() => {}
        _ => return Ok(false),
    }
    session.writer_live()?;
    session.lifetime.check_root(&session.context.root)?;
    service::activation::binder::imports::resources::host::lifecycle::verify_original(
        &session.lifetime,
        session,
    )
    .map_err(invalid)?;
    if !values.is_empty() {
        return Err(invalid("CLJOB1 batch has no parameters"));
    }
    let bytes = service::service_program::capture(session, path, "*PGM", cl_plan::ATTRIBUTE)?;
    Plan::decode(&bytes).map_err(invalid)?;
    let id = service::filesystem::object_id(path)?;
    if file.get_xattr(crate::object::L400_ID_ATTR)?.as_deref() != Some(id.as_bytes()) {
        return Err(invalid("CL batch program OBJID changed during preflight"));
    }
    crate::storage::verify_toolchain_manifest(path).map_err(invalid)?;
    service::service_program::allowed(session, path, L400Authority::Use, Operation::Execute)?;
    session.writer_live()?;
    session.lifetime.check_root(&session.context.root)?;
    Ok(true)
}

pub(in crate::service) fn select(
    session: &Session,
    arguments: &[String],
    catalog: &RwLock<()>,
) -> io::Result<Option<Selected>> {
    select_inner(session, arguments, catalog, false)
}
fn select_inner(
    session: &Session,
    arguments: &[String],
    catalog: &RwLock<()>,
    parameters: bool,
) -> io::Result<Option<Selected>> {
    use std::os::unix::fs::OpenOptionsExt;
    let (name, lib, values) = service::call::parameters(arguments)?;
    let _read = catalog
        .try_read()
        .map_err(|_| invalid("CL selection catalog busy"))?;
    let path = crate::context::with_context(&session.context, || {
        crate::object::resolve_typed_object_path(
            &session.context.root,
            &name,
            lib.as_deref(),
            "*PGM",
        )
    })
    .map_err(invalid)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    let attr = file.get_xattr(crate::object::L400_OBJATTR_ATTR)?;
    let attribute = match attr.as_deref() {
        Some(a) if a == cl_plan::ATTRIBUTE.as_bytes() => cl_plan::ATTRIBUTE,
        Some(a) if a == crate::compiler::cl_dynamic::artifact::ATTRIBUTE.as_bytes() => {
            if !parameters {
                return Err(invalid(
                    "CLJOB2 requires an authenticated Resource caller frame; wire CALL disabled",
                ));
            }
            crate::compiler::cl_dynamic::artifact::ATTRIBUTE
        }
        _ => return Ok(None),
    };
    if !values.is_empty() || super::display::requested(arguments)? {
        return Err(invalid("CLJOB1 has no parameters or display channel"));
    }
    let bytes = service::service_program::capture(session, &path, "*PGM", attribute)?;
    let id = service::filesystem::object_id(&path)?;
    if file.get_xattr(crate::object::L400_ID_ATTR)?.as_deref() != Some(id.as_bytes()) {
        return Err(invalid("CL job OBJID changed during selection"));
    }
    let plan = if attribute == cl_plan::ATTRIBUTE {
        Some(Plan::decode(&bytes).map_err(invalid)?)
    } else {
        crate::compiler::cl_dynamic::artifact::decode(&bytes)
            .map_err(|e| invalid(format!("CL parameter artifact: {e:?}")))?;
        None
    };
    Ok(Some(Selected {
        logical_reference: if name.contains('/') {
            Some(name.to_ascii_uppercase())
        } else {
            lib.as_ref()
                .map(|lib| format!("{lib}/{name}").to_ascii_uppercase())
        },
        path,
        id,
        bytes,
        attribute,
        plan,
    }))
}

pub(super) fn execute_call(
    job: &mut Job,
    session: &mut Session,
    arguments: &[String],
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> Option<io::Result<String>> {
    let selection = select(session, arguments, catalog);
    let selected = match selection {
        Ok(None) => return None,
        Err(e) => return Some(Err(e)),
        Ok(Some(s)) => s,
    };
    Some((|| {
        if job.failed {
            return Err(invalid("Resource job closed; integrated CL not executed"));
        }
        selected.check(session, catalog, guard)?;
        if session.call_depth >= 16 {
            return Err(invalid("Maximum CALL nesting depth is 16"));
        }
        let seconds = service::call::elapsed_seconds(session)?;
        session.call_depth += 1;
        if let Some(db) = session.database.as_mut() {
            db.enter_call();
        }
        let result = crate::cancellation::deadline(std::time::Duration::from_secs(seconds), || {
            let mut caller = Caller {
                selected: &selected,
                job,
                session,
                catalog,
                guard,
                output: String::new(),
            };
            let plan = selected
                .plan
                .as_ref()
                .ok_or_else(|| invalid("Closed CLJOB1 plan required"))?;
            if let Some(control) = &caller.session.control {
                control.entered_interpreter();
            }
            plan.execute(&mut caller)?;
            selected.check(caller.session, catalog, guard)?;
            Ok(caller.output)
        });
        if let Some(db) = session.database.as_mut() {
            db.leave_call();
        }
        session.call_depth -= 1;
        result
    })())
}

pub(in crate::service) fn append_output(output: &mut String, text: &str) {
    let text: String = text
        .chars()
        .map(|c| {
            if c.is_control() && !matches!(c, '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let line = format!("[L400 SNDPGMMSG] {text}\n");
    let remaining = (128 * 1024usize).saturating_sub(output.len());
    let mut n = line.len().min(remaining);
    while !line.is_char_boundary(n) {
        n -= 1;
    }
    output.push_str(&line[..n]);
}

mod resource_authority;
pub(in crate::service) use resource_authority::{Authorization, Borrowed};

// Candidate preparation only; execute_call/select keep wire admission closed.
pub(in crate::service) mod wire;

/// Caller boundary shared by selected CL checks and the dormant Request adapter.
/// Caller holds the real catalog read lock; no Session, authority or Job is minted.
pub(in crate::service) fn check_caller(
    session: &Session,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<()> {
    if let Some(g) = guard {
        g.check()?;
    }
    if crate::cancellation::requested() || service::filesystem::pending(&session.context.root)? {
        return Err(invalid(
            "CL job cancelled or catalog pending; inspect effects before retry",
        ));
    }
    super::native_identity(session)?;
    session.writer_live()?;
    service::command_catalog::authorize_compiled(session, "CALL")?;
    service::batch::definitions::verify(session)?;
    if let Some(binding) = &session.batch_binding {
        service::batch::verify_binding(session, binding)?;
    }
    let shared = session
        .writer_catalog
        .as_ref()
        .ok_or_else(|| invalid("CL job requires actual catalog Arc"))?;
    if !std::ptr::eq(catalog, shared.as_ref()) {
        return Err(invalid("CL job catalog mismatch"));
    }
    Ok(())
}

mod ingress;
pub(in crate::service) use ingress::{Delivery, candidate, write_candidate_response};

mod delivery_write;
