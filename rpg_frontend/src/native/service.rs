//! Typed module contract for linked local service procedures, not an IBM ABI.
//! The binder owns residence/authority. No discovery, loading or authentication.
use super::*;
use crate::ExecutionLimits;
mod borrowed;
mod client;
pub use borrowed::{BorrowedContext, BorrowedService, ErasedBorrowedService};
pub use client::{Accepted, ClientFrame, Dispatcher, NativeClient};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passing {
    Value,
    Const,
    /// Independent input snapshot and staged output, never a caller pointer.
    Reference,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub kind: Kind,
    pub passing: Passing,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub result: Option<Kind>,
}
impl Signature {
    pub fn validate(&self) -> Result<(), Diagnostic> {
        let valid_name = |s: &str| normalize(s).as_deref() == Some(s) && !s.contains('.');
        if !valid_name(&self.name) || self.parameters.len() > 16 {
            return Err(fail(Span::START, "Invalid service procedure signature"));
        }
        let mut names = std::collections::BTreeSet::new();
        for p in &self.parameters {
            if !valid_name(&p.name) || !names.insert(&p.name) {
                return Err(fail(Span::START, "Invalid or duplicate service formal"));
            }
            p.kind.checked(Span::START)?;
        }
        if let Some(k) = self.result {
            k.checked(Span::START)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub values: Vec<(usize, String)>,
    pub result: Option<String>,
}
/// Implemented by the generated module. Each create initializes a new set of
/// globals. Calls use compiled procedure bodies with fresh locals and budgets.
pub trait NativeService: Sized {
    fn create() -> Result<Self, Diagnostic>;
    fn signatures() -> Vec<Signature>;
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        limits: ExecutionLimits,
    ) -> Result<Transfer, Diagnostic>;
}
/// Same-crate Rust module erasure for an explicitly statically linked producer.
/// No C ABI, symbol loader or authentication. Both sides require identical Rust
/// compiler/frontend crate identity, verified during their native link.
pub struct ErasedService(Box<dyn InvokeService>);
trait InvokeService {
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        limits: ExecutionLimits,
    ) -> Result<Transfer, Diagnostic>;
}
impl<N: NativeService + 'static> InvokeService for N {
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        limits: ExecutionLimits,
    ) -> Result<Transfer, Diagnostic> {
        NativeService::invoke(self, expected, inputs, limits)
    }
}
impl ErasedService {
    pub fn create<N: NativeService + 'static>() -> Result<Self, Diagnostic> {
        Ok(Self(Box::new(N::create()?)))
    }
    pub fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[&str],
        limits: ExecutionLimits,
    ) -> Result<Transfer, Diagnostic> {
        self.0.invoke(expected, inputs, limits)
    }
}

/// Private staged formals. No reference alias survives this text boundary.
pub struct Invocation<'a> {
    signature: &'a Signature,
    values: Vec<Value>,
}
fn canonical(kind: Kind, text: &str) -> Result<Value, Diagnostic> {
    let kind = kind.checked(Span::START)?;
    let value = runtime::input(kind, text, Span::START)?;
    if runtime::text(kind, &value, Span::START)? != text {
        return Err(fail(Span::START, "Noncanonical service scalar"));
    }
    Ok(value)
}
impl<'a> Invocation<'a> {
    pub fn new(
        signature: &'a Signature,
        expected: &Signature,
        inputs: &[&str],
    ) -> Result<Self, Diagnostic> {
        signature.validate()?;
        if signature != expected || inputs.len() != signature.parameters.len() {
            return Err(fail(Span::START, "Service signature/arity mismatch"));
        }
        let values = signature
            .parameters
            .iter()
            .zip(inputs)
            .map(|(p, t)| canonical(p.kind, t))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { signature, values })
    }
    pub fn character(&self, formal: usize) -> Result<String, Diagnostic> {
        match self.values.get(formal) {
            Some(Value::Text(v)) => Ok(v.clone()),
            _ => Err(fail(Span::START, "Service CHAR formal mismatch")),
        }
    }
    pub fn decimal(&self, formal: usize) -> Result<Decimal, Diagnostic> {
        match self.values.get(formal) {
            Some(Value::Number(v)) => Ok(Decimal(*v)),
            _ => Err(fail(Span::START, "Service numeric formal mismatch")),
        }
    }
    pub fn indicator(&self, formal: usize) -> Result<bool, Diagnostic> {
        match self.values.get(formal) {
            Some(Value::Boolean(v)) => Ok(*v),
            _ => Err(fail(Span::START, "Service IND formal mismatch")),
        }
    }
    pub fn set(&mut self, formal: usize, text: &str) -> Result<(), Diagnostic> {
        let p = self
            .signature
            .parameters
            .get(formal)
            .filter(|p| p.passing == Passing::Reference)
            .ok_or_else(|| fail(Span::START, "Service formal is not copy-in/out"))?;
        self.values[formal] = canonical(p.kind, text)?;
        Ok(())
    }
    pub fn finish(self, result: Option<String>) -> Result<Transfer, Diagnostic> {
        match (self.signature.result, result.as_deref()) {
            (Some(k), Some(t)) => {
                canonical(k, t)?;
            }
            (None, None) => {}
            _ => return Err(fail(Span::START, "Service result mismatch")),
        }
        let values = self
            .signature
            .parameters
            .iter()
            .zip(self.values)
            .enumerate()
            .filter(|(_, (p, _))| p.passing == Passing::Reference)
            .map(|(i, (p, v))| {
                Ok((
                    i,
                    runtime::text(p.kind.checked(Span::START)?, &v, Span::START)?,
                ))
            })
            .collect::<Result<Vec<_>, Diagnostic>>()?;
        Ok(Transfer { values, result })
    }
}
pub fn decimal_text(value: Decimal, kind: Kind) -> Result<String, Diagnostic> {
    let kind = kind.checked(Span::START)?;
    runtime::text(kind, &Value::Number(value.0), Span::START)
}
pub fn indicator_text(value: bool) -> String {
    if value { "*ON" } else { "*OFF" }.into()
}
