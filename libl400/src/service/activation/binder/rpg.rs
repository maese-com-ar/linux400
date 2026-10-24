//! Linked native RPG procedure adapter for the local static binder A3/E2.
//! No loader, object publication, installed program entry or external DCL-PR.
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
    let mut bound = format!(
        "L400RPGSERVICE1\n{:?}\n{}:{}\n",
        signatures, limits.steps, limits.call_depth
    )
    .into_bytes();
    bound.extend(payload);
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

#[cfg(test)]
mod tests;
