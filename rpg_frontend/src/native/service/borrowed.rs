//! Same-crate native producer contract. One borrowed dispatcher also owns all
//! work/depth accounting; no fresh per-service execution budget is constructed.
use super::{Diagnostic, Signature, Transfer};
use crate::native::Site;

pub trait BorrowedContext {
    fn step(&mut self, site: Site) -> Result<(), Diagnostic>;
    fn enter(&mut self, site: Site) -> Result<(), Diagnostic>;
    fn leave(&mut self);
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[String],
        accept: &mut dyn FnMut(Transfer) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic>;
}
pub trait BorrowedService: Sized {
    fn create() -> Result<Self, Diagnostic>;
    fn signatures() -> Vec<Signature>;
    fn imports() -> Vec<Signature>;
    fn invoke_shared(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        context: &mut dyn BorrowedContext,
    ) -> Result<Transfer, Diagnostic>;
}
/// Explicitly statically linked, own reviewed module; never a binary loader.
pub struct ErasedBorrowedService(Box<dyn Invoke>);
trait Invoke {
    fn invoke_shared(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        context: &mut dyn BorrowedContext,
    ) -> Result<Transfer, Diagnostic>;
}
impl<N: BorrowedService + 'static> Invoke for N {
    fn invoke_shared(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        context: &mut dyn BorrowedContext,
    ) -> Result<Transfer, Diagnostic> {
        BorrowedService::invoke_shared(self, expected, inputs, context)
    }
}
impl ErasedBorrowedService {
    pub fn create<N: BorrowedService + 'static>() -> Result<Self, Diagnostic> {
        Ok(Self(Box::new(N::create()?)))
    }
    pub fn invoke_shared(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        context: &mut dyn BorrowedContext,
    ) -> Result<Transfer, Diagnostic> {
        self.0.invoke_shared(expected, inputs, context)
    }
}
