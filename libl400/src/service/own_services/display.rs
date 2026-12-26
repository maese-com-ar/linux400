//! Real resource application display connection. Uses the existing authenticated
//! command channel exclusively and a separate IN-PROCESS read-only catalog port.
use super::*;
use crate::{
    display_exchange::CatalogedExchange,
    display_transport::channel::{Duplex, ExchangeChannel, Operations},
};
pub(super) fn requested(arguments: &[String]) -> io::Result<bool> {
    let fields = crate::cl::parse_fields(&arguments.join(" ")).map_err(invalid)?;
    match fields
        .get("DSPMODE")
        .map(|s| s.to_ascii_uppercase())
        .as_deref()
    {
        None | Some("*NONE") => Ok(false),
        Some("*CHANNEL") => Ok(true),
        _ => Err(invalid("CALL DSPMODE supports *NONE/*CHANNEL")),
    }
}
pub(super) fn invoke(
    job: &mut Job,
    session: &mut Session,
    program: &Program,
    values: &[String],
    catalog: Arc<RwLock<()>>,
    arguments: &[String],
    channel: Option<&mut dyn Duplex>,
) -> io::Result<String> {
    let required = session
        .own_services
        .as_ref()
        .ok_or_else(|| invalid("No reviewed resource provider"))?
        .required_display(&program.root)
        .map_err(invalid)?;
    let Some(required) = required else {
        if program.display.is_some() {
            return Err(invalid(
                "Application layout has no declared display resource",
            ));
        }
        return job.invoke(session, program, values, catalog);
    };
    let layout = program
        .display
        .as_ref()
        .ok_or_else(|| invalid("Explicit application display layout required"))?;
    if !requested(arguments)? {
        return Err(invalid(
            "Display application requires CALL DSPMODE(*CHANNEL); no framing switch attempted",
        ));
    }
    let io = channel.ok_or_else(|| {
        invalid("This job entry has no terminal-facing channel; no alternate transport")
    })?;
    native_identity(session)?;
    let mut source =
        super::super::spool::printer::DisplayCatalog::for_session(session, catalog.clone())?;
    let prepared = CatalogedExchange::prepare(
        &mut source,
        &required.reference,
        layout.plan()?,
        layout.max_events,
    )
    .map_err(invalid)?;
    let owner = prepared.owner().clone();
    let (id, digest) = prepared.identity();
    if id != required.object_id || digest != required.manifest_sha256 {
        return Err(invalid(
            "Display resource identity/content differs before handoff",
        ));
    }
    let info = session.info();
    // A poison placeholder survives unwinding. Only explicit settling restores
    // this same counter/owner, never a fresh transport or operation identifier.
    let mut operations = std::mem::replace(&mut job.display_operations, Operations::poisoned());
    let result = (|| {
        let mut transport = ExchangeChannel::new(io, &mut operations, info, &owner)?;
        let result = {
            let mut loan =
                resources::DisplayLoan::new(required.alias, prepared, &mut source, &mut transport)
                    .map_err(invalid)?
                    .with_completion(|t, r| t.complete(r));
            job.invoke_with_display(session, program, values, catalog, Some(&mut loan))
        };
        transport.settle()?;
        result
    })();
    job.display_operations = operations;
    result
}
