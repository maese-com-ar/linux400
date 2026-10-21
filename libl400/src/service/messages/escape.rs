//! MSGF text as a typed error at the current call level; no durable submission.
use super::{KernelGuard, Response, Session, invalid};
use std::{collections::BTreeMap, io, sync::RwLock};

fn fields(fields: &BTreeMap<String, String>) -> Option<(&str, String, Vec<String>)> {
    const ALLOWED: &[&str] = &[
        "MSGTYPE", "MSGF", "MSGID", "ARG1", "ARG2", "ARG3", "ARG4", "ARG5", "ARG6", "ARG7", "ARG8",
    ];
    if fields.keys().any(|k| !ALLOWED.contains(&k.as_str())) {
        return None;
    }
    let spec = fields.get("MSGF").filter(|v| !v.is_empty())?;
    let id = fields.get("MSGID")?.to_ascii_uppercase();
    if id.len() != 7
        || !id.starts_with("CPF")
        || !id.as_bytes()[3..].iter().all(u8::is_ascii_digit)
        || id == "CPF0000"
    {
        return None;
    }
    let mut arguments = Vec::new();
    let mut gap = false;
    for index in 1..=8 {
        if let Some(value) = fields.get(&format!("ARG{index}")) {
            if gap {
                return None;
            }
            arguments.push(value.clone());
        } else {
            gap = true;
        }
    }
    Some((spec, id, arguments))
}

pub(super) fn execute(
    session: &Session,
    parameters: &BTreeMap<String, String>,
    catalog: &RwLock<()>,
    kernel: Option<&KernelGuard>,
) -> io::Result<Response> {
    let Some((spec, id, arguments)) = fields(parameters) else {
        return Ok(Response::status(
            "CPF0006",
            "MSGF *ESCAPE requires MSGF, CPF0001..CPF9999 MSGID, ordered ARG1..8; no queue/key/inline fields",
        ));
    };
    let _catalog = catalog
        .try_read()
        .map_err(|_| invalid("Catalog is in use; retry message command"))?;
    if let Some(guard) = kernel {
        guard.check()?;
    }
    if super::super::filesystem::pending(&session.context.root)? {
        return Err(invalid("Catalog recovery required"));
    }
    // Also refreshes NSS and rejects a stale authenticated group/profile snapshot.
    super::super::command_catalog::authorize_compiled(session, "SNDPGMMSG")?;
    if crate::cancellation::requested() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Message escape cancelled",
        ));
    }
    let (_, _, text, _) = crate::context::with_context(&session.context, || {
        super::super::message_file::resolve(spec, &id, &arguments).map_err(invalid)
    })?;
    // Definition kind/severity describe queued submissions. Explicit *ESCAPE
    // uses only its immutable text/parameter contract, without a receipt or wait.
    Ok(Response::status(&id, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_shape_requires_nonzero_cpf_and_contiguous_variables_without_routing() {
        let base = BTreeMap::from([
            ("MSGTYPE".into(), "*ESCAPE".into()),
            ("MSGF".into(), "QGPL/DEFS".into()),
            ("MSGID".into(), "cpf1234".into()),
        ]);
        assert_eq!(fields(&base).unwrap().1, "CPF1234");
        for id in [
            "CPF0000",
            "CPF12AB",
            "APP1234",
            "CPF123",
            "CPF12345",
            "CPF１２３４",
        ] {
            let mut p = base.clone();
            p.insert("MSGID".into(), id.into());
            assert!(fields(&p).is_none(), "{id}");
        }
        for key in ["MSG", "TOMSGQ", "KEY", "SEV", "KEYVAR", "ARG2"] {
            let mut p = base.clone();
            p.insert(key.into(), "unexpected".into());
            assert!(fields(&p).is_none(), "{key}");
        }
        let mut p = base;
        p.insert("ARG1".into(), "".into());
        p.insert("ARG2".into(), "text".into());
        assert_eq!(fields(&p).unwrap().2, ["", "text"]);
    }
}
