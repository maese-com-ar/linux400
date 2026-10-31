//! Same-crate typed composition of reviewed own borrowed producers. Data packages
//! never resolve symbols or load binaries; the host supplies linked registrations.
use super::*;
use imports::{Context, Profile};
use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
};
pub mod package;
pub use package::{Member, Package};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    C,
    Cobol,
    Rpg,
}
impl Language {
    fn tag(self) -> u8 {
        match self {
            Self::Rust => 1,
            Self::C => 2,
            Self::Cobol => 3,
            Self::Rpg => 4,
        }
    }
    fn from_tag(tag: u8) -> Result<Self, Error> {
        match tag {
            1 => Ok(Self::Rust),
            2 => Ok(Self::C),
            3 => Ok(Self::Cobol),
            4 => Ok(Self::Rpg),
            _ => Err(invalid("Mixed producer language")),
        }
    }
    fn source_marker(self) -> &'static [u8] {
        match self {
            Self::Rust => b"L400RUSTBORROWED1\n",
            Self::C => b"L400CBORROWED1\nABI2\n",
            Self::Cobol => b"L400COBBORROWED1\nABI2\n",
            Self::Rpg => b"L400RPGBORROWED1\n",
        }
    }
}
trait Engine {
    fn invoke(
        &mut self,
        args: &mut Arguments<'_>,
        context: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String>;
    fn source(&self) -> &dyn Any;
    fn into_source(self: Box<Self>) -> Box<dyn Any>;
}
type Invoke<S> =
    fn(&mut S, &mut Arguments<'_>, &mut Context<'_, '_, State>) -> Result<Option<String>, String>;
type Dispatch<S> = dyn Fn(&mut S, &mut Arguments<'_>, &mut Context<'_, '_, State>) -> Result<Option<String>, String>
    + Send
    + Sync;
struct Adapter<S> {
    source: S,
    invoke: Box<Dispatch<S>>,
}
impl<S: 'static> Engine for Adapter<S> {
    fn invoke(
        &mut self,
        args: &mut Arguments<'_>,
        context: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String> {
        (self.invoke)(&mut self.source, args, context)
    }
    fn source(&self) -> &dyn Any {
        &self.source
    }
    fn into_source(self: Box<Self>) -> Box<dyn Any> {
        Box::new(self.source)
    }
}
/// Residence owns the exact source type. No Send: an included libcob lease must
/// stay on its runtime thread. Views/retirement do not call native code or tidy.
pub struct State {
    language: Language,
    usable: bool,
    engine: Box<dyn Engine>,
}
impl State {
    pub fn language(&self) -> Language {
        self.language
    }
    pub fn source<S: 'static>(&self) -> Option<&S> {
        self.engine.source().downcast_ref()
    }
    pub fn into_source<S: 'static>(self) -> Result<S, Self> {
        if !self.engine.source().is::<S>() {
            return Err(self);
        }
        Ok(*self
            .engine
            .into_source()
            .downcast::<S>()
            .expect("Typed private engine identity"))
    }
}
fn enter(
    state: &mut State,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    if !state.usable {
        context.reject();
        return Err("Mixed producer unusable; explicit retirement required".into());
    }
    match catch_unwind(AssertUnwindSafe(|| state.engine.invoke(args, context))) {
        Ok(result) => result,
        Err(_) => {
            crate::cancellation::end_ack::note_unowned_failure();
            state.usable = false;
            context.reject();
            Err("Mixed producer unwound; state retained for explicit retirement".into())
        }
    }
}
const MAGIC: &[u8] = b"L400MIXED1";
fn payload(language: Language, source: &[u8]) -> Result<Vec<u8>, Error> {
    if source.len() > crate::compiler::MAX_NATIVE_MODULE {
        return Err(Error::Capacity);
    }
    let mut out = MAGIC.to_vec();
    out.push(language.tag());
    out.extend((source.len() as u32).to_le_bytes());
    out.extend(source);
    Ok(out)
}
/// Pure preflight before mapping an approved image: nested carrier bounds and
/// source association must already hold before any native mapping is created.
pub(super) fn carrier_artifact(
    descriptor: &Descriptor,
    profile: &Profile,
    language: Language,
    source: &[u8],
) -> Result<Vec<u8>, Error> {
    let bytes = Artifact::encode(
        descriptor,
        &imports::bound_payload(profile, &payload(language, source)?)?,
    )?;
    Carrier::decode(&bytes)?;
    Ok(bytes)
}
/// Validated carrier only, not executable code or proof of provenance.
pub(super) struct Carrier {
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub language: Language,
}
impl Carrier {
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let outer = Artifact::decode(bytes)?;
        let (profile, data) = imports::split_payload(outer.payload())?;
        let start = MAGIC.len() + 5;
        if !data.starts_with(MAGIC) || data.len() < start {
            return Err(invalid("Mixed carrier framing"));
        }
        let language = Language::from_tag(data[MAGIC.len()])?;
        let n = u32::from_le_bytes(data[MAGIC.len() + 1..start].try_into().unwrap()) as usize;
        if n != data.len() - start {
            return Err(invalid("Mixed carrier bounds"));
        }
        let source = Artifact::decode(&data[start..])?;
        let (inner, recipe) = imports::split_payload(source.payload())?;
        if source.descriptor() != outer.descriptor()
            || inner.bytes()? != profile.bytes()?
            || !recipe.starts_with(language.source_marker())
        {
            return Err(invalid("Mixed source recipe/contract association"));
        }
        Ok(Self {
            descriptor: outer.descriptor,
            profile,
            language,
        })
    }
}
fn finish(
    descriptor: Descriptor,
    profile: Profile,
    language: Language,
    source: Vec<u8>,
    factory: impl Fn() -> Result<State, String> + Send + Sync + 'static,
) -> Result<Registry<State>, Error> {
    let exports = descriptor
        .exports
        .iter()
        .map(|e| imports::LinkedExport {
            contract: e.clone(),
            entry: enter,
        })
        .collect();
    let r = imports::registry(
        descriptor,
        profile,
        payload(language, &source)?,
        exports,
        move || {
            catch_unwind(AssertUnwindSafe(&factory)).unwrap_or_else(|_| {
                Err("Mixed constructor unwound; previous effects retained".into())
            })
        },
    )?;
    Carrier::decode(&r.artifact()?)?;
    Ok(r)
}
pub(super) fn compose<S: 'static>(
    source: Registry<S>,
    language: Language,
    invoke: Invoke<S>,
) -> Result<Registry<State>, Error> {
    let artifact = source.artifact()?;
    let profile = source
        .profile
        .clone()
        .ok_or(invalid("Borrowed source required"))?;
    let descriptor = source.descriptor.clone();
    // This private path receives only the immediately constructed known language
    // builder (or approved image's typed residence adapter). It does not
    // reinterpret a caller-supplied registry or its entries.
    let factory = source.factory;
    finish(descriptor, profile, language, artifact, move || {
        Ok(State {
            language,
            usable: true,
            engine: Box::new(Adapter {
                source: factory()?,
                invoke: Box::new(invoke),
            }),
        })
    })
}
/// # Safety
/// Same reviewed own linked C ABI2/layout/span/charging contract as c::borrowed.
/// No byte loader or installed entry; only the typed graph state is composed.
pub unsafe fn c_registry<S: 'static>(
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
    definitions: Vec<c::borrowed::Definition>,
    declarations: Vec<c::borrowed::ImportDefinition>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<State>, Error> {
    // SAFETY: caller supplies the unchanged own C producer association contract.
    let source = unsafe {
        c::borrowed::registry(
            descriptor,
            profile,
            payload,
            definitions,
            declarations,
            create,
        )
    }?;
    compose(source, Language::C, c::borrowed::invoke_with::<S, State>)
}
pub fn rpg_registry<N: l400_rpg_frontend::native::service::BorrowedService + 'static>(
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
) -> Result<Registry<State>, Error> {
    compose(
        rpg::borrowed::registry::<N>(descriptor, profile, payload)?,
        Language::Rpg,
        rpg::borrowed::invoke_with::<State>,
    )
}
/// # Safety
/// Same own IS INITIAL shim/module/frame/runtime contract as cobol::borrowed.
/// Runtime/Lease remain owned by the source instance; hosts are never cast.
pub unsafe fn cobol_registry(
    runtime: &cobol::Runtime,
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
    state: cobol::StateLayout,
    definitions: Vec<cobol::borrowed::Definition>,
    declarations: Vec<cobol::borrowed::ImportDefinition>,
) -> Result<Registry<State>, Error> {
    // SAFETY: caller supplies the unchanged own COBOL producer/runtime contract.
    let source = unsafe {
        cobol::borrowed::registry(
            runtime,
            descriptor,
            profile,
            payload,
            state,
            definitions,
            declarations,
        )
    }?;
    compose(
        source,
        Language::Cobol,
        cobol::borrowed::invoke_with::<State>,
    )
}
pub struct RustExport<S> {
    pub contract: Export,
    pub entry: Invoke<S>,
}
/// Own same-crate Rust bodies explicitly borrow Context<State>, without casting
/// a previous Context<S>. The code association is a trusted host assertion.
pub fn rust_registry<S: 'static>(
    descriptor: Descriptor,
    profile: Profile,
    source_payload: Vec<u8>,
    definitions: Vec<RustExport<S>>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<State>, Error> {
    descriptor.validate()?;
    profile.bytes()?;
    if source_payload.is_empty()
        || definitions.len() != descriptor.exports.len()
        || !definitions
            .iter()
            .zip(&descriptor.exports)
            .all(|(d, e)| d.contract == *e)
    {
        return Err(invalid("Rust mixed export table/payload"));
    }
    let mut recipe = Language::Rust.source_marker().to_vec();
    recipe.extend(source_payload);
    let source = Artifact::encode(&descriptor, &imports::bound_payload(&profile, &recipe)?)?;
    let definitions: Arc<[RustExport<S>]> = definitions.into();
    finish(descriptor, profile, Language::Rust, source, move || {
        let definitions = definitions.clone();
        Ok(State {
            language: Language::Rust,
            usable: true,
            engine: Box::new(Adapter {
                source: create()?,
                invoke: Box::new(
                    move |state: &mut S,
                          args: &mut Arguments<'_>,
                          context: &mut Context<'_, '_, State>| {
                        let entry = definitions
                            .iter()
                            .find(|d| d.contract == *args.export)
                            .ok_or("Rust mixed full export association")?
                            .entry;
                        entry(state, args, context)
                    },
                ),
            }),
        })
    })
}
#[cfg(test)]
mod tests;
