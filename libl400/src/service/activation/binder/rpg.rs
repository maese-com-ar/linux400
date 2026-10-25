//! Linked native RPG procedure adapter for the local static binder A3/E2.
//! No automatic loader, object publication or installed program entry.
pub mod borrowed;
pub mod directory;
pub mod resources;
use super::*;
use l400_rpg_frontend::{
    ExecutionLimits,
    native::{
        Kind,
        service::{NativeService, Passing, Signature},
    },
};

pub struct Provider<N> {
    native: N,
    exports: Arc<[Export]>,
    signatures: Arc<[Signature]>,
    limits: ExecutionLimits,
}
impl<N> Provider<N> {
    pub fn into_inner(self) -> N {
        self.native
    }
}
fn scalar(kind: Kind) -> Scalar {
    match kind {
        Kind::Character(n) => Scalar::Character { length: n as u32 },
        Kind::Packed(precision, scale) => Scalar::Decimal { precision, scale },
        Kind::Indicator => Scalar::Indicator,
        Kind::Integer16 => Scalar::Int16,
    }
}
fn matches(export: &Export, signature: &Signature) -> bool {
    export.name == signature.name
        && export.context == "none"
        && export.result == signature.result.map(scalar)
        && export.parameters.len() == signature.parameters.len()
        && export
            .parameters
            .iter()
            .zip(&signature.parameters)
            .all(|(p, s)| {
                p.name == s.name
                    && p.scalar == scalar(s.kind)
                    && p.mode
                        == match s.passing {
                            Passing::Value | Passing::Const => Mode::Value,
                            Passing::Reference => Mode::CopyInOut,
                        }
            })
}
pub(crate) fn validate_exports(
    descriptor: &Descriptor,
    signatures: &[Signature],
) -> Result<(), Error> {
    descriptor.validate()?;
    if signatures.len() != descriptor.exports.len()
        || signatures.iter().any(|s| s.validate().is_err())
        || !descriptor
            .exports
            .iter()
            .zip(signatures)
            .all(|(e, s)| matches(e, s))
    {
        return Err(invalid("RPG compiled export table/signature mismatch"));
    }
    Ok(())
}
/// Existing static construction recipe, shared by packaging and registration.
pub fn construction_payload(
    signatures: &[Signature],
    limits: ExecutionLimits,
    payload: &[u8],
) -> Result<Vec<u8>, Error> {
    l400_rpg_frontend::native::ControlBudget::new(limits)
        .map_err(|_| invalid("Invalid RPG service budget"))?;
    for s in signatures {
        s.validate().map_err(|_| invalid("Invalid RPG signature"))?;
    }
    let mut bound = format!(
        "L400RPGSERVICE1\n{:?}\n{}:{}\n",
        signatures, limits.steps, limits.call_depth
    )
    .into_bytes();
    bound.extend_from_slice(payload);
    Ok(bound)
}
/// Register explicitly linked procedures emitted by this exact frontend version.
/// The payload remains a trusted build assertion, never executable catalog data.
/// Reference formals are independent copy-in/out snapshots, without live aliases.
pub fn registry<N: NativeService + 'static>(
    descriptor: Descriptor,
    payload: Vec<u8>,
    limits: ExecutionLimits,
) -> Result<Registry<Provider<N>>, Error> {
    descriptor.validate()?;
    l400_rpg_frontend::native::ControlBudget::new(limits)
        .map_err(|_| invalid("Invalid RPG service budget"))?;
    let signatures: Arc<[Signature]> = N::signatures().into();
    if signatures.len() != descriptor.exports.len()
        || signatures.iter().any(|s| s.validate().is_err())
        || !descriptor
            .exports
            .iter()
            .zip(signatures.iter())
            .all(|(e, s)| matches(e, s))
    {
        return Err(invalid("RPG compiled export table/signature mismatch"));
    }
    let exports: Arc<[Export]> = descriptor.exports.clone().into();
    let entries = descriptor
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.clone(),
            entry: invoke::<N>,
        })
        .collect();
    // Bind the invocation budget and exact native passing distinctions, including
    // CONST vs VALUE, into the artifact's construction recipe as well as payload.
    let bound = construction_payload(&signatures, limits, &payload)?;
    Registry::new(descriptor, bound, entries, move || {
        Ok(Provider {
            native: N::create().map_err(|e| e.to_string())?,
            exports: exports.clone(),
            signatures: signatures.clone(),
            limits,
        })
    })
}
fn invoke<N: NativeService>(
    provider: &mut Provider<N>,
    args: &mut Arguments<'_>,
) -> Result<Option<String>, String> {
    let index = provider
        .exports
        .iter()
        .position(|e| e == args.export)
        .ok_or("RPG export association mismatch")?;
    let inputs = (0..args.export.parameters.len())
        .map(|i| args.get(i))
        .collect::<Result<Vec<_>, _>>()?;
    let transfer = provider
        .native
        .invoke(&provider.signatures[index], &inputs, provider.limits)
        .map_err(|e| e.to_string())?;
    let expected = args
        .export
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mode == Mode::CopyInOut)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if transfer.values.iter().map(|(i, _)| *i).collect::<Vec<_>>() != expected {
        return Err("RPG formal copy-out table mismatch".into());
    }
    for (i, t) in transfer.values {
        args.set(i, t)?;
    }
    Ok(transfer.result)
}

