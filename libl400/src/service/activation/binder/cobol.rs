//! GnuCOBOL text-record procedure adapter; no runtime discovery/native loader.
pub mod borrowed;
use super::*;
use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::Values;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};
pub(in crate::service::activation::binder) mod runtime;
use runtime::Lease;
pub use runtime::{Runtime, RuntimeOps};
mod generate;
pub use generate::Sources;
#[derive(Clone)]
pub struct StateLayout {
    binding: RecordBinding,
    initial: Vec<u8>,
}
impl StateLayout {
    pub fn from_printer_record(
        source: &str,
        format: &str,
        initial: &Values,
    ) -> Result<Self, Error> {
        let binding = RecordBinding::compile(Kind::Printer, source, format)
            .map_err(|_| invalid("COBOL state layout"))?;
        let bytes = binding
            .encode(initial)
            .map_err(|_| invalid("COBOL state initial values"))?;
        if bytes.len() > 65536 || binding.fields().len() > 32 {
            return Err(Error::Capacity);
        }
        Ok(Self {
            binding,
            initial: bytes,
        })
    }
    pub fn decode(&self, bytes: &[u8]) -> Result<Values, Error> {
        self.binding
            .decode(bytes)
            .map_err(|_| invalid("COBOL state record corrupt"))
    }
    pub fn initial(&self) -> &[u8] {
        &self.initial
    }
}
#[derive(Clone)]
pub struct FrameLayout {
    export: Export,
    record: RecordBinding,
    prefix: Vec<u8>,
}
impl FrameLayout {
    pub fn new(export: Export) -> Result<Self, Error> {
        export.validate()?;
        let mut source = String::from("     A          R ARGS\n");
        let mut fields = export
            .parameters
            .iter()
            .map(|p| p.scalar.clone())
            .collect::<Vec<_>>();
        if let Some(r) = &export.result {
            fields.push(r.clone());
        }
        for (i, t) in fields.iter().enumerate() {
            let width = t.maximum()?;
            if width > 255 {
                return Err(invalid(
                    "COBOL initial record adapter requires scalar width <=255",
                ));
            }
            let name = if i == export.parameters.len() {
                "RESULT".into()
            } else {
                format!("P{i}")
            };
            let mut line = vec![b' '; 44];
            line[5] = b'A';
            line[18..18 + name.len()].copy_from_slice(name.as_bytes());
            line[29..34].copy_from_slice(format!("{width:>5}").as_bytes());
            line[34] = b'A';
            line[37] = b'O';
            line[38..41].copy_from_slice(format!("{:>3}", i + 1).as_bytes());
            line[41..44].copy_from_slice(b"  1");
            source.push_str(&String::from_utf8(line).unwrap());
            source.push('\n');
        }
        let record = RecordBinding::compile(Kind::Printer, &source, "ARGS")
            .map_err(|_| invalid("COBOL argument record layout"))?;
        let signature = export.signature()?;
        let mut prefix = if export.context == imports::resources::CONTEXT {
            b"L400COBSVC3"
        } else if export.context == imports::CONTEXT {
            b"L400COBSVC2"
        } else {
            b"L400COBSVC1"
        }
        .to_vec();
        prefix.extend_from_slice(&(signature.len() as u32).to_le_bytes());
        prefix.extend_from_slice(signature.as_bytes());
        if prefix.len() + record.record_len() > 65536 {
            return Err(Error::Capacity);
        }
        Ok(Self {
            export,
            record,
            prefix,
        })
    }
    pub fn len(&self) -> usize {
        self.prefix.len() + self.record.record_len()
    }
    pub fn is_empty(&self) -> bool {
        false
    }
    pub fn initialize(&self) -> Vec<u8> {
        let mut b = self.prefix.clone();
        b.extend(self.record.initialize());
        b
    }
    fn decode(&self, bytes: &[u8]) -> Result<Values, Error> {
        if bytes.len() != self.len() || !bytes.starts_with(&self.prefix) {
            return Err(invalid("Complete COBOL service contract mismatch"));
        }
        self.record
            .decode(&bytes[self.prefix.len()..])
            .map_err(|_| invalid("COBOL argument record"))
    }
    fn encode(&self, values: &Values) -> Result<Vec<u8>, Error> {
        let mut b = self.prefix.clone();
        b.extend(
            self.record
                .encode(values)
                .map_err(|_| invalid("COBOL argument encoding"))?,
        );
        Ok(b)
    }
}
#[repr(C)]
struct NativeState {
    data: *mut u8,
    length: u32,
    bytes: Vec<u8>,
}
impl NativeState {
    fn new(bytes: Vec<u8>) -> Self {
        let mut s = Self {
            data: ptr::null_mut(),
            length: bytes.len() as u32,
            bytes,
        };
        s.data = s.bytes.as_mut_ptr();
        s
    }
    fn valid(&self) -> bool {
        self.data == self.bytes.as_ptr().cast_mut() && self.length as usize == self.bytes.len()
    }
}
#[derive(Clone)]
pub struct Definition {
    pub native: c::Definition,
    pub module: String,
}
/// Existing initial-record/module-map recipe, without runtime initialization.
pub fn construction_payload(
    state: &StateLayout,
    modules: &[String],
    payload: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut recipe = b"L400COBREG1".to_vec();
    recipe.extend_from_slice(&(state.initial.len() as u32).to_le_bytes());
    recipe.extend_from_slice(&state.initial);
    for module in modules {
        runtime::module_name(module)?;
        recipe.extend_from_slice(&(module.len() as u32).to_le_bytes());
        recipe.extend_from_slice(module.as_bytes());
    }
    recipe.extend_from_slice(payload);
    Ok(recipe)
}
pub struct Instance {
    native: c::Provider<NativeState>,
    lease: Lease,
    layout: Arc<StateLayout>,
    definitions: Arc<[Definition]>,
    valid: bool,
}
impl Instance {
    pub fn state(&self) -> Result<Values, Error> {
        self.layout.decode(&self.native.state_ref().bytes)
    }
}
/// # Safety
/// Definitions are linked GnuCOBOL procedure shims generated by Sources, with
/// explicit module keys and caller-state records, no hidden shared globals.
/// Code remains linked for process lifetime and follows the C ABI safety rules.
pub unsafe fn registry(
    runtime: &Runtime,
    descriptor: Descriptor,
    payload: Vec<u8>,
    state: StateLayout,
    definitions: Vec<Definition>,
) -> Result<Registry<Instance>, Error> {
    descriptor.validate()?;
    if definitions.len() != descriptor.exports.len()
        || !definitions
            .iter()
            .zip(&descriptor.exports)
            .all(|(d, e)| d.native.contract == *e)
    {
        return Err(invalid("COBOL entry table/signatures"));
    }
    for d in &definitions {
        runtime::module_name(&d.module)?;
        FrameLayout::new(d.native.contract.clone())?;
    }
    // Pin the known construction recipe too; a new initial record/module map
    // must not silently reuse residence under an otherwise identical artifact.
    let recipe = construction_payload(
        &state,
        &definitions
            .iter()
            .map(|d| d.module.clone())
            .collect::<Vec<_>>(),
        &payload,
    )?;
    let definitions: Arc<[Definition]> = definitions.into();
    let native: Arc<[c::Definition]> = definitions
        .iter()
        .map(|d| d.native.clone())
        .collect::<Vec<_>>()
        .into();
    let layout = Arc::new(state);
    let core = runtime.core.clone();
    let exports = descriptor
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.clone(),
            entry: invoke as Entry<Instance>,
        })
        .collect();
    Registry::new(descriptor, recipe, exports, move || {
        let lease = core.instance().map_err(|e| e.to_string())?;
        let state = NativeState::new(layout.initial.clone());
        Ok(Instance {
            native: c::Provider::registered(state, native.clone()),
            lease,
            layout: layout.clone(),
            definitions: definitions.clone(),
            valid: true,
        })
    })
}
fn invoke(instance: &mut Instance, args: &mut Arguments<'_>) -> Result<Option<String>, String> {
    if !instance.valid {
        return Err("COBOL state unusable; explicit reclamation required".into());
    }
    let def = instance
        .definitions
        .iter()
        .find(|d| d.native.contract == *args.export)
        .ok_or("COBOL full signature mismatch")?;
    if !instance.native.state_ref().valid()
        || instance
            .layout
            .decode(&instance.native.state_ref().bytes)
            .is_err()
    {
        instance.valid = false;
        return Err("COBOL state invalid before entry".into());
    }
    let _guard = instance
        .lease
        .core
        .enter(&def.module)
        .map_err(|e| e.to_string())?;
    let result = instance.native.invoke_registered(args);
    if !instance.native.state_ref().valid()
        || instance
            .layout
            .decode(&instance.native.state_ref().bytes)
            .is_err()
    {
        instance.valid = false;
        return Err("COBOL state invalid after entry; no rollback/reset".into());
    }
    result
}
#[repr(C)]
pub struct Host {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub call: unsafe extern "C" fn(*mut c_void, *mut u8, u32) -> u32,
}
struct Context<'a> {
    binder: &'a Binder<Instance>,
    owner: &'a Owner,
    job: &'a Job<Instance>,
    procedure: &'a Procedure<Instance>,
    frame: &'a FrameLayout,
}
pub fn with_host<R>(
    binder: &Binder<Instance>,
    owner: &Owner,
    job: &Job<Instance>,
    procedure: &Procedure<Instance>,
    frame: &FrameLayout,
    f: impl FnOnce(&Host) -> R,
) -> Result<R, Error> {
    if frame.export != procedure.registry.exports[procedure.export].contract {
        return Err(invalid("COBOL host/full export mismatch"));
    }
    let mut ctx = Context {
        binder,
        owner,
        job,
        procedure,
        frame,
    };
    let host = Host {
        abi_version: 1,
        context: (&mut ctx as *mut Context<'_>).cast(),
        call: callback,
    };
    Ok(f(&host))
}
unsafe extern "C" fn callback(context: *mut c_void, record: *mut u8, length: u32) -> u32 {
    if context.is_null() || !context.cast::<Context<'_>>().is_aligned() || record.is_null() {
        return c::Status::Argument as u32;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: borrowed live context and bounded writable record are required.
        let ctx = unsafe { &*context.cast::<Context<'_>>() };
        if length as usize != ctx.frame.len() {
            return c::Status::Argument as u32;
        }
        let run = || -> Result<(), u32> {
            let bytes = unsafe { slice::from_raw_parts(record, length as usize) }.to_vec();
            let mut values = ctx.frame.decode(&bytes).map_err(c::status)?;
            let input = ctx
                .frame
                .export
                .parameters
                .iter()
                .enumerate()
                .filter(|(_, p)| p.mode != Mode::CopyOut)
                .map(|(i, p)| {
                    let value = values
                        .get(&format!("P{i}"))
                        .ok_or(c::Status::Contract as u32)?;
                    p.scalar
                        .validate(value)
                        .map_err(|_| c::Status::Input as u32)?;
                    Ok(value.as_str())
                })
                .collect::<Result<Vec<_>, u32>>()?;
            let mut wire = vec![0; MAX_COPY_OUT];
            let n = ctx
                .binder
                .invoke(ctx.owner, ctx.job, ctx.procedure, &input, &mut wire)
                .map_err(c::status)?;
            let reply = ctx.procedure.decode_reply(&wire[..n]).map_err(c::status)?;
            for (id, v) in reply.values {
                values.insert(format!("P{id}"), v);
            }
            if let Some(v) = reply.result {
                values.insert("RESULT".into(), v);
            }
            let staged = ctx.frame.encode(&values).map_err(c::status)?;
            ctx.binder
                .manager
                .accept(ctx.owner, &ctx.job.handle, &ctx.procedure.binding, || {
                    // SAFETY: same live writable caller record; staged size exact.
                    unsafe { ptr::copy_nonoverlapping(staged.as_ptr(), record, staged.len()) };
                })
                .map_err(c::status)?;
            Ok(())
        };
        run().map_or_else(|code| code, |()| 0)
    }))
    .unwrap_or(c::Status::Internal as u32)
}
/// GnuCOBOL BY REFERENCE pointer-field/record/uint32 shim. No discovery/init.
/// # Safety
/// Host pointer-field, descriptor/context, length and writable record must be
/// valid, aligned/disjoint as applicable, and live inside with_host's scope.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_service_cobol_call_v1(
    host: *const *const Host,
    record: *mut u8,
    length: *const u32,
) -> u32 {
    if host.is_null() || !host.is_aligned() || length.is_null() || !length.is_aligned() {
        return c::Status::Argument as u32;
    }
    // SAFETY: valid borrowed BY REFERENCE pointer and length fields required.
    let host = unsafe { *host };
    if host.is_null() || !host.is_aligned() {
        return c::Status::Argument as u32;
    }
    let host = unsafe { &*host };
    if host.abi_version != 1 {
        return c::Status::Contract as u32;
    }
    unsafe { (host.call)(host.context, record, *length) }
}
#[cfg(test)]
#[path = "cobol/tests.rs"]
mod tests;
