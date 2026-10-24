//! Explicit native-only local service consumer profile. No interpreter fallback.
use crate::{
    Diagnostic, Program, Type,
    native::{
        Kind,
        service::{Parameter, Passing, Signature},
    },
};
#[derive(Clone, Debug)]
pub struct ClientProgram {
    program: Program,
}
pub(crate) fn signature(p: &crate::Procedure) -> Signature {
    fn kind(t: Type) -> Kind {
        match t {
            Type::Character(n) => Kind::Character(n),
            Type::Packed(d) => Kind::Packed(d.precision(), d.scale()),
            Type::Indicator => Kind::Indicator,
            Type::Integer16 => Kind::Integer16,
        }
    }
    Signature {
        name: p.name.clone(),
        parameters: p
            .parameters
            .iter()
            .map(|n| Parameter {
                name: n.clone(),
                kind: kind(p.locals[n].kind),
                passing: match p.modes[n] {
                    crate::Passing::Value => Passing::Value,
                    crate::Passing::Const => Passing::Const,
                    crate::Passing::Reference => Passing::Reference,
                },
            })
            .collect(),
        result: p.result.map(kind),
    }
}
impl ClientProgram {
    pub fn compile(source: &str) -> Result<Self, Diagnostic> {
        let program = crate::parser::parse_client(source)?;
        let imports = program
            .procedures
            .iter()
            .filter(|p| p.external)
            .collect::<Vec<_>>();
        if imports.is_empty() || imports.len() > 32 {
            return Err(crate::fail(
                crate::Span::START,
                "Select 1-32 explicit service prototypes",
            ));
        }
        for p in imports {
            signature(p).validate()?;
        }
        Ok(Self { program })
    }
    pub fn imports(&self) -> Vec<Signature> {
        self.program
            .procedures
            .iter()
            .filter(|p| p.external)
            .map(signature)
            .collect()
    }
    /// Native compiled body with explicitly supplied dispatcher, never installed CALL.
    pub fn emit_rust_module(&self) -> Result<String, Diagnostic> {
        crate::rust_backend::emit_client(&self.program)
    }
}
