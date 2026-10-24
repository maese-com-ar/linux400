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
}
