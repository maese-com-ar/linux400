//! Explicit same-host C adapter for borrowed-imports-v1 own linked producers.
//! ABI2 never reinterprets an ABI1 entry/context. No dynamic or installed loader.
use super::*;
use crate::service::activation::binder::imports::{self, Context as GraphContext, Import, Profile};
const ABI: u32 = 2;
const REJECTED: u32 = 9;
pub type NativeEntry = unsafe extern "C" fn(*mut c_void, *const Call, *const Host) -> u32;
#[derive(Clone)]
pub struct Definition {
    pub contract: Export,
    pub entry: NativeEntry,
}
#[derive(Clone)]
pub struct ImportDefinition {
    pub alias: String,
    pub contract: Export,
}
#[repr(C)]
pub struct Host {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub work: unsafe extern "C" fn(*mut c_void, u64) -> u32,
    pub enter: unsafe extern "C" fn(*mut c_void) -> u32,
    pub leave: unsafe extern "C" fn(*mut c_void) -> u32,
    pub invoke: unsafe extern "C" fn(*mut c_void, *const u8, u32, *const Call) -> u32,
}
pub struct Provider<S> {
    state: S,
    definitions: Arc<[Definition]>,
    profile: Arc<Profile>,
}
impl<S> Provider<S> {
    pub(in crate::service::activation::binder) fn state_ref(&self) -> &S {
        &self.state
    }
    pub fn into_inner(self) -> S {
        self.state
    }
}
/// Register only own reviewed statically linked ABI2 procedures and their exact
/// generated export/import declarations. Pins are data, not binary provenance.
/// # Safety
/// Entries obey l400_service_borrowed_v1.h, understand S's compatible layout,
/// charge cooperative work/scopes, retain no pointers and never unwind. The host
/// asserts their source/header/payload association; arbitrary native code cannot
/// be made safe by signature/hash validation. No installed entry is enabled.
pub unsafe fn registry<S>(
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
    definitions: Vec<Definition>,
    declarations: Vec<ImportDefinition>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<Provider<S>>, Error> {
    descriptor.validate()?;
    profile.bytes()?;
    if descriptor.descriptor_version != 2
        || definitions.len() != descriptor.exports.len()
        || !definitions
            .iter()
            .zip(&descriptor.exports)
            .all(|(d, e)| d.contract == *e)
        || declarations.len() != profile.imports.len()
        || !declarations
            .iter()
            .zip(&profile.imports)
            .all(|(d, i)| d.alias == i.alias && d.contract == i.export)
    {
        return Err(invalid("C borrowed entry/import declaration mismatch"));
    }
    let entries = definitions
        .iter()
        .map(|d| imports::LinkedExport {
            contract: d.contract.clone(),
            entry: invoke_native::<S> as imports::Entry<Provider<S>>,
        })
        .collect();
    let definitions: Arc<[Definition]> = definitions.into();
    let profile = Arc::new(profile);
    let mut recipe = b"L400CBORROWED1\nABI2\n".to_vec();
    recipe.extend(payload);
    imports::registry(descriptor, (*profile).clone(), recipe, entries, move || {
        Ok(Provider {
            state: create()?,
            definitions: definitions.clone(),
            profile: profile.clone(),
        })
    })
}
fn invoke_native<S>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, Provider<S>>,
) -> Result<Option<String>, String> {
    invoke_with(provider, args, context)
}
pub(in crate::service::activation::binder) fn invoke_with<S, G>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, G>,
) -> Result<Option<String>, String> {
    invoke_observed(provider, args, context, &mut None)
}
/// Observe the actual own native return before encoding/status text. Used only
/// by a managed Rust/RPG image to make an Internal/unwind failure sticky and
/// retire its affected private instance; no ABI change or native interruption.
pub(in crate::service::activation::binder) fn invoke_observed<S, G>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, G>,
    native_status: &mut Option<u32>,
) -> Result<Option<String>, String> {
    *native_status = None;
    let entry = provider
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("C borrowed entry association")?
        .entry;
    let mut bridge = Bridge {
        context,
        profile: &provider.profile,
    };
    let host = Host {
        abi_version: ABI,
        context: (&mut bridge as *mut Bridge<'_, '_, '_, G>).cast(),
        work: work::<G>,
        enter: enter::<G>,
        leave: leave::<G>,
        invoke: invoke::<G>,
    };
    native_frame(args, ABI, |call| {
        // SAFETY: explicit unsafe registry associates own ABI2 entry, S and spans.
        let status = unsafe { entry((&mut provider.state as *mut S).cast(), call, &host) };
        *native_status = Some(status);
        status
    })
}
pub(in crate::service::activation::binder) struct Bridge<'a, 'b, 'g, S> {
    pub(in crate::service::activation::binder) context: &'a mut GraphContext<'b, 'g, S>,
    pub(in crate::service::activation::binder) profile: &'a Profile,
}
// Only our live stack pointer is valid; null/alignment checks are not arbitrary
// memory validation. No reference/context escapes a synchronous callback.
unsafe fn bridge<'a, 'b, 'g, S>(p: *mut c_void) -> Result<&'a mut Bridge<'a, 'b, 'g, S>, u32> {
    if p.is_null() || !p.cast::<Bridge<'a, 'b, 'g, S>>().is_aligned() {
        return Err(Status::Argument as u32);
    }
    // SAFETY: native registration contract guarantees this live exclusive bridge.
    Ok(unsafe { &mut *p.cast::<Bridge<'a, 'b, 'g, S>>() })
}
pub(in crate::service::activation::binder) unsafe extern "C" fn work<S>(
    p: *mut c_void,
    units: u64,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: host callback is used only during the enclosing own native entry.
        let b = match unsafe { bridge::<S>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.work(units).map_or(REJECTED, |_| 0)
    }))
    .unwrap_or(Status::Internal as u32)
}
pub(in crate::service::activation::binder) unsafe extern "C" fn enter<S>(p: *mut c_void) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: live exclusive host callback context, not retained/forged.
        let b = match unsafe { bridge::<S>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.enter_local().map_or(REJECTED, |_| 0)
    }))
    .unwrap_or(Status::Internal as u32)
}
pub(in crate::service::activation::binder) unsafe extern "C" fn leave<S>(p: *mut c_void) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: live exclusive host callback context, not retained/forged.
        let b = match unsafe { bridge::<S>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.leave_local();
        if b.context.is_rejected() { REJECTED } else { 0 }
    }))
    .unwrap_or(Status::Internal as u32)
}
unsafe extern "C" fn invoke<S>(
    p: *mut c_void,
    alias: *const u8,
    length: u32,
    call: *const Call,
) -> u32 {
    // SAFETY: preserves the unchanged ABI2 callback contract.
    unsafe { invoke_version::<S, ABI>(p, alias, length, call) }
}
pub(in crate::service::activation::binder) unsafe extern "C" fn invoke_version<
    S,
    const VERSION: u32,