/// Explicit borrowed import table. No catalog discovery, loader or job adoption.
pub struct Imports<'a, S> {
    binder: &'a Binder<S>,
    owner: &'a Owner,
    job: &'a Job<S>,
    signatures: Vec<Signature>,
    procedures: Vec<Procedure<S>>,
}
impl<'a, S> Imports<'a, S> {
    pub fn new(
        binder: &'a Binder<S>,
        owner: &'a Owner,
        job: &'a Job<S>,
        signatures: &[Signature],
        procedures: Vec<Procedure<S>>,
    ) -> Result<Self, Error> {
        let mut names = std::collections::BTreeSet::new();
        if signatures.is_empty() || signatures.len() > 32 || signatures.len() != procedures.len() {
            return Err(invalid("Explicit RPG import table length"));
        }
        for (s, p) in signatures.iter().zip(&procedures) {
            s.validate()
                .map_err(|_| invalid("Invalid RPG import signature"))?;
            let export = &p.registry.exports[p.export].contract;
            if !names.insert(&s.name) || !matches(export, s) {
                return Err(invalid("RPG import/full resolved export mismatch"));
            }
        }
        Ok(Self {
            binder,
            owner,
            job,
            signatures: signatures.to_vec(),
            procedures,
        })
    }
}
fn client_error(error: impl std::fmt::Display) -> l400_rpg_frontend::Diagnostic {
    l400_rpg_frontend::Diagnostic {
        line: 1,
        column: 1,
        message: error.to_string(),
    }
}
impl<S> l400_rpg_frontend::native::service::Dispatcher for Imports<'_, S> {
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[String],
        accept: &mut dyn FnMut(
            l400_rpg_frontend::native::service::Transfer,
        ) -> Result<(), l400_rpg_frontend::Diagnostic>,
    ) -> Result<(), l400_rpg_frontend::Diagnostic> {
        let index = self
            .signatures
            .iter()
            .position(|s| s == expected)
            .ok_or_else(|| client_error("Unresolved exact RPG import"))?;
        let p = &self.procedures[index];
        let mut wire = vec![0; MAX_COPY_OUT];
        let values = inputs.iter().map(String::as_str).collect::<Vec<_>>();
        let length = self
            .binder
            .invoke(self.owner, self.job, p, &values, &mut wire)
            .map_err(client_error)?;
        let staged = p
            .decode_reply(&wire[..length])
            .map_err(client_error)
            .and_then(|reply| {
                let transfer = l400_rpg_frontend::native::service::Transfer {
                    values: reply
                        .values
                        .into_iter()
                        .map(|(i, t)| (i as usize, t))
                        .collect(),
                    result: reply.result,
                };
                l400_rpg_frontend::native::service::Accepted::new(expected, transfer.clone())?;
                Ok(transfer)
            });
        // Revalidate after decoding/staging, retaining the residence lock through
        // generated consumer copy-out. This is the existing final A3 boundary.
        self.binder
            .manager
            .accept(self.owner, &self.job.handle, &p.binding, || {
                // A staging error is also released only after the A3 check.
                accept(staged?)
            })
            .map_err(client_error)?
    }
}

#[cfg(test)]
mod tests;
