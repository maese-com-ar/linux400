//! Explicit RPG-FREE1 resource profile3. Statically linked own generated native
//! procedures share caller resources/budget; no C cast, interpreter or loader.
use super::*;
use crate::compiler::service::resources::rpg as producer;
use crate::service::activation::binder::imports::{Profile, resources as res};
use l400_rpg_frontend::native::service::{Accepted, BorrowedService, ErasedBorrowedService};
fn shape(e: &Export, s: &Signature) -> bool {
    if e.context != res::CONTEXT {
        return false;
    }
    let mut plain = e.clone();
    plain.context = "none".into();
    super::matches(&plain, s)
}
pub(crate) fn validate_tables(
    d: &Descriptor,
    p: &Profile,
    exports: &[Signature],
    imports: &[Signature],
) -> Result<(), Error> {
    d.validate()?;
    p.bytes()?;
    if d.descriptor_version != 3
        || p.profile_version != 2
        || p.context != res::CONTEXT
        || exports.len() != d.exports.len()
        || imports.len() != p.imports.len()
        || exports.iter().chain(imports).any(|s| s.validate().is_err())
        || !d.exports.iter().zip(exports).all(|(e, s)| shape(e, s))
        || !p.imports.iter().zip(imports).all(|(i, s)| {
            let mut e = i.export.clone();
            e.name = i.alias.clone();
            shape(&e, s)
        })
    {
        return Err(invalid(
            "RPG resource profile3 compiled export/import tables mismatch",
        ));
    }
    Ok(())
}
struct ProgramState {
    native: ErasedBorrowedService,
    exports: Arc<[Export]>,
    signatures: Arc<[Signature]>,
    imports: Arc<[Signature]>,
    profile: Arc<Profile>,
}
enum Carrier<H> {
    Program(ProgramState),
    Host(H),
}
pub struct Provider<H> {
    carrier: Carrier<H>,
}
impl<H> Provider<H> {
    pub fn host(state: H) -> Self {
        Self {
            carrier: Carrier::Host(state),
        }
    }
    pub fn host_mut(&mut self) -> Result<&mut H, String> {
        match &mut self.carrier {
            Carrier::Host(s) => Ok(s),
            Carrier::Program(_) => Err("RPG state is not Rust provider state".into()),
        }
    }
}
/// Associate a reviewed own statically compiled generated Service with its
/// actual source/emission and object construction package. The module bytes in
/// the package are NOT loaded/executed; N is explicitly linked by the host.
/// Signature/source hashes are integrity associations, not native provenance.
pub fn registry<N: BorrowedService + 'static, H: 'static>(
    package: &producer::Package,
    source: &str,
    emitted: &str,
) -> Result<Registry<Provider<H>>, Error> {
    package.verify_source(source, emitted)?;
    let config = package.config();
    let signatures = N::signatures();
    let imports = N::imports();
    validate_tables(&config.descriptor, &config.profile, &signatures, &imports)?;
    if crate::compiler::service::borrowed::native::Tables::from_signatures(&signatures, &imports)
        != *package.tables()
    {
        return Err(invalid(
            "RPG resource native passing tables differ from package",
        ));
    }
    let mut payload = b"L400RPGRESOURCES1\nSTATIC-GENERATED\n".to_vec();
    payload.extend(package.bytes());
    let exports: Arc<[Export]> = config.descriptor.exports.clone().into();
    let signatures: Arc<[Signature]> = signatures.into();
    let imports: Arc<[Signature]> = imports.into();
    let profile = Arc::new(config.profile.clone());
    res::registry(
        config.descriptor.clone(),
        (*profile).clone(),
        config.requirements.clone(),
        payload,
        exports
            .iter()
            .map(|e| res::LinkedExport {
                contract: e.clone(),
                entry: invoke::<H>,
            })
            .collect(),
        move || {
            Ok(Provider {
                carrier: Carrier::Program(ProgramState {
                    native: ErasedBorrowedService::create::<N>().map_err(|e| e.to_string())?,
                    exports: exports.clone(),
                    signatures: signatures.clone(),
                    imports: imports.clone(),
                    profile: profile.clone(),
                }),
            })
        },
    )
}
fn invoke<H>(
    provider: &mut Provider<H>,
    args: &mut Arguments<'_>,
    context: &mut res::Context<'_, '_, Provider<H>>,
) -> Result<Option<String>, String> {
    let Carrier::Program(p) = &mut provider.carrier else {
        return Err("Host provider is not an RPG procedure".into());
    };
    let index = p
        .exports
        .iter()
        .position(|e| e == args.export)
        .ok_or("RPG resource export association")?;
    let inputs = (0..args.export.parameters.len())
        .map(|i| args.get(i))
        .collect::<Result<Vec<_>, _>>()?;
    let mut bridge = borrowed::Bridge {
        context: &mut context.inner,
        signatures: &p.imports,
        profile: &p.profile,
    };
    let transfer = p
        .native
        .invoke_shared(&p.signatures[index], &inputs, &mut bridge)
        .map_err(|e| e.to_string())?;
    Accepted::new(&p.signatures[index], transfer.clone()).map_err(|e| e.to_string())?;
    for (i, t) in transfer.values {
        args.set(i, t)?;
    }
    Ok(transfer.result)
}
#[cfg(all(test, feature = "native-service-resource-rpg-tests"))]
mod tests;
