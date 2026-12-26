//! Current-message provenance only: no new history, replay or persistence.
use super::*;
use crate::messaging::{Actor, Source};

pub(super) fn decisions(message: &Inquiry) -> ResultTable {
    let (source, file, id) = match &message.source {
        Source::Inline => ("INLINE", None, None),
        Source::Definition {
            file_id,
            message_id,
        } => ("MSGF", Some(file_id.clone()), Some(message_id.clone())),
        Source::DefinitionArguments {
            file_id,
            message_id,
            ..
        } => (
            "MSGF_ARGUMENTS",
            Some(file_id.clone()),
            Some(message_id.clone()),
        ),
    };
    let kind = match message.kind {
        Kind::Inquiry => "*INQ",
        Kind::Informational => "*INFO",
        Kind::Diagnostic => "*DIAG",
    };
    let row = |decision: &str, actor: &Actor, ack_ms: Option<u64>| {
        vec![
            Some(message.number.to_string()),
            Some(decision.into()),
            Some(kind.into()),
            Some(message.severity.to_string()),
            Some(actor.uid.to_string()),
            Some(actor.profile.clone()),
            Some(actor.job.clone()),
            Some(source.into()),
            file.clone(),
            id.clone(),
            ack_ms.map(|n| n.to_string()),
        ]
    };
    let mut rows = vec![row("SEND", &message.sender, None)];
    if let Some(reply) = &message.reply {
        rows.push(row("REPLY", &reply.actor, None));
    }
    if let Some(ack) = &message.acknowledgement {
        rows.push(row("ACK", &ack.actor, message.acknowledged_at_ms));
    }
    ResultTable {
        columns: [
            "NUMBER",
            "DECISION",
            "MSGTYPE",
            "MESSAGE_SEV",
            "UID",
            "PROFILE",
            "JOB",
            "SOURCE",
            "MSGF_ID",
            "MSGID",
            "KNOWN_ACK_MS",
        ]
        .map(String::from)
        .to_vec(),
        rows,
    }
}
pub(super) fn execute(
    manager: &Manager,
    session: &Session,
    raw: &str,
    catalog: &RwLock<()>,
    kernel: Option<&KernelGuard>,
) -> io::Result<Response> {
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    if fields
        .keys()
        .any(|k| !["MSGQ", "MSGKEY"].contains(&k.as_str()))
    {
        return Err(invalid("L400DSPMDE accepts MSGQ and MSGKEY only"));
    }
    let text = required(&fields, "MSGKEY")?;
    let number = text.parse::<u64>().map_err(invalid)?;
    if number == 0 || number.to_string() != text {
        return Err(invalid(
            "MSGKEY requires a canonical positive durable number",
        ));
    }
    let _catalog = catalog
        .try_read()
        .map_err(|_| invalid("Catalog in use; message detail not read"))?;
    super::super::command_catalog::authorize_compiled(session, "L400DSPMDE")?;
    if let Some(guard) = kernel {
        guard.check()?;
    }
    if super::super::filesystem::pending(&session.context.root)? {
        return Err(invalid("Catalog recovery required"));
    }
    let (_, queue_id, _, _) =
        Manager::authorize(session, required(&fields, "MSGQ")?, Operation::Read, None)?;
    let store = manager.store()?;
    let message = store
        .get(number)?
        .filter(|m| m.queue_id == queue_id)
        .ok_or_else(denied)?;
    // Same nine-column current-message contract as DSPMSG, from the SAME locked
    // snapshot as captured actors/source. No lookup of a current MSGF definition.
    let mut response = table(
        &[
            "NUMBER",
            "STATE",
            "FROM_UID",
            "FROM_PROFILE",
            "FROM_JOB",
            "TEXT",
            "REPLY",
            "ATTENDED",
            "SEV",
        ],
        vec![vec![
            message.number.to_string(),
            message.state().into(),
            message.sender.uid.to_string(),
            message.sender.profile.clone(),
            message.sender.job.clone(),
            message.text.clone(),
            message
                .reply
                .as_ref()
                .map(|r| r.text.clone())
                .unwrap_or_default(),
            if message.acknowledgement.is_some() {
                "YES"
            } else {
                "NO"
            }
            .into(),
            message.severity.to_string(),
        ]],
    );
    response.tables.push(decisions(message));
    response.message="Captured decisions of this current live message; MESSAGE_SEV is the original message severity. No send/reply timestamps or removed history inferred.".into();
    Ok(response)
}

#[cfg(test)]
mod tests;
