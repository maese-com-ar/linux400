//! Procedure-only native producer with explicit DCL-PR imports. No interpreter,
//! SQL/file I/O or installed program entry. All calls borrow the graph context.
use crate::{Diagnostic, Program, native::service::Signature};
pub struct BorrowedProgram {
    program: Program,
}

impl BorrowedProgram {
    pub fn compile(source: &str) -> Result<Self, Diagnostic> {
        let program = crate::parser::parse_client(source)?;
        let imports = program
            .procedures
            .iter()
            .filter(|p| p.external)
            .collect::<Vec<_>>();
        if imports.len() > 32 {
            return Err(crate::fail(
                crate::Span::START,
                "At most 32 explicit borrowed prototypes",
            ));
        }
        for p in imports {
            crate::service_client::signature(p).validate()?;
        }
        Ok(Self { program })
    }
    pub fn imports(&self) -> Vec<Signature> {
        self.program
            .procedures
            .iter()
            .filter(|p| p.external)
            .map(crate::service_client::signature)
            .collect()
    }
    pub fn emit_rust_module(&self, exports: &[&str]) -> Result<String, Diagnostic> {
        crate::rust_backend::emit_borrowed_service(&self.program, exports)
    }
    /// Exact selected signatures after validating the borrowed emitter profile.
    /// Unlike Program::service_signatures, permits explicit external prototypes.
    pub fn signatures(&self, exports: &[&str]) -> Result<Vec<Signature>, Diagnostic> {
        self.emit_rust_module(exports)?;
        Ok(exports
            .iter()
            .map(|name| {
                let name = crate::normalize(name).expect("validated borrowed export");
                crate::service_client::signature(
                    self.program
                        .procedures
                        .iter()
                        .find(|p| p.name == name && !p.external)
                        .expect("validated borrowed procedure"),
                )
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::service::Passing;
    #[test]
    fn borrowed_signature_selection_validates_profile_and_preserves_passing() {
        let p=BorrowedProgram::compile("**free\ndcl-pr P int(5);X int(5) const;end-pr;dcl-proc R;dcl-pi *n int(5);X int(5) value;Y char(4);end-pi;return P(X);end-proc;").unwrap();
        let signatures = p.signatures(&["r"]).unwrap();
        assert_eq!(signatures[0].name, "R");
        assert_eq!(signatures[0].parameters[0].passing, Passing::Value);
        assert_eq!(signatures[0].parameters[1].passing, Passing::Reference);
        assert_eq!(p.imports()[0].parameters[0].passing, Passing::Const);
        assert!(p.signatures(&["P"]).is_err());
        assert!(p.signatures(&["R", "R"]).is_err());
        assert!(p.signatures(&[]).is_err());
        let main =
            BorrowedProgram::compile("**free\ndcl-s N int(5);N=1;dcl-proc R;end-proc;").unwrap();
        assert!(main.signatures(&["R"]).is_err());
    }
}
