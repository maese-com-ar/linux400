//! Validates one live-message decision projection; never an event-log reader.
use super::*;
const COLUMNS: [&str; 11] = [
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
];
pub(super) fn decode(
    mut response: Response,
    selected: &Inquiry,
    selection: &l400::messaging::Selection,
) -> Result<(Inquiry, Vec<String>), String> {
    let invalid = || "Invalid or changed current-message decision detail".to_string();
    if !response.succeeded() || response.tables.len() != 2 {
        return Err(invalid());
    }
    let table = response.tables.pop().unwrap();
    let mut rows = Inquiry::decode(&response)?;
    if rows.len() != 1 || !selected.same_origin(&rows[0]) {
        return Err(invalid());
    }
    let row = rows.remove(0);
    let (kind, text_kind) = match row.state.as_str() {
        "PENDING" | "ANSWERED" => (l400::messaging::Kind::Inquiry, "*INQ"),
        "INFO" => (l400::messaging::Kind::Informational, "*INFO"),
        _ => (l400::messaging::Kind::Diagnostic, "*DIAG"),
    };
    if !selection.matches_fields(kind, row.attended, row.severity)
        || table.columns.iter().map(String::as_str).ne(COLUMNS)
    {
        return Err(invalid());
    }
    let mut expected = vec!["SEND"];
    if row.state == "ANSWERED" {
        expected.push("REPLY");
    }
    if row.attended {
        expected.push("ACK");
    }
    if table.rows.len() != expected.len() || table.rows.iter().any(|r| r.len() != COLUMNS.len()) {
        return Err(invalid());
    }
    let mut lines = vec![
        "Captured decisions of the current live message".into(),
        "Severity below belongs to the original message.".into(),
        "Send/reply times and removed history are not recorded here.".into(),
    ];
    let origin = &table.rows[0][7..10];
    let source = origin[0].as_deref().ok_or_else(invalid)?;
    match source {
        "INLINE" if origin[1].is_none() && origin[2].is_none() => (),
        "MSGF" | "MSGF_ARGUMENTS" => {
            let id = origin[1].as_deref().ok_or_else(invalid)?;
            let message = origin[2].as_deref().ok_or_else(invalid)?;
            if id.len() != 32
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || message.len() != 7
                || !message.as_bytes()[..3].iter().all(u8::is_ascii_uppercase)
                || !message.as_bytes()[3..].iter().all(u8::is_ascii_digit)
            {
                return Err(invalid());
            }
        }
        _ => return Err(invalid()),
    }
    lines.push(format!("Source: {source}"));
    if let Some(file) = &origin[1] {
        lines.push(format!("Captured MSGF ID: {file}"));
        lines.push(format!("Message ID: {}", origin[2].as_ref().unwrap()));
    }
    for (fields, decision) in table.rows.iter().zip(expected) {
        let get = |i: usize| fields[i].as_deref().ok_or_else(invalid);
        if get(0)? != row.number.to_string()
            || get(1)? != decision
            || get(2)? != text_kind
            || get(3)? != row.severity.to_string()
            || &fields[7..10] != origin
        {
            return Err(invalid());
        }
        let uid = get(4)?.parse::<u32>().map_err(|_| invalid())?;
        if uid.to_string() != get(4)?
            || [get(5)?, get(6)?]
                .iter()
                .any(|s| s.is_empty() || s.len() > 128 || !s.bytes().all(|b| b.is_ascii_graphic()))
        {
            return Err(invalid());
        }
        if decision == "SEND" && (uid != row.uid || get(5)? != row.profile || get(6)? != row.job) {
            return Err(invalid());
        }
        if let Some(ms) = &fields[10] {
            let number = ms.parse::<u64>().map_err(|_| invalid())?;
            if decision != "ACK" || number == 0 || number.to_string() != *ms {
                return Err(invalid());
            }
        }
        lines.push(format!(
            "{decision}: {} UID {uid}, job {}, message SEV {}",
            get(5)?,
            get(6)?,
            row.severity
        ));
        if decision == "ACK" {
            lines.push(format!(
                "Recorded ACK time (epoch ms): {}",
                fields[10].as_deref().unwrap_or("not recorded")
            ));
        }
    }
    Ok((row, lines))
}

#[cfg(test)]
mod tests;
