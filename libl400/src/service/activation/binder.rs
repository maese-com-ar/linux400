//! Host-registered procedure binding over A3/E2 residence.
//! Bounded artifacts are data; binder::image separately admits approved own C
//! images in process. No automatic native loading or authentication.
pub mod c;
pub mod cobol;
pub mod image;
pub mod imports;
pub mod mixed;
pub mod rpg;
use super::{Binding, Error, Image, JobHandle, MAX_COPY_OUT, Manager, Owner, Version};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::Arc};

const MAGIC: &[u8; 12] = b"L400SERVICE1";
const ABI: &str = "l400-service-text-static-v1";
const MAX_HEADER: usize = 32768;
fn invalid(message: &'static str) -> Error {
    Error::Invalid(message)
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value
            .bytes()
            .enumerate()
            .all(|(i, b)| b.is_ascii_uppercase() || (i > 0 && (b.is_ascii_digit() || b == b'_')))
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub operating_system: String,
    pub architecture: String,
    pub endian: String,
    pub pointer_bits: u32,
    pub environment: String,
}
impl Target {
    /// Compile-time target only, not attestation of libc/toolchain compatibility.
    pub fn current() -> Self {
        Self {
            operating_system: std::env::consts::OS.into(),
            architecture: std::env::consts::ARCH.into(),
            endian: if cfg!(target_endian = "little") {
                "little"
            } else {
                "big"
            }
            .into(),
            pointer_bits: usize::BITS,
            environment: if cfg!(target_env = "gnu") {
                "gnu"
            } else if cfg!(target_env = "musl") {
                "musl"
            } else {
                "other"
            }
            .into(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Scalar {
    Character { length: u32 },
    Decimal { precision: u32, scale: u32 },
    Indicator,
    Int16,
}
impl Scalar {
    fn maximum(&self) -> Result<usize, Error> {
        match *self {
            Self::Character { length } if (1..=4096).contains(&length) => Ok(length as usize),
            Self::Decimal { precision, scale } => {
                l400_prtf::DecimalType::new(precision, scale)
                    .map_err(|_| invalid("Decimal dimensions"))?;
                Ok(34)
            }
            Self::Indicator => Ok(4),
            Self::Int16 => Ok(6),
            _ => Err(invalid("Unsupported scalar dimensions")),
        }
    }
    fn validate(&self, text: &str) -> Result<(), Error> {
        if text.len() > self.maximum()? {
            return Err(invalid("Scalar capacity"));
        }
        let valid = match *self {
            Self::Character { length } => {
                text.len() == length as usize && text.bytes().all(|b| (32..=126).contains(&b))
            }
            Self::Decimal { precision, scale } => l400_prtf::DecimalType::new(precision, scale)
                .and_then(|d| d.decode(text))
                .is_ok(),
            Self::Indicator => matches!(text, "*ON" | "*OFF"),
            Self::Int16 => text.parse::<i16>().is_ok_and(|n| n.to_string() == text),
        };
        if valid {
            Ok(())
        } else {
            Err(invalid("Noncanonical scalar value"))
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Value,
    CopyOut,
    CopyInOut,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub name: String,
    pub mode: Mode,
    pub scalar: Scalar,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub name: String,
    pub native_symbol: String,
    pub semantic_version: u32,
    /// Order is the formal parameter order, never alphabetic variable order.
    pub parameters: Vec<Parameter>,
    pub result: Option<Scalar>,
    pub context: String,
}
impl Export {
    fn validate(&self) -> Result<(), Error> {
        if !name(&self.name)
            || self.semantic_version == 0
            || !matches!(
                self.context.as_str(),
                "none" | imports::CONTEXT | imports::resources::CONTEXT
            )
            || self.parameters.len() > 16
            || l400_format_bindings::validate_c_prefix(&self.native_symbol).is_err()
        {
            return Err(invalid("Unsupported export name/version/context/symbol"));
        }
        let mut seen = BTreeSet::new();
        let mut bytes = 0;
        for p in &self.parameters {
            if !name(&p.name) || !seen.insert(&p.name) {
                return Err(invalid("Duplicate/invalid formal parameter"));
            }
            bytes += p.scalar.maximum()?;
        }
        if let Some(t) = &self.result {
            bytes += t.maximum()?;
        }
        if bytes > 16384 {
            return Err(invalid("Formal storage exceeds 16384 bytes"));
        }
        Ok(())
    }
    pub fn signature(&self) -> Result<String, Error> {
        self.validate()?;
        serde_json::to_string(self)
            .map(|s| format!("L400EXPORT1|{s}"))
            .map_err(|_| invalid("Export encoding"))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor {
    pub descriptor_version: u32,
    pub abi: String,
    pub provider: String,
    pub producer: String,
    pub target: Target,
    pub exports: Vec<Export>,
}
impl Descriptor {
    pub fn local(provider: String, producer: String, exports: Vec<Export>) -> Self {
        Self {
            descriptor_version: 1,
            abi: ABI.into(),
            provider,
            producer,
            target: Target::current(),
            exports,
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        if !matches!(
            (self.descriptor_version, self.abi.as_str()),
            (1, ABI) | (2, imports::ABI) | (3, imports::resources::ABI)
        ) || !name(&self.provider)
            || self.producer.is_empty()
            || self.producer.len() > 96
            || !self.producer.bytes().all(|b| b.is_ascii_graphic())
            || self.target != Target::current()
            || self.exports.is_empty()
            || self.exports.len() > 32
        {
            return Err(invalid("Incompatible descriptor/ABI/target/producer"));
        }
        let mut names = BTreeSet::new();
        let mut symbols = BTreeSet::new();
        for e in &self.exports {
            e.validate()?;
            if e.context
                != match self.descriptor_version {
                    1 => "none",
                    2 => imports::CONTEXT,
                    _ => imports::resources::CONTEXT,
                }
            {
                return Err(invalid("Descriptor context/profile mismatch"));
            }
            if !names.insert(&e.name) || !symbols.insert(&e.native_symbol) {
                return Err(invalid("Duplicate export/symbol"));
            }
        }
        if serde_json::to_vec(self)
            .map_err(|_| invalid("Descriptor encoding"))?
            .len()
            > MAX_HEADER - 256
        {
            return Err(invalid("Descriptor capacity"));
        }
        Ok(())
    }
    pub fn signature(&self) -> Result<String, Error> {
        self.validate()?;
        serde_json::to_string(self)
            .map(|s| format!("L400SERVICE1|{s}"))
            .map_err(|_| invalid("Descriptor encoding"))
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    descriptor: Descriptor,
    payload_sha256: String,
}
/// A bounded manifest + associated data payload, not an executable image loader.
pub struct Artifact {
    descriptor: Descriptor,
    payload: Vec<u8>,
}
impl Artifact {
    pub fn encode(descriptor: &Descriptor, payload: &[u8]) -> Result<Vec<u8>, Error> {
        descriptor.validate()?;
        if payload.is_empty()
            || payload.len() > crate::compiler::MAX_NATIVE_MODULE - MAX_HEADER - 16
        {
            return Err(invalid("Artifact payload bounds"));
        }
        let h = serde_json::to_vec(&Header {
            descriptor: descriptor.clone(),
            payload_sha256: crate::spool::digest(payload),
        })
        .map_err(|_| invalid("Artifact encoding"))?;
        if h.len() > MAX_HEADER {
            return Err(invalid("Artifact header capacity"));
        }
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&(h.len() as u32).to_le_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(payload);
        Ok(out)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < 16
            || bytes.len() > crate::compiler::MAX_NATIVE_MODULE
            || &bytes[..12] != MAGIC
        {
            return Err(invalid("Bounded artifact framing; raw ELF unsupported"));
        }
        let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        if n == 0 || n > MAX_HEADER || n >= bytes.len() - 16 {
            return Err(invalid("Artifact header/payload bounds"));
        }
        let h: Header =
            serde_json::from_slice(&bytes[16..16 + n]).map_err(|_| invalid("Artifact schema"))?;
        h.descriptor.validate()?;
        let payload = &bytes[16 + n..];
        if crate::spool::digest(payload) != h.payload_sha256 {
            return Err(invalid("Artifact integrity"));
        }
        Ok(Self {
            descriptor: h.descriptor,
            payload: payload.into(),
        })
    }
    pub fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}
/// Arguments own snapshots. CopyOut is unreadable until set. VALUE cannot be set.
/// No live reference aliases, pointers, SQL context or retained caller borrows.
pub struct Arguments<'a> {
    export: &'a Export,
    values: Vec<Option<String>>,
}
impl<'a> Arguments<'a> {
    fn new(export: &'a Export, inputs: &[&str]) -> Result<Self, Error> {
        if inputs.len()
            != export
                .parameters
                .iter()
                .filter(|p| p.mode != Mode::CopyOut)
                .count()
        {
            return Err(invalid("Formal input count"));
        }
        let mut input = inputs.iter();
        let mut values = Vec::new();
        for p in &export.parameters {
            values.push(if p.mode == Mode::CopyOut {
                None
            } else {
                let s = *input.next().unwrap();
                p.scalar.validate(s)?;
                Some(s.into())
            });
        }
        Ok(Self { export, values })
    }
    pub fn get(&self, formal: usize) -> Result<&str, String> {
        self.values
            .get(formal)
            .and_then(|s| s.as_deref())
            .ok_or_else(|| "Formal input absent".into())
    }
    pub fn set(&mut self, formal: usize, value: String) -> Result<(), String> {
        let p = self
            .export
            .parameters
            .get(formal)
            .ok_or("Unknown formal output")?;
        if p.mode == Mode::Value {
            return Err("VALUE is immutable".into());
        }
        p.scalar.validate(&value).map_err(|e| e.to_string())?;
        self.values[formal] = Some(value);
        Ok(())
    }
    fn reply(self, result: Option<String>) -> Result<Reply, Error> {
        let out = Reply {
            values: self
                .values
                .into_iter()
                .enumerate()
                .filter_map(|(i, v)| {
                    if self.export.parameters[i].mode == Mode::Value {
                        None
                    } else {
                        Some((i as u32, v.unwrap_or_default()))
                    }
                })
                .collect(),
            result,
        };
        out.validate(self.export)?;
        Ok(out)
    }
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub values: Vec<(u32, String)>,
    pub result: Option<String>,
}
impl Reply {
    fn validate(&self, export: &Export) -> Result<(), Error> {
        let expected = export
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, p)| p.mode != Mode::Value)
            .collect::<Vec<_>>();
        if expected.len() != self.values.len() {
            return Err(invalid("Formal output count"));
        }
        for ((formal, p), (id, text)) in expected.iter().zip(&self.values) {
            if *formal != *id as usize {
                return Err(invalid("Formal output order"));
            }
            p.scalar.validate(text)?;
        }
        match (&export.result, &self.result) {
            (None, None) => Ok(()),
            (Some(t), Some(v)) => t.validate(v),
            _ => Err(invalid("Return type/presence")),
        }
    }
}
pub type Entry<S> = fn(&mut S, &mut Arguments<'_>) -> Result<Option<String>, String>;
pub struct LinkedExport<S> {
    pub contract: Export,
    pub entry: Entry<S>,
}
enum EntryPoint<S> {
    Plain(Entry<S>),
    Borrowed(imports::Entry<S>),
    Resources(imports::resources::Entry<S>),
}
struct ResolvedExport<S> {
    contract: Export,
    entry: EntryPoint<S>,
}
/// Host-owned immutable registrations. Function pointers are already resolved
/// by the trusted host (static or explicitly approved own image); descriptor/
/// payload association is an explicit trusted build assertion.
pub struct Registry<S> {
    descriptor: Descriptor,
    payload: Vec<u8>,
    exports: Vec<ResolvedExport<S>>,
    profile: Option<imports::Profile>,
    resource_requirements: Option<imports::resources::Requirements>,
    factory: Box<dyn Fn() -> Result<S, String> + Send + Sync>,
}
impl<S> Registry<S> {
    pub fn new(
        descriptor: Descriptor,
        payload: Vec<u8>,
        exports: Vec<LinkedExport<S>>,
        factory: impl Fn() -> Result<S, String> + Send + Sync + 'static,
    ) -> Result<Self, Error> {
        descriptor.validate()?;
        if descriptor.descriptor_version != 1 {
            return Err(invalid("Borrowed profile requires typed registration"));
        }
        Artifact::encode(&descriptor, &payload)?;
        if exports.len() != descriptor.exports.len()
            || !exports
                .iter()
                .zip(&descriptor.exports)
                .all(|(a, b)| a.contract == *b)
        {
            return Err(invalid(
                "Linked symbol table does not match full descriptor",
            ));
        }
        Ok(Self {
            descriptor,
            payload,
            exports: exports
                .into_iter()
                .map(|e| ResolvedExport {
                    contract: e.contract,
                    entry: EntryPoint::Plain(e.entry),
                })
                .collect(),
            profile: None,
            resource_requirements: None,
            factory: Box::new(factory),
        })
    }
    pub fn artifact(&self) -> Result<Vec<u8>, Error> {
        Artifact::encode(&self.descriptor, &self.payload)
    }
    pub fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }
}
struct Resident<S> {
    state: S,
    registry: Arc<Registry<S>>,
}
pub struct Job<S> {
    handle: JobHandle<Resident<S>>,
}
pub struct Service<S> {
    binding: Binding<Resident<S>>,
    registry: Arc<Registry<S>>,
}
pub struct Procedure<S> {
    binding: Binding<Resident<S>>,
    registry: Arc<Registry<S>>,
    export: usize,
}
impl<S> Service<S> {
    pub fn version(&self) -> &Version {
        self.binding.version()
    }
    pub fn resolve(&self, expected: &Export) -> Result<Procedure<S>, Error> {
        expected.validate()?;
        let i = self
            .registry
            .exports
            .iter()
            .position(|e| e.contract.name == expected.name)
            .ok_or(invalid("Unresolved explicit export"))?;
        if self.registry.exports[i].contract != *expected {
            return Err(invalid("Full export signature mismatch"));
        }
        Ok(Procedure {
            binding: self.binding.clone(),
            registry: self.registry.clone(),
            export: i,
        })
    }
}
impl<S> Procedure<S> {
    pub fn decode_reply(&self, bytes: &[u8]) -> Result<Reply, Error> {
        if bytes.len() > MAX_COPY_OUT {
            return Err(invalid("Reply bounds"));
        }
        let reply: Reply = serde_json::from_slice(bytes).map_err(|_| invalid("Reply schema"))?;
        reply.validate(&self.registry.exports[self.export].contract)?;
        Ok(reply)
    }
}
/// All registries are fixed before opening jobs. No fallback/autoload/search.
pub struct Binder<S> {
    manager: Manager<Resident<S>>,
    registries: Vec<Arc<Registry<S>>>,
    pub(in crate::service::activation::binder) admission_guard:
        Option<Arc<dyn Fn() -> Result<(), Error> + Send + Sync>>,
}
impl<S> Binder<S> {
    pub fn new(
        max_jobs: usize,
        max_versions: usize,
        registries: Vec<Registry<S>>,
    ) -> Result<Self, Error> {
        if registries.is_empty()
            || registries.len() > 8
            || registries.iter().map(|r| r.payload.len()).sum::<usize>()
                > crate::compiler::MAX_NATIVE_MODULE * 4
        {
            return Err(invalid("Static registry capacity"));
        }
        for (i, r) in registries.iter().enumerate() {
            if registries[..i]
                .iter()
                .any(|other| other.descriptor == r.descriptor && other.payload == r.payload)
            {
                return Err(invalid("Ambiguous duplicate artifact registration"));
            }
        }
        Ok(Self {
            manager: Manager::new(max_jobs, max_versions)?,
            registries: registries.into_iter().map(Arc::new).collect(),
            admission_guard: None,
        })
    }
    pub fn open(&self, owner: &Owner) -> Result<Job<S>, Error> {
        Ok(Job {
            handle: self.manager.open(owner)?,
        })
    }
    pub fn bind(
        &self,
        owner: &Owner,
        job: &Job<S>,
        reference: &str,
        expected: &Descriptor,
    ) -> Result<Service<S>, Error> {
        if expected.descriptor_version != 1 {
            return Err(invalid("Borrowed profile requires explicit graph linking"));
        }
        self.bind_registered(owner, job, reference, expected)
    }
    fn bind_registered(
        &self,
        owner: &Owner,
        job: &Job<S>,
        reference: &str,
        expected: &Descriptor,
    ) -> Result<Service<S>, Error> {
        expected.validate()?;
        let image = owner.image(reference)?;
        let artifact = Artifact::decode(image.bytes())?;
        if artifact.descriptor != *expected {
            return Err(invalid("Full import descriptor mismatch"));
        }
        let registry = self
            .registries
            .iter()
            .find(|r| r.descriptor == artifact.descriptor && r.payload == artifact.payload)
            .ok_or(invalid("Artifact not registered with linked provider"))?
            .clone();
        let binding = self
            .manager
            .bind(owner, &job.handle, reference, |again: &Image| {
                if again.version() != image.version() || again.bytes() != image.bytes() {
                    return Err("Artifact changed during binding".into());
                }
                Ok(Resident {
                    state: (registry.factory)()?,
                    registry: registry.clone(),
                })
            })?;
        if binding.version() != image.version() {
            return Err(Error::VersionChanged);
        }
        Ok(Service { binding, registry })
    }
    pub fn invoke(
        &self,
        owner: &Owner,
        job: &Job<S>,
        procedure: &Procedure<S>,
        inputs: &[&str],
        output: &mut [u8],
    ) -> Result<usize, Error> {
        let export = &procedure.registry.exports[procedure.export];
        let EntryPoint::Plain(entry) = export.entry else {
            return Err(invalid("Borrowed entry requires explicit graph context"));
        };
        let mut args = Arguments::new(&export.contract, inputs)?;
        self.manager
            .invoke(owner, &job.handle, &procedure.binding, output, |resident| {
                if !Arc::ptr_eq(&resident.registry, &procedure.registry) {
                    return Err("Resident provider association mismatch".into());
                }
                let result = entry(&mut resident.state, &mut args)?;
                let reply = args.reply(result).map_err(|e| e.to_string())?;
                serde_json::to_vec(&reply).map_err(|_| "Reply encoding".into())
            })
    }
    /// Explicit trusted-host disposal; no provider entry/remote cleanup invoked.
    pub fn reclaim(
        &self,
        owner: &Owner,
        job: &Job<S>,
        version: &Version,
    ) -> Result<Option<S>, Error> {
        self.manager
            .reclaim(owner, &job.handle, version)
            .map(|r| r.map(|s| s.state))
    }
    pub fn close(&self, owner: &Owner, job: &Job<S>) -> Result<Vec<S>, Error> {
        self.manager
            .close(owner, &job.handle)
            .map(|states| states.into_iter().map(|s| s.state).collect())
    }
}
#[cfg(test)]
#[path = "binder/tests.rs"]
mod tests;
