//! Unregistered wire preparation. A Request never supplies owner/frame/authority.
use crate::compiler::cl_dynamic::{Fault, InteractiveCall};
use crate::service::{PROTOCOL_VERSION, Request};

pub(in crate::service) fn prepare(request: &Request) -> Result<InteractiveCall, Fault> {
    if request.version != PROTOCOL_VERSION || !request.command.trim().eq_ignore_ascii_case("CALL") {
        return Err(Fault::Unsupported);
    }
    let bytes = request
        .arguments
        .iter()
        .try_fold(0usize, |size, argument| {
            size.checked_add(argument.len()).ok_or(Fault::Capacity)
        })?;
    let bytes = bytes
        .checked_add(request.arguments.len().saturating_sub(1))
        .ok_or(Fault::Capacity)?;
    if bytes > 65536 {
        return Err(Fault::Capacity);
    }
    InteractiveCall::prepare(&request.arguments.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(raw: &str) -> Request {
        Request {
            version: PROTOCOL_VERSION,
            command: "CALL".into(),
            arguments: crate::cl::tokenize(raw).unwrap(),
            structured: true,
        }
    }
    #[test]
    fn transport_keeps_typed_literals_instead_of_decoding_them_to_plain_strings() {
        let call = prepare(&request("PGM(APP/CLJOB) PARM((3 (*INT 4)))")).unwrap();
        assert_eq!(call.reference(), "APP/CLJOB");
        assert!(prepare(&request("PGM(APP/CLJOB) PARM('3')")).is_err());
        assert!(prepare(&request("PGM(APP/CLJOB) PARM(&N)")).is_err());
    }
    #[test]
    fn wrong_protocol_or_command_cannot_reach_prepared_call() {
        let mut value = request("PGM(APP/CLJOB) PARM((3 (*INT 4)))");
        value.version = PROTOCOL_VERSION + 1;
        assert_eq!(prepare(&value).unwrap_err(), Fault::Unsupported);
        value.version = PROTOCOL_VERSION;
        value.command = "STRSQL".into();
        assert_eq!(prepare(&value).unwrap_err(), Fault::Unsupported);
    }
    #[test]
    fn transport_bytes_are_bounded_before_join_or_target_selection() {
        let value = Request {
            version: PROTOCOL_VERSION,
            command: "CALL".into(),
            arguments: vec!["x".repeat(65537)],
            structured: false,
        };
        assert_eq!(prepare(&value).unwrap_err(), Fault::Capacity);
    }
}
