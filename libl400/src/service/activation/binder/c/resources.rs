//! Own statically linked C ABI3 orchestration via pinned typed resource imports.
//! No raw SQL/DDS FFI, ABI2 reinterpretation, installed host or arbitrary loader.
use super::*;
use crate::service::activation::binder::imports::{self, resources as resource};
const ABI: u32 = 3;
pub type NativeEntry = unsafe extern "C" fn(*mut c_void, *const Call, *const Host) -> u32;
#[repr(C)]
pub struct Host {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub work: unsafe extern "C" fn(*mut c_void, u64) -> u32,
    pub enter: unsafe extern "C" fn(*mut c_void) -> u32,
    pub leave: unsafe extern "C" fn(*mut c_void) -> u32,
    pub invoke: unsafe extern "C" fn(*mut c_void, *const u8, u32, *const Call) -> u32,
}
#[derive(Clone)]
pub struct Definition {
    pub contract: Export,
    pub entry: NativeEntry,
}
pub struct Provider<S> {
    state: S,
    definitions: Arc<[Definition]>,
    profile: Arc<imports::Profile>,
}
impl<S> Provider<S> {
    /// Common state carrier for an explicitly registered own Rust resource node.
    /// This does not register code or authorize/native-load anything. Rust entries
    /// are registered through resource::registry with their exact own payload.
    pub fn host_state(state: S) -> Self {
        Self {
            state,
            definitions: Arc::from([]),
            profile: Arc::new(resource::profile(vec![])),
        }
    }
    pub fn state_mut(&mut self) -> &mut S {
        &mut self.state
    }
    pub fn into_inner(self) -> S {
        self.state
    }
    pub(in crate::service::activation::binder) fn state_ref(&self) -> &S {
        &self.state
    }
    /// Internal carrier; the image loader already validated/approved these exact
    /// own ABI3 entries, full contracts and state layout before constructing it.
    pub(in crate::service::activation::binder) fn registered(
        state: S,
        definitions: Arc<[Definition]>,
        profile: Arc<imports::Profile>,
    ) -> Self {
        Self {
            state,
            definitions,
            profile,
        }
    }
}
/// Associate own reviewed, already linked C ABI3 entries with their exact inputs.
/// # Safety
/// Entries follow l400_service_resources_v1.h, understand their S layout (or keep
/// S opaque), charge cooperative work/scopes, retain no pointers and never unwind.
/// This asserts own source/header/payload provenance, not safety of arbitrary C.
pub unsafe fn registry<S>(
    descriptor: Descriptor,
    profile: imports::Profile,
    requirements: resource::Requirements,
    payload: Vec<u8>,
    definitions: Vec<Definition>,
    declarations: Vec<borrowed::ImportDefinition>,
    create: impl Fn() -> Result<S, String> + Send + Sync + 'static,
) -> Result<Registry<Provider<S>>, Error> {
    descriptor.validate()?;
    profile.bytes()?;
    requirements.validate()?;
    if descriptor.descriptor_version != 3
        || profile.profile_version != 2
        || profile.context != resource::CONTEXT
        || definitions.len() != descriptor.exports.len()
        || !definitions
            .iter()
            .zip(&descriptor.exports)
            .all(|(a, b)| a.contract == *b)
        || declarations.len() != profile.imports.len()
        || !declarations
            .iter()
            .zip(&profile.imports)
            .all(|(a, b)| a.alias == b.alias && a.contract == b.export)
    {
        return Err(invalid("C ABI3 resource entry/import declaration mismatch"));
    }
    let exports = definitions
        .iter()
        .map(|d| resource::LinkedExport {
            contract: d.contract.clone(),
            entry: invoke_native::<S> as resource::Entry<Provider<S>>,
        })
        .collect();
    let definitions: Arc<[Definition]> = definitions.into();
    let profile = Arc::new(profile);
    let mut recipe = b"L400CRESOURCES1\nABI3\n".to_vec();
    recipe.extend(payload);
    resource::registry(
        descriptor,
        (*profile).clone(),
        requirements,
        recipe,
        exports,
        move || {
            Ok(Provider {
                state: create()?,
                definitions: definitions.clone(),
                profile: profile.clone(),
            })
        },
    )
}
fn invoke_native<S>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut resource::Context<'_, '_, Provider<S>>,
) -> Result<Option<String>, String> {
    invoke_with(provider, args, context)
}
pub(in crate::service::activation::binder) fn invoke_with<S, G>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut resource::Context<'_, '_, G>,
) -> Result<Option<String>, String> {
    invoke_observed(provider, args, context, &mut None)
}
pub(in crate::service::activation::binder) fn invoke_observed<S, G>(
    provider: &mut Provider<S>,
    args: &mut Arguments<'_>,
    context: &mut resource::Context<'_, '_, G>,
    native_status: &mut Option<u32>,
) -> Result<Option<String>, String> {
    *native_status = None;
    let entry = provider
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("C resource entry association")?
        .entry;
    let mut bridge = borrowed::Bridge {
        context: &mut context.inner,
        profile: &provider.profile,
    };
    let host = Host {
        abi_version: ABI,
        context: (&mut bridge as *mut borrowed::Bridge<'_, '_, '_, G>).cast(),
        work: borrowed::work::<G>,
        enter: borrowed::enter::<G>,
        leave: borrowed::leave::<G>,
        invoke: borrowed::invoke_version::<G, ABI>,
    };
    native_frame(args, ABI, |call| {
        // SAFETY: explicit unsafe registry reviewed own entry, state and spans.
        let status = unsafe { entry((&mut provider.state as *mut S).cast(), call, &host) };
        *native_status = Some(status);
        status
    })
}
fn header(export: &Export, prefix: &str, alias: Option<&str>) -> Result<String, Error> {
    export.validate()?;
    if export.context != resource::CONTEXT {
        return Err(invalid("C resources header requires borrowed-resources-v1"));
    }
    l400_format_bindings::validate_c_prefix(prefix)
        .map_err(|_| invalid("Invalid C resource prefix"))?;
    let signature = export.signature()?;
    let literal =
        serde_json::to_string(&signature).map_err(|_| invalid("C resource signature encoding"))?;
    let upper = prefix.to_ascii_uppercase();
    let hash = crate::spool::digest(format!("ABI3\n{signature}\n{alias:?}").as_bytes());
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
    let mut text = format!(
        r#"/* Generated own resource binding: C ABI3, not IBM/ILE ABI. */
#ifndef L400_SERVICE_RESOURCES_{upper}_{key}_H
#define L400_SERVICE_RESOURCES_{upper}_{key}_H
#ifdef {upper}_RESOURCES_BINDING_DEFINED
#error "Prefix reused for a different resource export/import"
#endif
#define {upper}_RESOURCES_BINDING_DEFINED 1
#include <string.h>
#include "l400_service_resources_v1.h"
static const uint8_t {prefix}_signature[]={literal};
enum {{ {upper}_INPUT_COUNT={inputs}, {upper}_OUTPUT_COUNT={outputs}, {upper}_HAS_RESULT={has} }};
static inline int {prefix}_matches(const l400_service_call_v1 *c) {{
 return c!=NULL && c->abi_version==L400_SERVICE_RESOURCES_ABI && c->signature!=NULL && c->signature_length==sizeof({prefix}_signature)-1u && c->input_count=={upper}_INPUT_COUNT && c->output_count=={upper}_OUTPUT_COUNT && memcmp(c->signature,{prefix}_signature,sizeof({prefix}_signature)-1u)==0;
}}
static inline uint32_t {prefix}_invoke(const l400_service_resources_host_v1 *h,const uint8_t *alias,uint32_t alias_length,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {{
 l400_service_call_v1 c;uint32_t rc,closed;
 if(h==NULL || h->abi_version!=L400_SERVICE_RESOURCES_ABI || h->invoke==NULL || h->enter==NULL || h->leave==NULL) return L400_SERVICE_ARGUMENT;
 c.abi_version=L400_SERVICE_RESOURCES_ABI;c.signature={prefix}_signature;c.signature_length=(uint32_t)sizeof({prefix}_signature)-1u;c.inputs=in;c.input_count={upper}_INPUT_COUNT;c.outputs=out;c.output_count={upper}_OUTPUT_COUNT;c.result=result;
 rc=h->enter(h->context);if(rc!=0)return rc;
 rc=h->invoke(h->context,alias,alias_length,&c);closed=h->leave(h->context);
 return rc!=0?rc:closed;
}}
#ifdef __cplusplus
extern "C" {{
#endif
uint32_t {symbol}(void *,const l400_service_call_v1 *,const l400_service_resources_host_v1 *);
#ifdef __cplusplus
}}
#endif
"#
    );
    if let Some(alias) = alias {
        let a = serde_json::to_string(alias).map_err(|_| invalid("C resource alias encoding"))?;
        text.push_str(&format!(r#"static inline uint32_t {prefix}_import(const l400_service_resources_host_v1 *h,const l400_service_input_v1 *in,l400_service_output_v1 *out,l400_service_output_v1 *result) {{
 static const uint8_t alias[]={a};return {prefix}_invoke(h,alias,(uint32_t)sizeof(alias)-1u,in,out,result);
}}
"#));
    }
    text.push_str("#endif\n");
    Ok(text)
}
impl Export {
    pub fn c_resources_header(&self, prefix: &str) -> Result<String, Error> {
        header(self, prefix, None)
    }
}
impl imports::Import {
    pub fn c_resources_header(&self, prefix: &str) -> Result<String, Error> {
        resource::profile(vec![self.clone()]).bytes()?;
        header(&self.export, prefix, Some(&self.alias))
    }
}
#[cfg(test)]
mod tests;
