//! Dormant interactive CALL preparation. No dispatcher, frame or authority is minted.
use super::{Argument, Fault, Invocation};

/// A future wire consumer may pass explicit integer constants only. It has no
/// caller CL variable storage, and cannot receive mutations of constant copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractiveCall(Invocation);
impl InteractiveCall {
    pub fn prepare(raw: &str) -> Result<Self, Fault> {
        let invocation = Invocation::parse_interactive(raw)?;
        if !invocation.parameters_present() || invocation.arguments().is_empty() {
            return Err(Fault::ArgumentCount);
        }
        if invocation
            .arguments()
            .iter()
            .any(|argument| !matches!(argument, Argument::Integer(_, _)))
        {
            return Err(Fault::TypeMismatch);
        }
        Ok(Self(invocation))
    }
    pub fn reference(&self) -> &str {
        self.0.reference()
    }
    pub fn arguments(&self) -> &[Argument] {
        self.0.arguments()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::cl_dynamic::Width;
    #[test]
    fn explicit_integer_literals_keep_width_order_and_signed_bounds() {
        let call = InteractiveCall::prepare(
            "PGM(APP/CLJOB) PARM((-32768 (*INT 2)) (2147483647 (*INT 4))) DSPMODE(*NONE)",
        )
        .unwrap();
        assert_eq!(call.reference(), "APP/CLJOB");
        assert_eq!(
            call.arguments(),
            [
                Argument::Integer(-32768, Width::Int2),
                Argument::Integer(2147483647, Width::Int4)
            ]
        );
    }
    #[test]
    fn interactive_variables_are_not_materialized_from_names_or_strings() {
        assert_eq!(
            InteractiveCall::prepare("PGM(APP/CLJOB) PARM(&N)").unwrap_err(),
            Fault::ForeignScope
        );
        for raw in [
            "PGM(APP/CLJOB) PARM('&N')",
            "PGM(APP/CLJOB) PARM('3')",
            "PGM(APP/CLJOB) PARM(3)",
            "PGM(APP/CLJOB) PARM(3.0)",
        ] {
            assert_eq!(
                InteractiveCall::prepare(raw).unwrap_err(),
                Fault::TypeMismatch
            );
        }
    }
    #[test]
    fn missing_empty_and_unsupported_parameter_forms_do_not_select_a_target() {
        for raw in ["PGM(APP/CLJOB)", "PGM(APP/CLJOB) PARM()"] {
            assert_eq!(
                InteractiveCall::prepare(raw).unwrap_err(),
                Fault::ArgumentCount
            );
        }
        for raw in [
            "PGM(APP/CLJOB) PARM((32768 (*INT 2)))",
            "PGM(APP/CLJOB) PARM((1 (*INT 8)))",
            "PGM(APP/CLJOB) PARM((1 (*UINT 4)))",
            "PGM(APP/CLJOB) PARM((1 (*INT 4))) DSPMODE(*CHANNEL)",
            "PGM(APP/CLJOB) PGM(APP/CLJOB) PARM((1 (*INT 4)))",
            "PGM(CLJOB) PARM((1 (*INT 4)))",
        ] {
            assert!(InteractiveCall::prepare(raw).is_err(), "{raw}");
        }
    }
}
