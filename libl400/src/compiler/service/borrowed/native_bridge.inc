// Own image-internal Rust values. Explicit selected C ABI spans/callbacks only.
const ABI:u32=__ABI__;
use l400_rpg_frontend::{Diagnostic,native::{Kind,Site,service::{ErasedBorrowedService,BorrowedContext,Signature,Parameter,Passing,Transfer,Accepted}}};
use std::{ffi::c_void,ptr,slice,panic::{catch_unwind,AssertUnwindSafe}};
#[repr(C)]pub struct Input{formal:u32,data:*const u8,length:u32}
#[repr(C)]pub struct Output{formal:u32,data:*mut u8,capacity:u32,length:u32}
#[repr(C)]pub struct Call{abi:u32,signature:*const u8,signature_length:u32,inputs:*const Input,input_count:u32,outputs:*mut Output,output_count:u32,result:*mut Output}
#[repr(C)]pub struct Host{abi:u32,context:*mut c_void,work:unsafe extern "C" fn(*mut c_void,u64)->u32,enter:unsafe extern "C" fn(*mut c_void)->u32,leave:unsafe extern "C" fn(*mut c_void)->u32,invoke:unsafe extern "C" fn(*mut c_void,*const u8,u32,*const Call)->u32}
#[repr(C)]struct StateRef{data:*mut c_void,length:u32}
struct Slot{service:ErasedBorrowedService,usable:bool}
unsafe extern "Rust"{#[link_name="__CREATE__"]fn own_create()->Result<ErasedBorrowedService,Diagnostic>;#[link_name="__SIGNATURES__"]fn own_signatures()->Vec<Signature>;#[link_name="__IMPORTS__"]fn own_imports()->Vec<Signature>;}
__METADATA__
__EXPECTED__
const CONTRACTS:&[&[u8]]=&[__CONTRACTS__];
const IMPORT_CONTRACTS:&[&[u8]]=&[__IMPORT_CONTRACTS__];
const ALIASES:&[&[u8]]=&[__ALIASES__];
fn diagnostic(site:Site,message:impl ToString)->Diagnostic{Diagnostic{line:site.line,column:site.column,message:message.to_string()}}
fn error(message:impl ToString)->Diagnostic{Diagnostic{line:1,column:1,message:message.to_string()}}
fn guarded(f:impl FnOnce()->u32)->u32{catch_unwind(AssertUnwindSafe(f)).unwrap_or(8)}
fn maximum(k:Kind)->usize{match k{Kind::Character(n)=>n,Kind::Packed(p,s)=>p as usize+1+usize::from(s>0),Kind::Indicator=>4,Kind::Integer16=>6}}
#[unsafe(no_mangle)]pub unsafe extern "C" fn l400_service_state_init_v1(raw:*mut c_void,length:u32)->u32{
    guarded(||{if raw.is_null()||!raw.cast::<*mut Slot>().is_aligned()||length as usize!=std::mem::size_of::<*mut Slot>(){return 1;}
        if unsafe{own_signatures()}!=expected()||unsafe{own_imports()}!=expected_imports(){return 2;}
        let service=match unsafe{own_create()}{Ok(v)=>v,Err(_)=>return 5};unsafe{raw.cast::<*mut Slot>().write(Box::into_raw(Box::new(Slot{service,usable:true})));}0})
}
#[unsafe(no_mangle)]pub unsafe extern "C" fn l400_service_state_dispose_v1(raw:*mut c_void,length:u32)->u32{
    guarded(||{if raw.is_null()||!raw.cast::<*mut Slot>().is_aligned()||length as usize!=std::mem::size_of::<*mut Slot>(){return 1;}let field=raw.cast::<*mut Slot>();let value=unsafe{field.read()};if value.is_null(){return 7;}unsafe{field.write(ptr::null_mut());drop(Box::from_raw(value));}0})
}
struct Context<'a>{host:&'a Host,imports:Vec<Signature>,rejected:bool}
impl Context<'_>{fn check(&mut self,status:u32,site:Site)->Result<(),Diagnostic>{if status!=0{self.rejected=true;Err(diagnostic(site,format!("Borrowed host status {status}")))}else{Ok(())}}}
impl BorrowedContext for Context<'_>{
    fn step(&mut self,site:Site)->Result<(),Diagnostic>{let status=unsafe{(self.host.work)(self.host.context,1)};self.check(status,site)}
    fn enter(&mut self,site:Site)->Result<(),Diagnostic>{let status=unsafe{(self.host.enter)(self.host.context)};self.check(status,site)}
    fn leave(&mut self){if unsafe{(self.host.leave)(self.host.context)}!=0{self.rejected=true;}}
    fn invoke(&mut self,expected:&Signature,inputs:&[String],accept:&mut dyn FnMut(Transfer)->Result<(),Diagnostic>)->Result<(),Diagnostic>{
        let Some(index)=self.imports.iter().position(|s|s==expected)else{self.rejected=true;return Err(error("Undeclared borrowed native signature"));};
        if inputs.len()!=expected.parameters.len(){return Err(error("Borrowed native input count"));}
        let indata=inputs.iter().enumerate().map(|(i,s)|Input{formal:i as u32,data:s.as_ptr(),length:s.len()as u32}).collect::<Vec<_>>();
        let refs=expected.parameters.iter().enumerate().filter(|(_,p)|p.passing==Passing::Reference).map(|(i,_)|i).collect::<Vec<_>>();
        let mut buffers=refs.iter().map(|i|vec![0u8;maximum(expected.parameters[*i].kind)]).collect::<Vec<_>>();
        let mut out=buffers.iter_mut().zip(&refs).map(|(b,i)|Output{formal:*i as u32,data:b.as_mut_ptr(),capacity:b.len()as u32,length:0}).collect::<Vec<_>>();
        let mut result=expected.result.map(|k|vec![0u8;maximum(k)]);
        let mut result_out=result.as_mut().map(|b|Output{formal:u32::MAX,data:b.as_mut_ptr(),capacity:b.len()as u32,length:0});
        let contract=IMPORT_CONTRACTS[index];let c=Call{abi:ABI,signature:contract.as_ptr(),signature_length:contract.len()as u32,inputs:indata.as_ptr(),input_count:indata.len()as u32,outputs:out.as_mut_ptr(),output_count:out.len()as u32,result:result_out.as_mut().map_or(ptr::null_mut(),|r|r as *mut Output)};
        let alias=ALIASES[index];let status=unsafe{(self.host.invoke)(self.host.context,alias.as_ptr(),alias.len()as u32,&c)};
        if status!=0{if status==8||status==9{self.rejected=true;}return Err(error(format!("Borrowed import status {status}")));}
        let mut values=vec![];
        for ((field,bytes),i)in out.iter().zip(&buffers).zip(&refs){if field.length as usize>bytes.len(){return Err(error("Borrowed native response bounds"));}values.push((*i,std::str::from_utf8(&bytes[..field.length as usize]).map_err(error)?.to_owned()));}
        let result=match(result_out,result){(Some(field),Some(bytes))=>{if field.length as usize>bytes.len(){return Err(error("Borrowed result bounds"));}Some(std::str::from_utf8(&bytes[..field.length as usize]).map_err(error)?.to_owned())},(None,None)=>None,_=>return Err(error("Borrowed native result shape"))};
        let transfer=Transfer{values,result};Accepted::new(expected,transfer.clone())?;accept(transfer)
    }
}
unsafe fn dispatch(index:usize,raw:*mut c_void,call:*const Call,host:*const Host)->u32{
    guarded(||{
        if raw.is_null()||call.is_null()||host.is_null()||!raw.cast::<StateRef>().is_aligned()||!call.is_aligned()||!host.is_aligned(){return 1;}
        let state=unsafe{&*raw.cast::<StateRef>()};let h=unsafe{&*host};if state.data.is_null()||state.length as usize!=std::mem::size_of::<*mut Slot>()||!state.data.cast::<*mut Slot>().is_aligned()||h.abi!=ABI{return 7;}
        let pointer=unsafe{state.data.cast::<*mut Slot>().read()};if pointer.is_null()||!pointer.is_aligned(){return 7;}let slot=unsafe{&mut *pointer};if !slot.usable{return 8;}
        let sigs=expected();let sig=&sigs[index];let c=unsafe{&*call};let contract=CONTRACTS[index];
        if c.abi!=ABI||c.signature_length as usize!=contract.len()||c.signature.is_null()||unsafe{slice::from_raw_parts(c.signature,contract.len())}!=contract{return 2;}
        let refs=sig.parameters.iter().enumerate().filter(|(_,p)|p.passing==Passing::Reference).map(|(i,_)|i).collect::<Vec<_>>();
        if c.input_count as usize!=sig.parameters.len()||c.output_count as usize!=refs.len()||(!sig.parameters.is_empty()&&c.inputs.is_null())||(!refs.is_empty()&&c.outputs.is_null())||sig.result.is_some()==c.result.is_null(){return 1;}
        let mut inputs=vec![];for i in 0..sig.parameters.len(){let v=unsafe{&*c.inputs.add(i)};if v.formal as usize!=i||v.length>65536||v.data.is_null(){return 1;}let s=match std::str::from_utf8(unsafe{slice::from_raw_parts(v.data,v.length as usize)}){Ok(v)=>v.to_owned(),Err(_)=>return 3};inputs.push(s);}
        let inputs=inputs.iter().map(String::as_str).collect::<Vec<_>>();let mut context=Context{host:h,imports:expected_imports(),rejected:false};
        let outcome=catch_unwind(AssertUnwindSafe(||slot.service.invoke_shared(sig,&inputs,&mut context)));
        let transfer=match outcome{Err(_)=>{slot.usable=false;return 8;},Ok(Err(_))=>return if context.rejected{9}else{5},Ok(Ok(v))=>v};if context.rejected{return 9;}
        if Accepted::new(sig,transfer.clone()).is_err()||transfer.values.len()!=refs.len()||transfer.result.is_some()!=sig.result.is_some(){return 5;}
        let mut writes=vec![];for(i,((formal,text),expected))in transfer.values.iter().zip(&refs).enumerate(){let out=unsafe{&mut *c.outputs.add(i)};if formal!=expected||out.formal as usize!=*expected||out.capacity>65536||out.data.is_null(){return 1;}if text.len()>out.capacity as usize{return 4;}writes.push((out as *mut Output,text.as_bytes()));}
        if let Some(text)=transfer.result.as_ref(){let out=unsafe{&mut *c.result};if out.formal!=u32::MAX||out.capacity>65536||out.data.is_null(){return 1;}if text.len()>out.capacity as usize{return 4;}writes.push((out as *mut Output,text.as_bytes()));}
        let mut ranges=vec![];for &(out,text)in &writes{let start=unsafe{(*out).data}as usize;let Some(end)=start.checked_add(text.len())else{return 1;};if ranges.iter().any(|&(a,b)|start<b&&a<end){return 1;}ranges.push((start,end));}
        for(out,text)in writes{unsafe{ptr::copy_nonoverlapping(text.as_ptr(),(*out).data,text.len());(*out).length=text.len()as u32;}}0
    })
}
__EXPORTS__
