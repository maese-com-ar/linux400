//! Same-host C ABI1 producer and borrowed consumer adapters for the static binder.
//! No native loader, authentication, context discovery or installed CALL path.
pub mod borrowed;
pub mod resources;
use super::*;
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Input {
    pub formal: u32,
    pub data: *const u8,
    pub length: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Output {
    pub formal: u32,
    pub data: *mut u8,
    pub capacity: u32,
    pub length: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Call {
    pub abi_version: u32,
    pub signature: *const u8,
    pub signature_length: u32,
    pub inputs: *const Input,
    pub input_count: u32,
    pub outputs: *mut Output,
    pub output_count: u32,
    pub result: *mut Output,
}
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Argument = 1,
    Contract = 2,
    Input = 3,
    Capacity = 4,
    Provider = 5,
    Denied = 6,
    State = 7,
    Internal = 8,
}
pub(super) fn status(error: Error) -> u32 {
    (match error {
        Error::Denied | Error::OwnerChanged => Status::Denied,
        Error::Capacity => Status::Capacity,
        Error::Provider(_) => Status::Provider,
        Error::Invalid(_) => Status::Contract,
        Error::Io(_) => Status::Internal,
        _ => Status::State,
    }) as u32
}
pub type NativeEntry = unsafe extern "C" fn(*mut c_void, *const Call) -> u32;
#[derive(Clone)]
pub struct Definition {
    pub contract: Export,
    pub entry: NativeEntry,
}
/// Private state remains owned by E2; native callbacks borrow it only per entry.
pub struct Provider<S> {
    state: S,
    definitions: Arc<[Definition]>,
}
impl<S> Provider<S> {
    pub fn into_inner(self) -> S {
        self.state
    }
    pub(super) fn registered(state: S, definitions: Arc<[Definition]>) -> Self {
        Self { state, definitions }
    }
    pub(super) fn state_ref(&self) -> &S {
        &self.state
    }
    pub(super) fn invoke_registered(
        &mut self,
        args: &mut Arguments<'_>,
    ) -> Result<Option<String>, String> {
        invoke_native(self, args)
    }
}
/// Register already linked C procedures. Payload/descriptor remain trusted build
/// assertions, with exact bytes checked by the existing static binder.
///
/// # Safety
/// Every native entry must obey l400_service_v1.h, understand S's C-compatible
/// layout, stay within supplied spans, retain no state/data pointers and never
/// unwind. S may move between calls. No arbitrary catalog byte execution occurs.
pub unsafe fn registry<S>(
    descriptor: Descriptor,
    payload: Vec<u8>,
    definitions: Vec<Definition>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<Provider<S>>, Error> {
    descriptor.validate()?;
    if definitions.len() != descriptor.exports.len()
        || !definitions
            .iter()
            .zip(&descriptor.exports)
            .all(|(d, e)| d.contract == *e)
    {
        return Err(invalid("C entry table/signature mismatch"));
    }
    let definitions: Arc<[Definition]> = definitions.into();
    let exports = descriptor
        .exports
        .iter()
        .map(|e| LinkedExport {
            contract: e.clone(),
            entry: invoke_native::<S> as Entry<Provider<S>>,
        })
        .collect();
    Registry::new(descriptor, payload, exports, move || {
        Ok(Provider {
            state: create()?,
            definitions: definitions.clone(),
        })
    })
}
fn output(formal: u32, bytes: &mut [u8]) -> Output {
    Output {
        formal,
        data: bytes.as_mut_ptr(),
        capacity: bytes.len() as u32,
        length: 0,
    }
}
fn native_text(out: &Output, formal: u32, bytes: &[u8]) -> Result<String, String> {
    if out.formal != formal
        || out.data != bytes.as_ptr().cast_mut()
        || out.capacity as usize != bytes.len()
        || out.length as usize > bytes.len()
    {
        return Err("C provider changed descriptor or exceeded span".into());
    }
    std::str::from_utf8(&bytes[..out.length as usize])
        .map(str::to_string)
        .map_err(|_| "C provider returned non-ASCII/UTF8".into())
}
fn invoke_native<S>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
) -> Result<Option<String>, String> {
    let definition = provider
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("C provider association/signature mismatch")?;
    native_frame(args, 1, |call| {
        // SAFETY: registry contract covers this entry/S and borrowed spans.
        unsafe { (definition.entry)((&mut provider.state as *mut S).cast(), call) }
    })
}
pub(in crate::service::activation::binder) fn native_frame(
    args: &mut Arguments<'_>,
    abi_version: u32,
    invoke: impl FnOnce(&Call) -> u32,
) -> Result<Option<String>, String> {
    let signature = args.export.signature().map_err(|e| e.to_string())?;
    let inputs = args
        .values
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            v.as_ref().map(|s| Input {
                formal: i as u32,
                data: s.as_ptr(),
                length: s.len() as u32,
            })
        })
        .collect::<Vec<_>>();
    let formal = args
        .export
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mode != Mode::Value)
        .map(|(i, p)| {
            Ok((
                i as u32,
                vec![165; p.scalar.maximum().map_err(|e| e.to_string())?],
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut buffers = formal;
    let mut outputs = buffers
        .iter_mut()
        .map(|(i, b)| output(*i, b))
        .collect::<Vec<_>>();
    let mut result_buffer = match &args.export.result {
        Some(t) => Some(vec![165; t.maximum().map_err(|e| e.to_string())?]),
        None => None,
    };
    let mut result = result_buffer.as_mut().map(|b| output(u32::MAX, b));
    let call = Call {
        abi_version,
        signature: signature.as_ptr(),
        signature_length: signature.len() as u32,
        inputs: inputs.as_ptr(),
        input_count: inputs.len() as u32,
        outputs: outputs.as_mut_ptr(),
        output_count: outputs.len() as u32,
        result: result.as_mut().map_or(ptr::null_mut(), |r| r),
    };
    let rc = invoke(&call);
    if rc != 0 {
        return Err(format!("C provider status {rc}"));
    }
    let mut staged = Vec::new();
    for ((formal, bytes), out) in buffers.iter().zip(&outputs) {
        staged.push((*formal, native_text(out, *formal, bytes)?));
    }
    let returned = match (&result, &result_buffer) {
        (Some(r), Some(b)) => Some(native_text(r, u32::MAX, b)?),
        _ => None,
    };
    // Validate every value before modifying even the adapter's owned arguments.
    for (i, v) in &staged {
        args.export.parameters[*i as usize]
            .scalar
            .validate(v)
            .map_err(|e| e.to_string())?;
    }
    match (&args.export.result, &returned) {
        (Some(t), Some(v)) => t.validate(v).map_err(|e| e.to_string())?,
        (None, None) => {}
        _ => return Err("C return presence".into()),
    }
    for (i, v) in staged {
        args.set(i as usize, v)?;
    }
    Ok(returned)
}
pub type HostInvoke = unsafe extern "C" fn(*mut c_void, *const Call) -> u32;
#[repr(C)]
pub struct Host {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub invoke: HostInvoke,
}
struct Context<'a, S> {
    binder: &'a Binder<S>,
    owner: &'a Owner,
    job: &'a Job<S>,
    procedure: &'a Procedure<S>,
}
/// Borrow a host capability only inside f. The raw C callback requires that this
/// context and all caller spans remain valid; it is not serializable credentials.
pub fn with_host<S, R>(
    binder: &Binder<S>,
    owner: &Owner,
    job: &Job<S>,
    procedure: &Procedure<S>,
    f: impl FnOnce(&Host) -> R,
) -> R {
    let mut context = Context {
        binder,
        owner,
        job,
        procedure,
    };
    let host = Host {
        abi_version: 1,
        context: (&mut context as *mut Context<'_, S>).cast(),
        invoke: callback::<S>,
    };
    f(&host)
}
unsafe extern "C" fn callback<S>(context: *mut c_void, call: *const Call) -> u32 {
    if context.is_null() || !context.cast::<Context<'_, S>>().is_aligned() {
        return Status::Argument as u32;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: with_host's live borrowed context is required by the C contract.
        let context = unsafe { &*context.cast::<Context<'_, S>>() };
        // SAFETY: the C caller supplies owned valid descriptor/data spans.
        unsafe { invoke_host(context, call) }
    }))
    .unwrap_or(Status::Internal as u32)
}
unsafe fn descriptors<T: Copy>(data: *const T, count: u32) -> Result<Vec<T>, u32> {
    if count > 16 || (count > 0 && (data.is_null() || !data.is_aligned())) {
        return Err(Status::Argument as u32);
    }
    if count == 0 {
        return Ok(vec![]);
    }
    // SAFETY: caller owns count aligned readable descriptor entries, bounded16.
    Ok(unsafe { slice::from_raw_parts(data, count as usize) }.to_vec())
}
fn valid_output(out: &Output, formal: u32) -> bool {
    out.formal == formal
        && out.capacity <= MAX_COPY_OUT as u32
        && (out.capacity == 0 || !out.data.is_null())
}
struct Caller {
    outputs: Vec<Output>,
    result: Option<Output>,
    output_descriptors: *mut Output,
    result_descriptor: *mut Output,
}
unsafe fn caller(call: &Call, export: &Export) -> Result<Caller, u32> {
    // SAFETY: aligned caller-owned descriptor spans are required by the contract.
    let outputs = unsafe { descriptors(call.outputs, call.output_count) }?;
    let expected = export
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mode != Mode::Value)
        .collect::<Vec<_>>();
    if outputs.len() != expected.len()
        || !outputs
            .iter()
            .zip(expected)
            .all(|(o, (i, _))| valid_output(o, i as u32))
    {
        return Err(Status::Argument as u32);
    }
    let result = if export.result.is_some() {
        if call.result.is_null() || !call.result.is_aligned() {
            return Err(Status::Argument as u32);
        }
        // SAFETY: caller owns the aligned result descriptor, disjoint from arrays.
        let out = unsafe { *call.result };
        if !valid_output(&out, u32::MAX) {
            return Err(Status::Argument as u32);
        }
        Some(out)
    } else {
        if !call.result.is_null() {
            return Err(Status::Argument as u32);
        }
        None
    };
    Ok(Caller {
        outputs,
        result,
        output_descriptors: call.outputs,
        result_descriptor: call.result,
    })
}
struct PreparedCopy {
    out: Output,
    bytes: Vec<u8>,
    descriptor: *mut Output,
}
fn stage(caller: Caller, reply: Reply) -> Result<Vec<PreparedCopy>, u32> {
    let mut copy = caller
        .outputs
        .into_iter()
        .zip(reply.values)
        .enumerate()
        .map(|(i, (out, (_, v)))| PreparedCopy {
            out,
            bytes: v.into_bytes(),
            descriptor: caller.output_descriptors.wrapping_add(i),
        })
        .collect::<Vec<_>>();
    if let (Some(out), Some(value)) = (caller.result, reply.result) {
        copy.push(PreparedCopy {
            out,
            bytes: value.into_bytes(),
            descriptor: caller.result_descriptor,
        });
    }
    let mut ranges = Vec::new();
    for c in &copy {
        if c.bytes.len() > c.out.capacity as usize {
            return Err(Status::Capacity as u32);
        }
        let start = c.out.data as usize;
        let end = start
            .checked_add(c.bytes.len())
            .ok_or(Status::Argument as u32)?;
        if ranges.iter().any(|&(a, b)| start < b && a < end) {
            return Err(Status::Argument as u32);
        }
        ranges.push((start, end));
    }
    Ok(copy)
}
unsafe fn copy_prepared(copy: Vec<PreparedCopy>) {
    for c in copy {
        // SAFETY: caller owns valid writable spans; all written ranges
        // are disjoint and every length/capacity validated above.
        unsafe {
            ptr::copy_nonoverlapping(c.bytes.as_ptr(), c.out.data, c.bytes.len());
            (*c.descriptor).length = c.bytes.len() as u32;
        }
    }
}
unsafe fn complete<S>(context: &Context<'_, S>, caller: Caller, reply: Reply) -> u32 {
    let staged = stage(caller, reply);
    // Decoding/capacity/range checks occur before this additional A3 boundary.
    context
        .binder
        .manager
        .accept(
            context.owner,
            &context.job.handle,
            &context.procedure.binding,
            || {
                match staged {
                    Err(status) => status,
                    Ok(copy) => {
                        // SAFETY: caller spans and staged disjoint copies were validated.
                        unsafe { copy_prepared(copy) };
                        0
                    }
                }
            },
        )
        .unwrap_or_else(status)
}
unsafe fn prepare_call(
    call: *const Call,
    export: &Export,
    abi_version: u32,
) -> Result<(Vec<String>, Caller), u32> {
    if call.is_null() || !call.is_aligned() {
        return Err(Status::Argument as u32);
    }
    // SAFETY: valid aligned readable call required, disjoint from all spans.
    let call = unsafe { *call };
    if call.abi_version != abi_version
        || call.signature.is_null()
        || call.signature_length > MAX_HEADER as u32
    {
        return Err(Status::Contract as u32);
    }
    // SAFETY: readable signature_length bytes required by caller contract.
    let signature =
        unsafe { slice::from_raw_parts(call.signature, call.signature_length as usize) };
    if signature != export.signature().map_err(status)?.as_bytes() {
        return Err(Status::Contract as u32);
    }
    // SAFETY: descriptor/data spans are valid and owned by the C caller.
    let incoming = unsafe { descriptors(call.inputs, call.input_count) }?;
    let expected = export
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mode != Mode::CopyOut)
        .collect::<Vec<_>>();
    if incoming.len() != expected.len() {
        return Err(Status::Argument as u32);
    }
    let mut values = Vec::new();
    for (input, (formal, p)) in incoming.iter().zip(expected) {
        if input.formal != formal as u32
            || input.length as usize > p.scalar.maximum().map_err(status)?
            || (input.length > 0 && input.data.is_null())
        {
            return Err(Status::Argument as u32);
        }
        let bytes = if input.length == 0 {
            &[][..]
        } else {
            // SAFETY: input.length readable bytes, bounded by scalar maximum.
            unsafe { slice::from_raw_parts(input.data, input.length as usize) }
        };
        let value = std::str::from_utf8(bytes).map_err(|_| Status::Input as u32)?;
        p.scalar.validate(value).map_err(|_| Status::Input as u32)?;
        values.push(value.to_string());
    }
    // SAFETY: caller-owned output descriptors, no output bytes read or written.
    let caller = unsafe { caller(&call, export) }?;
    Ok((values, caller))
}
unsafe fn invoke_host<S>(context: &Context<'_, S>, call: *const Call) -> u32 {
    let run = || -> Result<u32, u32> {
        let export = &context.procedure.registry.exports[context.procedure.export].contract;
        // SAFETY: caller-owned aligned bounded spans remain live for this call.
        let (values, caller) = unsafe { prepare_call(call, export, 1) }?;
        let input = values.iter().map(String::as_str).collect::<Vec<_>>();
        let mut wire = vec![0; MAX_COPY_OUT];
        let n = context
            .binder
            .invoke(
                context.owner,
                context.job,
                context.procedure,
                &input,
                &mut wire,
            )
            .map_err(status)?;
        let reply = context.procedure.decode_reply(&wire[..n]).map_err(status)?;
        // SAFETY: saved caller descriptors/spans remain live through acceptance.
        Ok(unsafe { complete(context, caller, reply) })
    };
    run().unwrap_or_else(|s| s)
}
impl Export {
    pub fn c_header(&self, prefix: &str) -> Result<String, Error> {
        self.validate()?;
        if self.context != "none" {
            return Err(invalid("Legacy C header requires context:none"));
        }
        l400_format_bindings::validate_c_prefix(prefix)
            .map_err(|_| invalid("Invalid C binding prefix"))?;
        let signature = self.signature()?;
        let literal =
            serde_json::to_string(&signature).map_err(|_| invalid("C signature encoding"))?;
        let upper = prefix.to_ascii_uppercase();
        let hash = crate::spool::digest(signature.as_bytes());
        let key = &hash[..16];
        let inputs = self
            .parameters
            .iter()
            .filter(|p| p.mode != Mode::CopyOut)
            .count();
        let outputs = self
            .parameters
            .iter()
            .filter(|p| p.mode != Mode::Value)
            .count();
        Ok(format!(
            "/* Generated formal service binding; same-host C ABI1, not IBM ABI. */\n#ifndef L400_SERVICE_{upper}_{key}_H\n#define L400_SERVICE_{upper}_{key}_H\n#ifdef {upper}_SERVICE_BINDING_DEFINED\n#error \"Prefix reused for a different service export\"\n#endif\n#define {upper}_SERVICE_BINDING_DEFINED 1\n#include <string.h>\n#include \"l400_service_v1.h\"\nstatic const uint8_t {prefix}_signature[] = {literal};\nenum {{ {upper}_INPUT_COUNT={inputs}, {upper}_OUTPUT_COUNT={outputs}, {upper}_HAS_RESULT={} }};\nstatic inline int {prefix}_matches(const l400_service_call_v1 *c) {{\n    return c != NULL && c->abi_version == 1 && c->signature != NULL && c->signature_length == sizeof({prefix}_signature)-1u && c->input_count == {upper}_INPUT_COUNT && c->output_count == {upper}_OUTPUT_COUNT && memcmp(c->signature,{prefix}_signature,sizeof({prefix}_signature)-1u)==0;\n}}\nstatic inline uint32_t {prefix}_invoke(const l400_service_host_v1 *h, const l400_service_input_v1 *in, l400_service_output_v1 *out, l400_service_output_v1 *result) {{\n    l400_service_call_v1 c;\n    if (h==NULL || h->abi_version!=1 || h->invoke==NULL) return L400_SERVICE_ARGUMENT;\n    c.abi_version=1; c.signature={prefix}_signature; c.signature_length=(uint32_t)sizeof({prefix}_signature)-1u; c.inputs=in; c.input_count={upper}_INPUT_COUNT; c.outputs=out; c.output_count={upper}_OUTPUT_COUNT; c.result=result;\n    return h->invoke(h->context,&c);\n}}\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\nuint32_t {}(void *state, const l400_service_call_v1 *call);\n#ifdef __cplusplus\n}}\n#endif\n#endif\n",
            u8::from(self.result.is_some()),
            self.native_symbol
        ))
    }
}
#[cfg(test)]
#[path = "c/tests.rs"]
mod tests;
