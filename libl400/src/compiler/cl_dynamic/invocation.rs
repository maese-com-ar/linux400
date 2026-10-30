//! Typed CALL preparation only. No dispatch, caller storage or authority is created.
use super::{Argument, Fault};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    reference: String,
    parameters: Option<Vec<Argument>>,
}
impl Invocation {
    /// Prepare a bounded qualified CALL for a host that supplies its real frame.
    pub fn parse(raw: &str) -> Result<Self, Fault> {
        if raw.len() > 65536 || raw.contains('\0') {
            return Err(Fault::Capacity);
        }
        let mut fields = std::collections::BTreeMap::new();
        for token in super::tokens(raw)? {
            let (key, value) = crate::cl::named_argument(&token)
                .map_err(|e| Fault::Syntax(e.to_string()))?
                .ok_or(Fault::Unsupported)?;
            if !matches!(key.as_str(), "PGM" | "PARM" | "DSPMODE")
                || !token
                    .split_once('(')
                    .is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case(&key))
            {
                return Err(Fault::Unsupported);
            }
            if fields.insert(key, value).is_some() {
                return Err(Fault::DuplicateName);
            }
        }
        if fields
            .remove("DSPMODE")
            .is_some_and(|mode| !mode.eq_ignore_ascii_case("*NONE"))
        {
            return Err(Fault::Unsupported);
        }
        let reference = fields.remove("PGM").ok_or(Fault::Unsupported)?;
        let (library, program) = reference.split_once('/').ok_or(Fault::InvalidName)?;
        for part in [library, program] {
            crate::object::validate_object_name(part).map_err(|_| Fault::InvalidName)?;
            if part != part.to_ascii_uppercase() {
                return Err(Fault::InvalidName);
            }
        }
        let parameters = fields
            .remove("PARM")
            .map(|raw| super::arguments(&raw))
            .transpose()?;
        Ok(Self {
            reference,
            parameters,
        })
    }
    /// Interactive commands have no declaring CL frame and cannot pass variables.
    /// Parsing never enables an interactive execution route.
    pub fn parse_interactive(raw: &str) -> Result<Self, Fault> {
        let invocation = Self::parse(raw)?;
        if invocation
            .arguments()
            .iter()
            .any(|a| matches!(a, Argument::Reference(_)))
        {
            return Err(Fault::ForeignScope);
        }
        Ok(invocation)
    }
    pub fn reference(&self) -> &str {
        &self.reference
    }
    pub fn parameters_present(&self) -> bool {
        self.parameters.is_some()
    }
    pub fn arguments(&self) -> &[Argument] {
        self.parameters.as_deref().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::cl_dynamic::Width;

    #[test]
    fn call_preserves_lexical_types_order_and_reference_aliases() {
        let call =
            Invocation::parse("PGM(APP/CLJOB) PARM('3' 3 (3 (*INT 4)) &n &n) DSPMODE(*NONE)")
                .unwrap();
        assert_eq!(call.reference(), "APP/CLJOB");
        assert!(call.parameters_present());
        assert_eq!(
            call.arguments(),
            [
                Argument::Character("3".into()),
                Argument::Decimal("3".into()),
                Argument::Integer(3, Width::Int4),
                Argument::Reference("N".into()),
                Argument::Reference("N".into())
            ]
        );
    }
    #[test]
    fn absent_and_empty_parameters_remain_distinct_without_inventing_storage() {
        let absent = Invocation::parse("PGM(APP/CLJOB)").unwrap();
        let empty = Invocation::parse("PGM(APP/CLJOB) PARM()").unwrap();
        assert!(!absent.parameters_present());
        assert!(empty.parameters_present());
        assert!(absent.arguments().is_empty() && empty.arguments().is_empty());
    }
    #[test]
    fn interactive_preparation_cannot_create_caller_variables() {
        assert_eq!(
            Invocation::parse_interactive("PGM(APP/CLJOB) PARM(&N)").unwrap_err(),
            Fault::ForeignScope
        );
        let call = Invocation::parse_interactive(
            "PGM(APP/CLJOB) PARM((-32768 (*INT 2)) (2147483647 (*INT 4)))",
        )
        .unwrap();
        assert_eq!(
            call.arguments(),
            [
                Argument::Integer(-32768, Width::Int2),
                Argument::Integer(2147483647, Width::Int4)
            ]
        );
        assert_eq!(
            Invocation::parse_interactive("PGM(APP/CLJOB) PARM('&N')")
                .unwrap()
                .arguments(),
            [Argument::Character("&N".into())]
        );
    }
    #[test]
    fn only_named_unambiguous_fields_and_no_display_channel_are_prepared() {
        for raw in [
            "",
            "CALL PGM(APP/CLJOB)",
            "APP/CLJOB",
            "PGM=APP/CLJOB",
            "PGM(APP/CLJOB) PGM(APP/CLJOB)",
            "PGM(APP/CLJOB) PARM() parm()",
            "PGM(APP/CLJOB) EXTRA(1)",
            "PGM(APP/CLJOB) LIB(APP)",
            "PGM(APP/CLJOB) DSPMODE(*CHANNEL)",
            "PGM(APP/CLJOB) DSPMODE()",
            "PGM(APP/CLJOB) PARM((1 (*INT 8)))",
            "PGM(APP/CLJOB) PARM((32768 (*INT 2)))",
            "PGM(APP/CLJOB) PARM('unterminated)",
            "PGM(APP/CLJOB) PARM(1) trailing",
        ] {
            assert!(Invocation::parse(raw).is_err(), "{raw}");
        }
    }
    #[test]
    fn only_explicit_canonical_library_and_program_names_are_prepared() {
        for raw in [
            "PGM(CLJOB)",
            "PGM(app/CLJOB)",
            "PGM(APP/cljob)",
            "PGM(*LIBL/CLJOB)",
            "PGM(APP/../CLJOB)",
            "PGM(APP/CLJOB/OTHER)",
            "PGM('APP/CLJOB')",
            "PGM(APP/CLJOB EXTRA)",
        ] {
            assert!(Invocation::parse(raw).is_err(), "{raw}");
        }
        assert_eq!(
            Invocation::parse("pgm(APP/CLJOB) parm((1 (*int 4)))")
                .unwrap()
                .arguments(),
            [Argument::Integer(1, Width::Int4)]
        );
    }
    #[test]
    fn bounded_input_rejects_nul_excess_arguments_and_multibyte_values() {
        for raw in [
            format!("PGM(APP/CLJOB) PARM({})", "1 ".repeat(65)),
            format!("PGM(APP/CLJOB) PARM('{}')", "é".repeat(2049)),
            " ".repeat(65537),
            "PGM(APP/CLJOB)\0".into(),
        ] {
            assert!(Invocation::parse(&raw).is_err());
        }
    }
}