>(
    p: *mut c_void,
    alias: *const u8,
    length: u32,
    call: *const Call,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: live exclusive host context required by producer contract.
        let b = match unsafe { bridge::<S>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        if alias.is_null() || length == 0 || length > 32 {
            return Status::Argument as u32;
        }
        // SAFETY: own C caller supplies readable length bytes, bounded32.
        let alias =
            match std::str::from_utf8(unsafe { slice::from_raw_parts(alias, length as usize) }) {
                Ok(s) => s.to_owned(),
                Err(_) => return Status::Contract as u32,
            };
        let Some(import) = b.profile.imports.iter().find(|i| i.alias == alias) else {
            let _ = b.context.invoke_checked(&alias, &[], |_| {});
            return REJECTED;
        };
        // SAFETY: same owned/disjoint spans; explicit ABI version and exact signature checked.
        let (values, caller) = match unsafe { prepare_call(call, &import.export, VERSION) } {
            Ok(v) => v,
            Err(s) => return s,
        };
        let inputs = values.iter().map(String::as_str).collect::<Vec<_>>();
        let mut result = Status::Internal as u32;
        let outcome = b.context.invoke_checked(&alias, &inputs, |reply| {
            result = match stage(caller, reply) {
                Err(s) => s,
                Ok(copy) => {
                    // SAFETY: caller's live writable spans; stage validates all
                    // capacities/ranges before this infallible guarded acceptance.
                    unsafe { copy_prepared(copy) };
                    0
                }
            };
        });
        match outcome {
            Ok(()) => result,
            Err(e) => {
                if b.context.is_rejected() {
                    REJECTED
                } else {
                    status(e)
                }
            }
        }
    }))
    .unwrap_or(Status::Internal as u32)
}
fn header(
    export: &Export,
    prefix: &str,
    alias: Option<&str>,
    cobol: bool,
) -> Result<String, Error> {
    header_version(export, prefix, alias, cobol, 2)
}
fn header_version(
    export: &Export,
    prefix: &str,
    alias: Option<&str>,
    cobol: bool,
    version: u32,
) -> Result<String, Error> {
    export.validate()?;
    if export.context
        != (if version == 3 {
            imports::resources::CONTEXT
        } else {
            imports::CONTEXT
        })
        || (version == 3 && !cobol)
        || (version != 2 && version != 3)
    {
        return Err(invalid("C borrowed header requires borrowed-imports-v1"));
    }
    l400_format_bindings::validate_c_prefix(prefix)
        .map_err(|_| invalid("Invalid C binding prefix"))?;
    let signature = export.signature()?;
    let literal = serde_json::to_string(&signature).map_err(|_| invalid("C signature encoding"))?;
    let upper = prefix.to_ascii_uppercase();
    let hash = crate::spool::digest(
        if cobol {
            format!("{signature}\n{alias:?}\nCOBOL-ENTRY-HOST{version}")
        } else {
            format!("{signature}\n{alias:?}")
        }
        .as_bytes(),
    );
    let key = &hash[..16];
    let inputs = export
        .parameters
        .iter()
        .filter(|p| p.mode != Mode::CopyOut)
        .count();
    let outputs = export
        .parameters
        .iter()
        .filter(|p| p.mode != Mode::Value)
        .count();
    let has = u8::from(export.result.is_some());
    let symbol = &export.native_symbol;
    let (extra_header, entry_host) = if cobol && version == 3 {
        (
            "#include \"l400_service_cobol_resources_v1.h\"\n",
            "l400_service_cobol_resources_host_v1",
        )
    } else if cobol {
        (
            "#include \"l400_service_cobol_borrowed_v1.h\"\n",
            "l400_service_cobol_borrowed_host_v1",
        )
    } else {
        ("", "l400_service_borrowed_host_v1")
    };
    let invoke = if cobol {
        String::new()
    } else {
        format!(
            r#"static inline uint32_t {prefix}_invoke(const l400_service_borrowed_host_v1 *h,const uint8_t *alias,uint32_t alias_length,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {{
 l400_service_call_v1 c;uint32_t rc,closed;
 if(h==NULL || h->abi_version!=L400_SERVICE_BORROWED_ABI || h->invoke==NULL || h->enter==NULL || h->leave==NULL) return L400_SERVICE_ARGUMENT;
 c.abi_version=L400_SERVICE_BORROWED_ABI;c.signature={prefix}_signature;c.signature_length=(uint32_t)sizeof({prefix}_signature)-1u;c.inputs=in;c.input_count={upper}_INPUT_COUNT;c.outputs=out;c.output_count={upper}_OUTPUT_COUNT;c.result=result;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->invoke(h->context,alias,alias_length,&c);closed=h->leave(h->context);
 return rc!=0 ? rc : closed;
}}
"#
        )
    };
    let mut text = format!(
        r#"/* Generated own borrowed service binding: C ABI2, not IBM ABI. */
#ifndef L400_SERVICE_BORROWED_{upper}_{key}_H
#define L400_SERVICE_BORROWED_{upper}_{key}_H
#ifdef {upper}_BORROWED_BINDING_DEFINED
#error "Prefix reused for a different borrowed export/import"
#endif
#define {upper}_BORROWED_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_borrowed_v1.h"
{extra_header}static const uint8_t {prefix}_signature[] = {literal};
enum {{ {upper}_INPUT_COUNT={inputs}, {upper}_OUTPUT_COUNT={outputs}, {upper}_HAS_RESULT={has} }};
static inline int {prefix}_matches(const l400_service_call_v1 *c) {{
 return c!=NULL && c->abi_version==L400_SERVICE_BORROWED_ABI && c->signature!=NULL && c->signature_length==sizeof({prefix}_signature)-1u && c->input_count=={upper}_INPUT_COUNT && c->output_count=={upper}_OUTPUT_COUNT && memcmp(c->signature,{prefix}_signature,sizeof({prefix}_signature)-1u)==0;
}}
{invoke}#ifdef __cplusplus
extern "C" {{
#endif
uint32_t {symbol}(void *,const l400_service_call_v1 *,const {entry_host} *);
#ifdef __cplusplus
}}
#endif
"#
    );
    if version == 3 {
        text = text
            .replace("l400_service_borrowed_v1.h", "l400_service_resources_v1.h")
            .replace("L400_SERVICE_BORROWED_ABI", "L400_SERVICE_RESOURCES_ABI")
            .replace("C ABI2", "C ABI3");
    }
    if let Some(alias) = alias {
        let alias = serde_json::to_string(alias).map_err(|_| invalid("C import alias encoding"))?;
        text.push_str(&format!(r#"static inline uint32_t {prefix}_import(const l400_service_borrowed_host_v1 *h,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {{
 static const uint8_t alias[]={alias};
 return {prefix}_invoke(h,alias,(uint32_t)sizeof(alias)-1u,in,out,result);
}}
"#));
    }
    text.push_str("#endif\n");
    Ok(text)
}
impl Export {
    pub fn c_borrowed_header(&self, prefix: &str) -> Result<String, Error> {
        header(self, prefix, None, false)
    }
}
impl Import {
    pub fn c_borrowed_header(&self, prefix: &str) -> Result<String, Error> {
        Profile {
            profile_version: 1,
            context: imports::CONTEXT.into(),
            imports: vec![self.clone()],
        }
        .bytes()?;
        header(&self.export, prefix, Some(&self.alias), false)
    }
}
#[cfg(test)]
mod tests;

pub(in crate::service::activation::binder) fn cobol_header(
    export: &Export,
    prefix: &str,
) -> Result<String, Error> {
    header(export, prefix, None, true)
}

pub(in crate::service::activation::binder) fn cobol_resources_header(
    export: &Export,
    prefix: &str,
) -> Result<String, Error> {
    header_version(export, prefix, None, true, 3)
}
