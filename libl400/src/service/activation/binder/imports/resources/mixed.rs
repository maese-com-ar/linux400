//! ABI3 composition of live, host-supplied registrations. Manifest bytes are
//! inspectable data, never factories, native approval, or a symbol resolver.
use super::*;
use crate::service::activation::{Error, binder::Artifact};
use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    C,
    Rpg,
    Cobol,
}
impl Language {
    fn marker(self) -> &'static [u8] {
        match self {
            Self::Rust => b"L400RUSTRESOURCEHOST1\n",
            Self::C => b"L400CRESOURCEIMAGE1\n",
            Self::Rpg => b"L400RPGRESOURCEIMAGE1\n",
            Self::Cobol => b"L400COBRESOURCEIMAGE1\n",
        }
    }
}
type Invoke<S> =
    fn(&mut S, &mut Arguments<'_>, &mut Context<'_, '_, State>) -> Result<Option<String>, String>;
trait Engine {
    fn invoke(
        &mut self,
        args: &mut Arguments<'_>,
        context: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String>;
    fn source(&self) -> &dyn Any;
    fn dispose(self: Box<Self>) -> Result<(), Error>;
}
struct Adapter<S> {
    source: S,
    invoke: Invoke<S>,
    dispose: fn(S) -> Result<(), Error>,
}
impl<S: 'static> Engine for Adapter<S> {
    fn invoke(
        &mut self,
        a: &mut Arguments<'_>,
        c: &mut Context<'_, '_, State>,
    ) -> Result<Option<String>, String> {
        (self.invoke)(&mut self.source, a, c)
    }
    fn source(&self) -> &dyn Any {
        &self.source
    }
    fn dispose(self: Box<Self>) -> Result<(), Error> {
        (self.dispose)(self.source)
    }
}
/// Deliberately not Send: libcob/native residences remain on their owning thread.
/// No native calls, rollback, replay or other implicit cleanup in Drop.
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
    /// Only after close/reclaim returned ownership. A failed disposal is not retried.
    pub fn dispose(self) -> Result<(), Error> {
        self.engine.dispose()
    }
}
fn enter(
    s: &mut State,
    a: &mut Arguments<'_>,
    c: &mut Context<'_, '_, State>,
) -> Result<Option<String>, String> {
    if !s.usable {
        c.inner.reject();
        return Err("Mixed resource instance unusable; explicit retirement required".into());
    }
    match catch_unwind(AssertUnwindSafe(|| s.engine.invoke(a, c))) {
        Ok(r) => r,
        Err(_) => {
            crate::cancellation::end_ack::note_unowned_failure();
            s.usable = false;
            c.inner.reject();
            Err("Mixed resource entry unwound; no replay/compensation".into())
        }
    }
}
const MAGIC: &[u8] = b"L400RESMIXED1";
fn capabilities(data: &[u8]) -> Result<(Requirements, &[u8]), Error> {
    let magic = b"L400RESOURCECAPS1";
    let offset = magic.len() + 4;
    if !data.starts_with(magic) || data.len() < offset {
        return Err(Error::Invalid("Resource carrier capabilities framing"));
    }
    let n = u32::from_le_bytes(data[magic.len()..offset].try_into().unwrap()) as usize;
    if n == 0 || n > 32768 || n >= data.len() - offset {
        return Err(Error::Invalid("Resource carrier capabilities bounds"));
    }
    let r: Requirements = serde_json::from_slice(&data[offset..offset + n])
        .map_err(|_| Error::Invalid("Resource carrier capabilities schema"))?;
    r.validate()?;
    if serde_json::to_vec(&r).map_err(|_| Error::Invalid("Capabilities encoding"))?
        != data[offset..offset + n]
    {
        return Err(Error::Invalid("Canonical capabilities required"));
    }
    Ok((r, &data[offset + n..]))
}
/// Exact metadata association, not provenance, Approval, or executable code.
pub struct Manifest {
    pub descriptor: Descriptor,
    pub profile: Profile,
    pub requirements: Requirements,
    pub language: Language,
}
impl Manifest {
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        let outer = Artifact::decode(bytes)?;
        let (profile, data) = super::super::split_payload(outer.payload())?;
        let (requirements, data) = capabilities(data)?;
        let offset = MAGIC.len() + 5;
        if !data.starts_with(MAGIC) || data.len() < offset {
            return Err(Error::Invalid("ABI3 mixed framing"));
        }
        let language = match data[MAGIC.len()] {
            1 => Language::Rust,
            2 => Language::C,
            3 => Language::Rpg,
            4 => Language::Cobol,
            _ => return Err(Error::Invalid("ABI3 mixed language")),
        };
        let n = u32::from_le_bytes(data[MAGIC.len() + 1..offset].try_into().unwrap()) as usize;
        if n != data.len() - offset {
            return Err(Error::Invalid("ABI3 mixed bounds"));
        }
        let source = Artifact::decode(&data[offset..])?;
        let (inner, recipe) = super::super::split_payload(source.payload())?;
        let (inner_caps, recipe) = capabilities(recipe)?;
        if outer.descriptor().descriptor_version != 3
            || profile != inner
            || requirements != inner_caps
            || outer.descriptor() != source.descriptor()
            || !recipe.starts_with(language.marker())
        {
            return Err(Error::Invalid(
                "ABI3 mixed source/contract/capabilities mismatch",
            ));
        }
        Ok(Self {
            descriptor: outer.descriptor().clone(),
            profile,
            requirements,
            language,
        })
    }
}
/// Pure carrier encoding for a reviewed source artifact; no Registry, factory,
/// symbol address, native approval or mapping is produced by this function.
pub(in crate::service::activation::binder) fn carrier_artifact(
    source: &[u8],
    language: Language,
) -> Result<Vec<u8>, Error> {
    let a = Artifact::decode(source)?;
    let (p, body) = super::super::split_payload(a.payload())?;
    let (req, _) = capabilities(body)?;
    let mut payload = MAGIC.to_vec();
    payload.push(match language {
        Language::Rust => 1,
        Language::C => 2,
        Language::Rpg => 3,
        Language::Cobol => 4,
    });
    payload.extend((source.len() as u32).to_le_bytes());
    payload.extend(source);
    let metadata =
        serde_json::to_vec(&req).map_err(|_| Error::Invalid("Resource metadata encoding"))?;
    let mut body = b"L400RESOURCECAPS1".to_vec();
    body.extend((metadata.len() as u32).to_le_bytes());
    body.extend(metadata);
    body.extend(payload);
    let out = Artifact::encode(a.descriptor(), &super::super::bound_payload(&p, &body)?)?;
    Manifest::decode(&out)?;
    Ok(out)
}
// Only typed linked Rust registration or immediately constructed approved image
// adapters enter here. Never reinterpret arbitrary source EntryPoint<S> as State.
pub(in crate::service::activation::binder) fn compose<S: 'static>(
    source: Registry<S>,
    language: Language,
    invoke: Invoke<S>,
    dispose: fn(S) -> Result<(), Error>,
) -> Result<Registry<State>, Error> {
    let bytes = source.artifact()?;
    let mut payload = MAGIC.to_vec();
    payload.push(match language {
        Language::Rust => 1,
        Language::C => 2,
        Language::Rpg => 3,
        Language::Cobol => 4,
    });
    payload.extend((bytes.len() as u32).to_le_bytes());
    payload.extend(bytes);
    let descriptor = source.descriptor;
    let profile = source
        .profile
        .ok_or(Error::Invalid("Resource profile required"))?;
    let requirements = source
        .resource_requirements
        .ok_or(Error::Invalid("Resource capabilities required"))?;
    let exports = descriptor
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.clone(),
            entry: enter,
        })
        .collect();
    let factory = source.factory;
    let out = registry(
        descriptor,
        profile,
        requirements,
        payload,
        exports,
        move || {
            let source = catch_unwind(AssertUnwindSafe(&factory))
                .map_err(|_| "Resource constructor unwound; no replay")??;
            Ok(State {
                language,
                usable: true,
                engine: Box::new(Adapter {
                    source,
                    invoke,
                    dispose,
                }),
            })
        },
    )?;
    Manifest::decode(&out.artifact()?)?;
    Ok(out)
}
/// Host supplies linked Rust code and source/build association, not client bytes.
pub fn rust_registry<S: 'static>(
    descriptor: Descriptor,
    profile: Profile,
    requirements: Requirements,
    payload: Vec<u8>,
    invoke: Invoke<S>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<State>, Error> {
    // Source entries cannot be invoked directly: the actual Rust function expects
    // the mixed graph context. Only compose's typed dispatch calls it.
    fn unused<S>(
        _: &mut S,
        _: &mut Arguments<'_>,
        _: &mut Context<'_, '_, S>,
    ) -> Result<Option<String>, String> {
        Err("Source-only registration".into())
    }
    let exports = descriptor
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.clone(),
            entry: unused::<S>,
        })
        .collect();
    let mut source = Language::Rust.marker().to_vec();
    source.extend(payload);
    compose(
        registry(descriptor, profile, requirements, source, exports, create)?,
        Language::Rust,
        invoke,
        |state| {
            // Contain each linked Rust disposal before the outer Vec<State>
            // iterator can unwind and drop other states during that unwind.
            // This is ordinary panic=unwind containment, not preemption or
            // protection against panic=abort/double panic inside a destructor.
            catch_unwind(AssertUnwindSafe(|| drop(state))).map_err(|_| {
                Error::Invalid(
                    "Linked Rust state disposal unwound; effects uncertain, never replayed",
                )
            })
        },
    )
}
