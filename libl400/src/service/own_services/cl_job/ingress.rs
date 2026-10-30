//! Explicit trusted-host opt-in; normal runtime has no candidate ingress option.
use super::*;
use crate::service::{Response, activation::binder::imports::Import};
use std::sync::Arc;

pub(in crate::service) struct Delivery {
    selected: Selected,
    anchor_path: PathBuf,
    anchor_id: String,
    anchor_bytes: Vec<u8>,
    root: Import,
    deadline: std::time::Instant,
}
impl Delivery {
    pub(in crate::service) fn verify(
        &self,
        job: &mut Job,
        session: &mut Session,
        catalog: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<()> {
        if std::time::Instant::now() >= self.deadline {
            return Err(invalid(
                "CL delivery deadline elapsed; inspect effects before retry",
            ));
        }
        self.selected.check(session, catalog, guard)?;
        {
            let _read = catalog
                .try_read()
                .map_err(|_| invalid("CL delivery catalog busy"))?;
            if service::service_program::capture(
                session,
                &self.anchor_path,
                "*PGM",
                super::super::ATTRIBUTE,
            )? != self.anchor_bytes
                || service::filesystem::object_id(&self.anchor_path)? != self.anchor_id
            {
                return Err(invalid(
                    "CL anchor changed before delivery; inspect effects before retry",
                ));
            }
            service::service_program::allowed(
                session,
                &self.anchor_path,
                L400Authority::Use,
                Operation::Execute,
            )?;
        }
        job.active
            .as_mut()
            .ok_or_else(|| invalid("CL active Job absent"))?
            .enter(session, |view| view.verify_cl_delivery(&self.root))
            .map_err(invalid)
    }
}
pub(in crate::service) fn candidate(
    job: &mut Job,
    session: &mut Session,
    request: &Request,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> Option<Response> {
    let anchor = session.candidate_cl_ingress.clone()?;
    let result = (|| {
        {
            let _read = catalog
                .try_read()
                .map_err(|_| invalid("CL ingress catalog busy"))?;
            check_caller(session, catalog, guard)?;
        }
        let (name, lib, _) = service::call::parameters(&request.arguments)?;
        let reference = lib.map_or(name.clone(), |lib| format!("{lib}/{name}"));
        let probe = select_inner(session, &[format!("PGM({reference})")], catalog, true)?;
        let Some(selected) = probe else {
            return Ok(None);
        };
        if selected.attribute != crate::compiler::cl_dynamic::artifact::ATTRIBUTE {
            return Ok(None);
        }
        if session.call_depth >= 16 {
            return Err(invalid("Maximum CALL nesting depth is16"));
        }
        let seconds = service::call::elapsed_seconds(session)?;
        crate::cancellation::deadline(std::time::Duration::from_secs(seconds), || {
            // Even a constructor/selection failure must retain the effective
            // transport deadline; an error is not permission to wait forever.
            job.delivery_deadline = crate::cancellation::bound_deadline();
            let prepared =
                wire::prepare(request).map_err(|e| invalid(format!("CL request: {e:?}")))?;
            if !selected.matches_reference(prepared.reference()) {
                return Err(invalid("CL request target differs from selected program"));
            }
            selected.check(session, catalog, guard)?;
            let anchor = super::super::select(session, &[format!("PGM({anchor})")])?
                .ok_or_else(|| invalid("Explicit cataloged CL context anchor required"))?;
            if !anchor.values.is_empty() {
                return Err(invalid("CL context anchor has no arguments"));
            }
            service::service_program::allowed(
                session,
                &anchor.path,
                L400Authority::Use,
                Operation::Execute,
            )?;
            let shared = session
                .writer_catalog
                .clone()
                .ok_or_else(|| invalid("Actual CL catalog Arc required"))?;
            if !std::ptr::eq(catalog, shared.as_ref()) {
                return Err(invalid("CL ingress catalog mismatch"));
            }
            let pin = Delivery {
                selected: selected.clone(),
                anchor_path: anchor.path,
                anchor_id: anchor.object_id,
                anchor_bytes: anchor.bytes,
                root: anchor.program.root.clone(),
                deadline: crate::cancellation::bound_deadline()
                    .ok_or_else(|| invalid("CL ingress deadline absent"))?,
            };
            let response = job.invoke_cl_request(
                session,
                &anchor.program,
                request,
                selected,
                Arc::clone(&shared),
            )?;
            pin.verify(job, session, catalog, guard)?;
            job.delivery = Some(pin);
            Ok(Some(response))
        })
    })();
    match result {
        Ok(None) => None,
        Ok(Some(response)) => Some(response),
        Err(error) => Some(service::call::completion(Err(error))),
    }
}

/// A failed or partial write closes the existing connection; never replay a frame.
/// Preserve a stricter pre-existing transport timeout and restore it on every Result.
pub(in crate::service) fn write_candidate_response(
    stream: &mut std::os::unix::net::UnixStream,
    response: &Response,
    deadline: Option<std::time::Instant>,
) -> io::Result<()> {
    let Some(deadline) = deadline else {
        return service::write_frame(stream, response);
    };
    if crate::cancellation::requested() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "CL delivery cancelled; inspect effects before retry",
        ));
    }
    let remaining = deadline
        .checked_duration_since(std::time::Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "CL response delivery deadline elapsed; no replay",
            )
        })?;
    let old = stream.write_timeout()?;
    stream.set_write_timeout(Some(old.map_or(remaining, |old| old.min(remaining))))?;
    let written = service::write_frame(stream, response);
    let restored = stream.set_write_timeout(old);
    written.and(restored)
}
