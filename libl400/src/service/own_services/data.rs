//! Retained SQL/PF/LF/context handoff. Existing parser, namespace, authority and
//! physical job own the operation; no fallback, new facade, session or cleanup.
use super::*;
use crate::service::{Request, Response};
pub(super) fn context_command(command: &str) -> bool {
    matches!(
        command,
        "CHGCURLIB" | "CHGLIBL" | "ADDLIBLE" | "RMVLIBLE" | "DSPLIBL"
    )
}
pub(in crate::service) fn route(
    job: &mut Job,
    session: &mut Session,
    request: &Request,
    catalog: &RwLock<()>,
    guard: Option<&super::super::KernelGuard>,
) -> Option<io::Result<Response>> {
    route_selected(job, session, request, catalog, guard, false)
}
pub(super) fn integrated(
    job: &mut Job,
    session: &mut Session,
    request: &Request,
    catalog: &RwLock<()>,
    guard: Option<&super::super::KernelGuard>,
) -> Option<io::Result<Response>> {
    route_selected(job, session, request, catalog, guard, true)
}
fn route_selected(
    job: &mut Job,
    session: &mut Session,
    request: &Request,
    catalog: &RwLock<()>,
    guard: Option<&super::super::KernelGuard>,
    integrated: bool,
) -> Option<io::Result<Response>> {
    let name = request.command.trim().to_ascii_uppercase();
    if !(integrated || job.shared_sql || job.bound() || session.resource_job.is_some())
        || !(crate::embedded_sql::commands::handles(&name) || context_command(&name))
    {
        return None;
    }
    // Keep the no-engine legacy path only before any shared resources exist.
    if session.database.is_none() && !job.bound() && session.resource_job.is_none() {
        return None;
    }
    let result = (|| {
        if name != "STRSQL" {
            crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
        }
        if crate::cancellation::requested() {
            return Err(invalid("Shared data cancelled; not sent"));
        }
        if let Some(g) = guard {
            g.check()?;
        }
        // Same catalog arbitration as the pre-existing command routes. No lock
        // is held across STRSQL, whose engine owns its own object/row locks.
        let _write = if matches!(name.as_str(), "CRTPF" | "CRTLF" | "ADDPFM") {
            Some(
                super::super::catalog_write_before_effect(
                    catalog,
                    std::time::Duration::from_secs(1),
                )
                .map_err(|(_, message)| invalid(message))?,
            )
        } else {
            None
        };
        let _read = if _write.is_none() && name != "STRSQL" {
            Some(
                catalog
                    .try_read()
                    .map_err(|_| invalid("Shared data catalog in use; not sent"))?,
            )
        } else {
            None
        };
        if super::super::filesystem::pending(&session.context.root)? {
            return Err(invalid("Shared data catalog pending; no recovery"));
        }
        let raw = request.arguments.join(" ");
        if context_command(&name) {
            if name == "DSPLIBL" {
                return Ok(session.execute(Request {
                    version: request.version,
                    command: request.command.clone(),
                    arguments: request.arguments.clone(),
                    structured: request.structured,
                }));
            }
            let next = session.library_context(&name, &raw)?;
            job.change_context(session, next).map_err(invalid)?;
            return Ok(Response::status(
                "CPF0000",
                "Shared library context changed; resources retained",
            ));
        }
        let context = session.context.clone();
        let result = crate::context::with_context(&context, || {
            job.with_sql(session, |s| {
                // Capture SQL errors as values so the facade is always parked before
                // returning diagnostics. Unknown acknowledgement poisons shared health.
                Ok(s.execute_command(crate::embedded_sql::commands::Command {
                    name: &name,
                    raw: &raw,
                }))
            })
        })
        .map_err(invalid)?;
        Ok(match result {
            Ok(output) => Response {
                tables: output.tables,
                ..Response::status("CPF0000", output.message)
            },
            Err(f) => Response::status(
                "CPF0001",
                format!(
                    "SQLSTATE {} ({:?}/{:?}): {}",
                    f.state.map_or("unknown".into(), |s| s.to_string()),
                    f.origin,
                    f.effect,
                    f.message
                ),
            ),
        })
    })();
    Some(result.map(|mut response| {
        response.session = Some(session.info());
        if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > super::super::MAX_FRAME)
        {
            Response {
                session: Some(session.info()),
                ..Response::status(
                    "CPF9898",
                    "Result exceeds transport limit; check effects before retrying",
                )
            }
        } else {
            response
        }
    }))
}
