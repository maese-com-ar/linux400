//! Dynamic CL engine and explicit CLJOB2 publication for reviewed Resource hosts.
//! Wire CALL still rejects PARM; no CPF mapping or native admission is added.
#[path = "cl_dynamic/artifact.rs"]
pub mod artifact;
#[path = "cl_dynamic/resource.rs"]
pub mod resource;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    Syntax(String),
    Unsupported,
    InvalidName,
    DuplicateName,
    UnknownVariable,
    ArgumentCount,
    TypeMismatch,
    Overflow,
    ForeignScope,
    Capacity,
    Depth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Int2,
    Int4,
}
impl Width {
    pub fn bytes(self) -> u8 {
        match self {
            Self::Int2 => 2,
            Self::Int4 => 4,
        }
    }
    pub fn fits(self, value: i64) -> bool {
        match self {
            Self::Int2 => i16::try_from(value).is_ok(),
            Self::Int4 => i32::try_from(value).is_ok(),
        }
    }
    fn parse(value: &str) -> Result<Self, Fault> {
        match value {
            "2" => Ok(Self::Int2),
            "4" => Ok(Self::Int4),
            _ => Err(Fault::Unsupported),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    Character(String),
    Decimal(String),
    Integer(i64, Width),
    Reference(String),
}

#[path = "cl_dynamic/frame.rs"]
mod frame;
pub use frame::{CallerFrame, Declaration, Frame, Scope};

/// The provider is the already-bound caller Job port. It must poll authority,
/// cancellation and that same Job's budget; the engine creates no budget pool.
pub trait DynamicHost: crate::compiler::cl_plan::Host {
    fn scope(&self) -> &Scope;
    fn checkpoint(&mut self, kind: Step) -> Result<(), Self::Error>;
    /// Keep controlled admission excluded through a caller-visible alias write.
    /// Generic compiler hosts have no actual Control and return only a no-op.
    fn mutation_boundary(&mut self) -> Result<resource::Boundary, Self::Error> {
        Ok(resource::Boundary::untracked())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Enter,
    Statement,
    Expression,
    Exit,
}
#[derive(Debug, PartialEq, Eq)]
pub enum ExecuteError<E> {
    Host(E),
    Local(Fault),
}

#[path = "cl_dynamic/expr.rs"]
mod expr;
#[path = "cl_dynamic/program.rs"]
mod program;
pub use program::Template;

#[path = "cl_dynamic/invocation.rs"]
mod invocation;
pub use invocation::Invocation;

#[path = "cl_dynamic/wire.rs"]
mod wire;
pub use wire::InteractiveCall;

fn name(raw: &str) -> Result<String, Fault> {
    let value = raw.strip_prefix('&').ok_or(Fault::InvalidName)?;
    if value.is_empty()
        || value.len() > 10
        || !value.as_bytes()[0].is_ascii_alphabetic()
        || !value.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(Fault::InvalidName);
    }
    Ok(value.to_ascii_uppercase())
}

fn tokens(raw: &str) -> Result<Vec<String>, Fault> {
    crate::cl::tokenize(raw).map_err(|e| Fault::Syntax(e.to_string()))
}
fn group(raw: &str) -> Result<&str, Fault> {
    raw.strip_prefix('(')
        .and_then(|v| v.strip_suffix(')'))
        .ok_or(Fault::Unsupported)
}
fn decimal(raw: &str) -> bool {
    let value = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    !value.is_empty()
        && value.bytes().any(|b| b.is_ascii_digit())
        && value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && value.bytes().filter(|b| *b == b'.').count() <= 1
}

pub fn arguments(raw: &str) -> Result<Vec<Argument>, Fault> {
    if raw.len() > 65536 || raw.contains('\0') {
        return Err(Fault::Capacity);
    }
    let values = tokens(raw)?;
    if values.len() > 64 {
        return Err(Fault::ArgumentCount);
    }
    let mut result = Vec::new();
    for raw in values {
        let value = if raw.starts_with('&') {
            Argument::Reference(name(&raw)?)
        } else if raw.starts_with('(') {
            let parts = tokens(group(&raw)?)?;
            if parts.len() != 2 {
                return Err(Fault::Unsupported);
            }
            let kind = tokens(group(&parts[1])?)?;
            if kind.len() != 2 || !kind[0].eq_ignore_ascii_case("*INT") {
                return Err(Fault::Unsupported);
            }
            let width = Width::parse(&kind[1])?;
            let value = parts[0].parse::<i64>().map_err(|_| Fault::TypeMismatch)?;
            if !width.fits(value) {
                return Err(Fault::Overflow);
            }
            Argument::Integer(value, width)
        } else if raw.starts_with('\'') {
            let text = crate::cl::decode_value(&raw);
            if crate::cl::quote_value(&text) != raw {
                return Err(Fault::Unsupported);
            }
            Argument::Character(text)
        } else if decimal(&raw) {
            Argument::Decimal(raw)
        } else {
            if raw.contains(['(', ')', '\'', '"']) {
                return Err(Fault::Unsupported);
            }
            Argument::Character(raw)
        };
        let size = match &value {
            Argument::Character(v) | Argument::Decimal(v) | Argument::Reference(v) => v.len(),
            Argument::Integer(_, width) => usize::from(width.bytes()),
        };
        if size > 4096 {
            return Err(Fault::Capacity);
        }
        result.push(value);
    }
    Ok(result)
}

#[cfg(test)]
mod token_tests {
    use super::*;
    #[test]
    fn lexical_types_survive_instead_of_collapsing_to_strings() {
        assert_eq!(
            arguments("'3' 3 (3 (*INT 4)) &n").unwrap(),
            [
                Argument::Character("3".into()),
                Argument::Decimal("3".into()),
                Argument::Integer(3, Width::Int4),
                Argument::Reference("N".into())
            ]
        );
        assert_eq!(Width::Int2.bytes(), 2);
    }
    #[test]
    fn integer_arguments_have_explicit_width_and_signed_boundaries() {
        assert_eq!(
            arguments("(-32768 (*INT 2)) (2147483647 (*INT 4))").unwrap(),
            [
                Argument::Integer(-32768, Width::Int2),
                Argument::Integer(2147483647, Width::Int4)
            ]
        );
        for raw in [
            "(32768 (*INT 2))",
            "(2147483648 (*INT 4))",
            "(1 (*INT 8))",
            "(1 (*UINT 4))",
            "(1.0 (*INT 4))",
            "(1 *INT 4)",
        ] {
            assert!(arguments(raw).is_err(), "{raw}");
        }
    }
    #[test]
    fn character_quoting_is_preserved_and_input_limits_are_bytes() {
        assert_eq!(
            arguments("'it''s é' ABC -3.5").unwrap(),
            [
                Argument::Character("it's é".into()),
                Argument::Character("ABC".into()),
                Argument::Decimal("-3.5".into())
            ]
        );
        assert!(arguments(&"1 ".repeat(65)).is_err());
        assert!(arguments(&format!("'{}'", "é".repeat(2049))).is_err());
        assert!(arguments("1\0").is_err());
    }
    #[test]
    fn references_are_names_not_addresses_or_expressions() {
        assert_eq!(
            arguments("&ABCDEFGHIJ").unwrap(),
            [Argument::Reference("ABCDEFGHIJ".into())]
        );
        for raw in [
            "&",
            "&1A",
            "&ABCDEFGHIJK",
            "&A/B",
            "&A+1",
            "(1)",
            "'unterminated",
        ] {
            assert!(arguments(raw).is_err(), "{raw}");
        }
    }
}

#[cfg(test)]
#[path = "cl_dynamic/frame_tests.rs"]
mod frame_tests;

#[cfg(test)]
#[path = "cl_dynamic/execution_tests.rs"]
mod execution_tests;

#[cfg(test)]
#[path = "cl_dynamic/resource_tests.rs"]
mod resource_tests;
