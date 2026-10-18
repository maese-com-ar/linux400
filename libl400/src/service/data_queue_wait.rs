//! Cooperative binary FIFO wait: release catalog between definite empty polls.
use super::*;

pub(super) fn handles(request: &Request) -> bool {
    request.command.trim().eq_ignore_ascii_case("RCVDTAQ")
        && crate::cl::parse_fields(&request.arguments.join(" "))
            .ok()
            .is_some_and(|fields| fields.contains_key("RCVFMT") || fields.contains_key("MAXLEN"))
}

pub(super) fn execute(
    session: &mut Session,
    request: &Request,
    catalog: &std::sync::RwLock<()>,
    kernel: Option<&KernelGuard>,
) -> Response {
    let result = crate::context::with_context(&session.context, || {
        let mut plan = None;
        let mut deadline = None;
        loop {
            if crate::cancellation::requested() {
                return Err(("CPF9898", "FIFO wait cancelled before receive".into()));
            }
            if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
                return Err(("CPF0001", "Queue wait timed out; no entry consumed".into()));
            }
            let wait = {
                let _locked = catalog
                    .try_read()
                    .map_err(|_| ("CPF3202", "Catalog busy; FIFO attempt not executed".into()))?;
                if let Some(guard) = kernel {
                    guard.check().map_err(|e| ("CPF9898", e.to_string()))?;
                }
                if filesystem::pending(&session.context.root).unwrap_or(true) {
                    return Err((
                        "CPF9898",
                        "Catalog recovery required before FIFO attempt".into(),
                    ));
                }
                if plan.is_none() {
                    let prepared =
                        crate::data_commands::FifoReceive::prepare(&request.arguments.join(" "))
                            .map_err(|e| (e.code, e.detail))?;
                    deadline =
                        Some(std::time::Instant::now() + Duration::from_secs(prepared.wait as u64));
                    plan = Some(prepared);
                }
                let current = plan.as_ref().unwrap();
                if let Some(output) = current.poll().map_err(|e| (e.code, e.detail))? {
                    return Ok(output);
                }
                current.wait
            }; // No queue/catalog guard is retained during sleep.
            if wait == 0 {
                return Err(("CPF0001", "Queue Empty".into()));
            }
            let remaining = deadline
                .unwrap()
                .saturating_duration_since(std::time::Instant::now());
            std::thread::sleep(Duration::from_millis(10).min(remaining));
        }
    });
    let response = Response {
        session: Some(session.info()),
        ..match result {
            Ok(output) => Response {
                tables: output.tables,
                ..Response::status("CPF0000", output.message)
            },
            Err((code, detail)) => Response::status(code, detail),
        }
    };
    if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > MAX_FRAME) {
        Response {
            session: Some(session.info()),
            ..Response::status(
                "CPF9898",
                "FIFO result exceeds frame limit; inspect effects before another receive",
            )
        }
    } else {
        response
    }
}
