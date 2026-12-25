use l400_rpg_frontend::{Diagnostic,ExecutionLimits,native::{Kind,service::{ErasedService,Signature,Parameter,Passing}}};
use std::{ffi::c_void,panic::{catch_unwind,AssertUnwindSafe},ptr,slice};
#[repr(C)] pub struct Input {formal:u32,data:*const u8,length:u32}
#[repr(C)] pub struct Output {formal:u32,data:*mut u8,capacity:u32,length:u32}
#[repr(C)] pub struct Call {abi:u32,signature:*const u8,signature_length:u32,inputs:*const Input,input_count:u32,outputs:*mut Output,output_count:u32,result:*mut Output}
#[repr(C)] struct StateRef {data:*mut c_void,length:u32}
unsafe extern "Rust" {
    #[link_name="__FACTORY_CREATE__"] fn own_create()->Result<ErasedService,Diagnostic>;
    #[link_name="__FACTORY_SIGNATURES__"] fn own_signatures()->Vec<Signature>;
}
__METADATA__
__EXPECTED__
const LIMITS:ExecutionLimits=ExecutionLimits{steps:__STEPS__,call_depth:__DEPTH__};
const CONTRACTS:&[&[u8]]=&[__CONTRACTS__];
fn guarded(f:impl FnOnce()->u32)->u32 {catch_unwind(AssertUnwindSafe(f)).unwrap_or(8)}
#[unsafe(no_mangle)] pub unsafe extern "C" fn l400_service_state_init_v1(raw:*mut c_void,length:u32)->u32 {
    guarded(||{
        if raw.is_null()||length as usize!=std::mem::size_of::<*mut ErasedService>() {return 1;}
        if unsafe{own_signatures()}!=expected(){return 2;}
        let value=match unsafe{own_create()}{Ok(v)=>v,Err(_)=>return 5};
        unsafe{raw.cast::<*mut ErasedService>().write(Box::into_raw(Box::new(value)));}0
    })
}
#[unsafe(no_mangle)] pub unsafe extern "C" fn l400_service_state_dispose_v1(raw:*mut c_void,length:u32)->u32 {
    guarded(||{
        if raw.is_null()||length as usize!=std::mem::size_of::<*mut ErasedService>() {return 1;}
        let slot=raw.cast::<*mut ErasedService>();let value=unsafe{slot.read()};if value.is_null(){return 7;}
        unsafe{slot.write(ptr::null_mut());drop(Box::from_raw(value));}0
    })
}
unsafe fn dispatch(index:usize,raw:*mut c_void,call:*const Call)->u32 {
    guarded(||{
        if raw.is_null()||call.is_null(){return 1;}let state=unsafe{&*raw.cast::<StateRef>()};
        if state.data.is_null()||state.length as usize!=std::mem::size_of::<*mut ErasedService>(){return 7;}
        let value=unsafe{state.data.cast::<*mut ErasedService>().read()};if value.is_null(){return 7;}
        let sigs=expected();let sig=&sigs[index];let c=unsafe{&*call};let contract=CONTRACTS[index];
        if c.abi!=1||c.signature_length as usize!=contract.len()||c.signature.is_null()||unsafe{slice::from_raw_parts(c.signature,contract.len())}!=contract{return 2;}
        let references=sig.parameters.iter().enumerate().filter(|(_,p)|p.passing==Passing::Reference).map(|(i,_)|i).collect::<Vec<_>>();
        if c.input_count as usize!=sig.parameters.len()||c.output_count as usize!=references.len()||(!sig.parameters.is_empty()&&c.inputs.is_null())||(!references.is_empty()&&c.outputs.is_null())||sig.result.is_some()==c.result.is_null(){return 1;}
        let mut inputs=vec![];
        for i in 0..sig.parameters.len(){let v=unsafe{&*c.inputs.add(i)};if v.formal as usize!=i||v.length>65536||v.data.is_null(){return 1;}let v=match std::str::from_utf8(unsafe{slice::from_raw_parts(v.data,v.length as usize)}){Ok(v)=>v.to_string(),Err(_)=>return 3};inputs.push(v);}
        let inputs=inputs.iter().map(String::as_str).collect::<Vec<_>>();
        let transfer=match unsafe{&mut *value}.invoke(sig,&inputs,LIMITS){Ok(t)=>t,Err(_)=>return 5};
        if transfer.values.len()!=references.len()||transfer.result.is_some()!=sig.result.is_some(){return 5;}
        let mut writes=vec![];
        for (i,((formal,text),expected)) in transfer.values.iter().zip(&references).enumerate(){
            let out=unsafe{&mut *c.outputs.add(i)};if formal!=expected||out.formal as usize!=*expected||out.capacity>65536||out.data.is_null(){return 1;}if text.len()>out.capacity as usize{return 4;}writes.push((out as *mut Output,text.as_bytes()));
        }
        if let Some(text)=transfer.result.as_ref(){let out=unsafe{&mut *c.result};if out.formal!=u32::MAX||out.capacity>65536||out.data.is_null(){return 1;}if text.len()>out.capacity as usize{return 4;}writes.push((out as *mut Output,text.as_bytes()));}
        let mut ranges=vec![];
        for &(out,text) in &writes {let start=unsafe{(*out).data} as usize;let Some(end)=start.checked_add(text.len())else{return 1;};if ranges.iter().any(|&(a,b)|start<b&&a<end){return 1;}ranges.push((start,end));}
        for (out,text) in writes{unsafe{ptr::copy_nonoverlapping(text.as_ptr(),(*out).data,text.len());(*out).length=text.len() as u32;}}0
    })
}
__EXPORTS__
