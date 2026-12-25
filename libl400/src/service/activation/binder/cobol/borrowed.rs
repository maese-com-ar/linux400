//! Linked GnuCOBOL producers with explicit borrowed graph/control/frame host.
//! Native state and runtime leases stay private per job/version; no loader.
use super::*;
use crate::service::activation::binder::imports::{self, Context as GraphContext, Import, Profile};
use l400_format_bindings::CobolSources;
use std::fmt::Write;
const ABI: u32 = 2;
const REJECTED: u32 = 9;
pub type NativeEntry = unsafe extern "C" fn(*mut c_void, *const c::Call, *const Host) -> u32;
#[derive(Clone)]
pub struct Definition<const VERSION: u32 = 2> {
    pub contract: Export,
    pub module: String,
    pub entry:
        unsafe extern "C" fn(*mut c_void, *const c::Call, *const VersionedHost<VERSION>) -> u32,
}
#[derive(Clone)]
pub struct ImportDefinition {
    pub alias: String,
    pub frame: FrameLayout,
}
pub struct Instance {
    state: NativeState,
    lease: Lease,
    layout: Arc<StateLayout>,
    definitions: Arc<[Definition]>,
    imports: Arc<[ImportDefinition]>,
    valid: bool,
}
impl Instance {
    pub fn state(&self) -> Result<Values, Error> {
        self.layout.decode(&self.state.bytes)
    }
}
/// # Safety
/// Definitions are generated own linked shims and IS INITIAL modules using this
/// ABI2 host, complete frames and explicit state linkage. Their module keys,
/// imports, source/layout/recipe association and cooperative charging are reviewed
/// by the registering host. No arbitrary catalog bytes or installed CALL entry.
pub unsafe fn registry(
    runtime: &Runtime,
    descriptor: Descriptor,
    profile: Profile,
    payload: Vec<u8>,
    state: StateLayout,
    definitions: Vec<Definition>,
    declarations: Vec<ImportDefinition>,
) -> Result<Registry<Instance>, Error> {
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
            .all(|(d, i)| d.alias == i.alias && d.frame.export == i.export)
    {
        return Err(invalid("COBOL borrowed export/import table mismatch"));
    }
    for d in &definitions {
        runtime::module_name(&d.module)?;
        FrameLayout::new(d.contract.clone())?;
    }
    let mut recipe = b"L400COBBORROWED1\nABI2\n".to_vec();
    recipe.extend(construction_payload(
        &state,
        &definitions
            .iter()
            .map(|d| d.module.clone())
            .collect::<Vec<_>>(),
        &payload,
    )?);
    let entries = definitions
        .iter()
        .map(|d| imports::LinkedExport {
            contract: d.contract.clone(),
            entry: invoke,
        })
        .collect();
    let definitions: Arc<[Definition]> = definitions.into();
    let imports: Arc<[ImportDefinition]> = declarations.into();
    let layout = Arc::new(state);
    let core = runtime.core.clone();
    imports::registry(descriptor, profile, recipe, entries, move || {
        Ok(Instance {
            state: NativeState::new(layout.initial.clone()),
            lease: core.instance().map_err(|e| e.to_string())?,
            layout: layout.clone(),
            definitions: definitions.clone(),
            imports: imports.clone(),
            valid: true,
        })
    })
}
fn invoke(
    instance: &mut Instance,
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, Instance>,
) -> Result<Option<String>, String> {
    invoke_with(instance, args, context)
}
pub(in crate::service::activation::binder) fn invoke_with<G>(
    instance: &mut Instance,
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, G>,
) -> Result<Option<String>, String> {
    if !instance.valid {
        return Err("COBOL borrowed state unusable; explicit reclamation required".into());
    }
    let def = instance
        .definitions
        .iter()
        .find(|d| d.contract == *args.export)
        .ok_or("COBOL borrowed export association")?;
    if !instance.state.valid() || instance.layout.decode(&instance.state.bytes).is_err() {
        instance.valid = false;
        return Err("COBOL borrowed state invalid before entry".into());
    }
    let _guard = instance
        .lease
        .core
        .enter(&def.module)
        .map_err(|e| e.to_string())?;
    // SAFETY: own valid NativeState prefix and reviewed ABI2 entry/host contract.
    let outcome = unsafe {
        invoke_frame(
            (&mut instance.state as *mut NativeState).cast(),
            def,
            &instance.imports,
            args,
            context,
        )
    };
    if !instance.state.valid() || instance.layout.decode(&instance.state.bytes).is_err() {
        instance.valid = false;
        return Err("COBOL borrowed state invalid after entry; no reset/rollback".into());
    }
    outcome
}
/// # Safety
/// Live own state_ref ABI prefix and exact reviewed shim/table/host association.
/// Caller owns runtime/module/state validation before and after this synchronous
/// frame. Never reinterpret a Rust State/Instance or another host representation.
pub(in crate::service::activation::binder) unsafe fn invoke_frame<G>(
    state: *mut c_void,
    def: &Definition,
    declarations: &[ImportDefinition],
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, G>,
) -> Result<Option<String>, String> {
    // SAFETY: unchanged ABI2 caller obligations passed to explicit typed version.
    unsafe { invoke_frame_version::<G, 2>(state, def, declarations, args, context) }
}
/// # Safety
/// Exact reviewed VERSION-specific COBOL host/shim and live state/span contract.
/// VERSION3 preserves the enclosing resource graph; no ABI2 pointer casts.
pub(in crate::service::activation::binder) unsafe fn invoke_frame_version<G, const VERSION: u32>(
    state: *mut c_void,
    def: &Definition<VERSION>,
    declarations: &[ImportDefinition],
    args: &mut Arguments<'_>,
    context: &mut GraphContext<'_, '_, G>,
) -> Result<Option<String>, String> {
    if VERSION != 2 && VERSION != 3 {
        return Err("Explicit COBOL ABI2/3 required".into());
    }
    let mut bridge = Bridge {
        context,
        imports: declarations,
    };
    let host = VersionedHost::<VERSION> {
        abi_version: VERSION,
        context: (&mut bridge as *mut Bridge<'_, '_, '_, G>).cast(),
        work: work::<G>,
        enter: enter::<G>,
        leave: leave::<G>,
        call: call::<G>,
    };
    c::native_frame(args, VERSION, |call| {
        // SAFETY: reviewed own generated shim understands state, ABI2 host and spans.
        unsafe { (def.entry)(state, call, &host) }
    })
}
pub type Host = VersionedHost<2>;
#[repr(C)]
pub struct VersionedHost<const VERSION: u32> {
    pub abi_version: u32,
    pub context: *mut c_void,
    pub work: unsafe extern "C" fn(*mut c_void, u64) -> u32,
    pub enter: unsafe extern "C" fn(*mut c_void) -> u32,
    pub leave: unsafe extern "C" fn(*mut c_void) -> u32,
    pub call: unsafe extern "C" fn(*mut c_void, *const u8, u32, *mut u8, u32) -> u32,
}
struct Bridge<'a, 'b, 'g, G> {
    context: &'a mut GraphContext<'b, 'g, G>,
    imports: &'a [ImportDefinition],
}
unsafe fn bridge<'a, 'b, 'g, G>(p: *mut c_void) -> Result<&'a mut Bridge<'a, 'b, 'g, G>, u32> {
    if p.is_null() || !p.cast::<Bridge<'a, 'b, 'g, G>>().is_aligned() {
        return Err(c::Status::Argument as u32);
    }
    // SAFETY: only our live exclusive borrowed stack context is valid.
    Ok(unsafe { &mut *p.cast::<Bridge<'a, 'b, 'g, G>>() })
}
unsafe extern "C" fn work<G>(p: *mut c_void, units: u64) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: own native entry invokes only its live host on the runtime thread.
        let b = match unsafe { bridge::<G>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.work(units).map_or(REJECTED, |_| 0)
    }))
    .unwrap_or(c::Status::Internal as u32)
}
unsafe extern "C" fn enter<G>(p: *mut c_void) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: live same-entry borrowed host, not retained or forged.
        let b = match unsafe { bridge::<G>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.enter_local().map_or(REJECTED, |_| 0)
    }))
    .unwrap_or(c::Status::Internal as u32)
}
unsafe extern "C" fn leave<G>(p: *mut c_void) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: live same-entry borrowed host, not retained or forged.
        let b = match unsafe { bridge::<G>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        b.context.leave_local();
        if b.context.is_rejected() { REJECTED } else { 0 }
    }))
    .unwrap_or(c::Status::Internal as u32)
}
unsafe extern "C" fn call<G>(
    p: *mut c_void,
    alias: *const u8,
    alias_len: u32,
    record: *mut u8,
    length: u32,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the C/COBOL contract guarantees live exclusive host and spans.
        let b = match unsafe { bridge::<G>(p) } {
            Ok(b) => b,
            Err(s) => return s,
        };
        if alias.is_null() || alias_len == 0 || alias_len > 32 || record.is_null() {
            return c::Status::Argument as u32;
        }
        // SAFETY: caller owns bounded readable alias bytes; clone before mutation.
        let alias = match std::str::from_utf8(unsafe {
            slice::from_raw_parts(alias, alias_len as usize)
        }) {
            Ok(s) => s.to_owned(),
            Err(_) => return c::Status::Contract as u32,
        };
        let Some(import) = b.imports.iter().find(|i| i.alias == alias) else {
            let _ = b.context.invoke_checked(&alias, &[], |_| {});
            return REJECTED;
        };
        if length as usize != import.frame.len() {
            return c::Status::Argument as u32;
        }
        let mut run = || -> Result<(), u32> {
            // SAFETY: exact bounded frame length, readable/writable caller allocation.
            let bytes = unsafe { slice::from_raw_parts(record, length as usize) }.to_vec();
            let mut values = import.frame.decode(&bytes).map_err(c::status)?;
            let owned = import
                .frame
                .export
                .parameters
                .iter()
                .enumerate()
                .filter(|(_, p)| p.mode != Mode::CopyOut)
                .map(|(i, p)| {
                    let v = values
                        .get(&format!("P{i}"))
                        .ok_or(c::Status::Contract as u32)?;
                    p.scalar.validate(v).map_err(|_| c::Status::Input as u32)?;
                    Ok(v.clone())
                })
                .collect::<Result<Vec<_>, u32>>()?;
            let input = owned.iter().map(String::as_str).collect::<Vec<_>>();
            b.context.enter_local().map_err(|_| REJECTED)?;
            let mut copied = Err(c::Status::Internal as u32);
            let invoked = b.context.invoke_checked(&alias, &input, |reply| {
                for (id, v) in reply.values {
                    values.insert(format!("P{id}"), v);
                }
                if let Some(v) = reply.result {
                    values.insert("RESULT".into(), v);
                }
                copied = import
                    .frame
                    .encode(&values)
                    .map_err(c::status)
                    .map(|staged| {
                        // SAFETY: same live writable caller frame; full encoding validated
                        // before this infallible copy inside graph's guarded acceptance.
                        unsafe { ptr::copy_nonoverlapping(staged.as_ptr(), record, staged.len()) };
                    });
            });
            b.context.leave_local();
            if let Err(e) = invoked {
                return Err(if b.context.is_rejected() {
                    REJECTED
                } else {
                    c::status(e)
                });
            }
            copied
        };
        run().map_or_else(|s| s, |()| 0)
    }))
    .unwrap_or(c::Status::Internal as u32)
}
unsafe fn host<'a>(field: *const *const Host) -> Result<&'a Host, u32> {
    if field.is_null() || !field.is_aligned() {
        return Err(c::Status::Argument as u32);
    }
    // SAFETY: caller provides an aligned live BY REFERENCE pointer field.
    let p = unsafe { *field };
    if p.is_null() || !p.is_aligned() {
        return Err(c::Status::Argument as u32);
    }
    // SAFETY: only our live same-entry host is valid, no arbitrary pointer discovery.
    let h = unsafe { &*p };
    if h.abi_version != ABI {
        return Err(c::Status::Contract as u32);
    }
    Ok(h)
}
/// # Safety
/// BY REFERENCE fields/spans are valid, aligned and borrowed for this synchronous
/// own native entry; no retention, other-thread use or arbitrary memory probing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_service_cobol_borrowed_work_v1(
    field: *const *const Host,
    units: *const u64,
) -> u32 {
    if units.is_null() || !units.is_aligned() {
        return c::Status::Argument as u32;
    }
    // SAFETY: explicit live host field and native unsigned work-unit span.
    match unsafe { host(field) } {
        Ok(h) => unsafe { (h.work)(h.context, *units) },
        Err(s) => s,
    }
}
/// # Safety
/// All BY REFERENCE pointers/length fields and caller frame/alias allocations
/// are live, valid and disjoint as documented in the generated ABI2 copybooks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn l400_service_cobol_borrowed_call_v1(
    field: *const *const Host,
    alias: *const u8,
    alias_len: *const u32,
    record: *mut u8,
    length: *const u32,
) -> u32 {
    if alias_len.is_null() || !alias_len.is_aligned() || length.is_null() || !length.is_aligned() {
        return c::Status::Argument as u32;
    }
    // SAFETY: explicit borrowed host and aligned native uint32 length fields.
    match unsafe { host(field) } {
        Ok(h) => unsafe { (h.call)(h.context, alias, *alias_len, record, *length) },
        Err(s) => s,
    }
}
impl Import {
    pub fn cobol_borrowed_copybooks(&self, prefix: &str) -> Result<CobolSources, Error> {
        self.cobol_copybooks_version(prefix, 2)
    }
    pub fn cobol_resources_copybooks(&self, prefix: &str) -> Result<CobolSources, Error> {
        self.cobol_copybooks_version(prefix, 3)
    }
    fn cobol_copybooks_version(&self, prefix: &str, version: u32) -> Result<CobolSources, Error> {
        let profile = if version == 3 {
            crate::service::activation::binder::imports::resources::profile(vec![self.clone()])
        } else {
            Profile {
                profile_version: 1,
                context: imports::CONTEXT.into(),
                imports: vec![self.clone()],
            }
        };
        profile.bytes()?;
        let mut copies = FrameLayout::new(self.export.clone())?.frame_copybooks(prefix, true)?;
        let hex = self
            .alias
            .bytes()
            .map(|b| format!("{b:02X}"))
            .collect::<String>();
        writeln!(copies.storage,"01 {prefix}-IMPORT-ALIAS PIC X({}) VALUE X\"{hex}\".\n01 {prefix}-ALIAS-LENGTH BINARY-LONG UNSIGNED VALUE {}.",self.alias.len(),self.alias.len()).unwrap();
        let kind = if version == 3 {
            "resources"
        } else {
            "borrowed"
        };
        write!(copies.procedures,"{prefix}-CALL.\n    CALL STATIC \"l400_service_cobol_{kind}_call_v1\"\n        USING BY REFERENCE {prefix}-HOST {prefix}-IMPORT-ALIAS\n            {prefix}-ALIAS-LENGTH {prefix}-FRAME {prefix}-FRAME-LENGTH\n        RETURNING {prefix}-STATUS\n    END-CALL.\n").unwrap();
        Ok(copies)
    }
}
#[cfg(test)]
mod tests;
