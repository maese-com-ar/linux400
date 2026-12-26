// Generated RPG local service: direct native procedure bodies, no AST execution.
use l400_rpg_frontend::{native,Diagnostic};
use native::service::{BorrowedService,Signature,Parameter,Passing,Invocation,Transfer};
struct Globals {
g0:native::Var<native::Decimal>,
}
pub struct Service { globals:Globals }
impl BorrowedService for Service {
fn create()->Result<Self,Diagnostic>{Ok(Self{globals:Globals{
g0:native::Var::new(native::number(0i128, 0, native::Site::new(1,1))?),
}})}
fn signatures()->Vec<Signature>{vec![
Signature{name:"RUN".into(),parameters:vec![
Parameter{name:"DELTA".into(),kind:native::Kind::Packed(31, 2),passing:Passing::Value},
Parameter{name:"NOTE".into(),kind:native::Kind::Character(8),passing:Passing::Reference},
Parameter{name:"COUNT".into(),kind:native::Kind::Integer16,passing:Passing::Reference},
Parameter{name:"LOCAL".into(),kind:native::Kind::Integer16,passing:Passing::Reference},
],result:Some(native::Kind::Packed(31, 2))},
Signature{name:"COUNTER".into(),parameters:vec![
],result:Some(native::Kind::Integer16)},
]}
fn imports()->Vec<Signature>{vec![native::service::Signature{name:"APPLY".into(),parameters:vec![native::service::Parameter{name:"DELTA".into(),kind:native::Kind::Packed(31, 2),passing:native::service::Passing::Value},native::service::Parameter{name:"NOTE".into(),kind:native::Kind::Character(8),passing:native::service::Passing::Reference},native::service::Parameter{name:"COUNT".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Reference},native::service::Parameter{name:"LOCAL".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Reference},],result:Some(native::Kind::Packed(31, 2))}]}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn invoke_shared(&mut self,expected:&Signature,inputs:&[&str],_budget:&mut dyn native::service::BorrowedContext)->Result<Transfer,Diagnostic>{
let signatures=Self::signatures();
let index=signatures.iter().position(|s|s==expected).ok_or_else(||Diagnostic{line:1,column:1,message:"Service signature mismatch".into()})?;
let mut frame=Invocation::new(&signatures[index],expected,inputs)?;
let _state=&mut self.globals;
match index {
0=>{
let arg0=native::Var::new(frame.decimal(0)?);
let arg1=native::Var::new(frame.character(1)?);
let arg2=native::Var::new(frame.decimal(2)?);
let arg3=native::Var::new(frame.decimal(3)?);
_budget.enter(native::Site::new(9, 10))?;
let result=proc1(_state,_budget,arg0.clone(),arg1.clone(),arg2.clone(),arg3.clone());
_budget.leave();
let result=result?;
frame.set(1,&arg1.get())?;
frame.set(2,&native::service::decimal_text(arg2.get(),native::Kind::Integer16)?)?;
frame.set(3,&native::service::decimal_text(arg3.get(),native::Kind::Integer16)?)?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Packed(31, 2))?))
},
1=>{
_budget.enter(native::Site::new(21, 10))?;
let result=proc2(_state,_budget);
_budget.leave();
let result=result?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Integer16)?))
},
_=>unreachable!(),
}
}
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc1(_state:&mut Globals,_budget:&mut dyn native::service::BorrowedContext, _arg0: native::Var<native::Decimal>, _arg1: native::Var<String>, _arg2: native::Var<native::Decimal>, _arg3: native::Var<native::Decimal>) -> Result<native::Decimal,Diagnostic> {
let mut _local0 = _arg2;
let mut _local1 = _arg0;
let mut _local2 = _arg3;
let mut _local3 = _arg1;
let mut _local4 = native::Var::new(native::number(0i128, 2, native::Site::new(1,1))?);
    _budget.step(native::Site::new(17, 2))?;
    { let _rhs = native::number(1i128, 0, native::Site::new(17, 10))?;
        _state.g0.put(native::integer16(native::add(_state.g0.get(), _rhs, native::Site::new(17, 2))?, native::Site::new(17, 2))?); }
    _budget.step(native::Site::new(18, 2))?;
    { let _rhs = {
_budget.step(native::Site::new(18, 11))?;
let _arg0 = native::Var::new(native::packed(_local1.get(), 31, 2, native::Site::new(18, 17))?);
let _arg1 = _local3.clone();
let _arg2 = _local0.clone();
let _arg3 = _local2.clone();
if _arg2.aliases(&_arg1){return Err(Diagnostic{line:18,column:11,message:"External reference outputs alias".into()});}
if _arg3.aliases(&_arg1){return Err(Diagnostic{line:18,column:11,message:"External reference outputs alias".into()});}
if _arg3.aliases(&_arg2){return Err(Diagnostic{line:18,column:11,message:"External reference outputs alias".into()});}
let _signature=native::service::Signature{name:"APPLY".into(),parameters:vec![native::service::Parameter{name:"DELTA".into(),kind:native::Kind::Packed(31, 2),passing:native::service::Passing::Value},native::service::Parameter{name:"NOTE".into(),kind:native::Kind::Character(8),passing:native::service::Passing::Reference},native::service::Parameter{name:"COUNT".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Reference},native::service::Parameter{name:"LOCAL".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Reference},],result:Some(native::Kind::Packed(31, 2))};
let _inputs=vec![native::service::decimal_text(_arg0.get(),native::Kind::Packed(31, 2))?,_arg1.get(),native::service::decimal_text(_arg2.get(),native::Kind::Integer16)?,native::service::decimal_text(_arg3.get(),native::Kind::Integer16)?];
let mut _returned:Option<native::Decimal>=None;
_budget.enter(native::Site::new(18, 11))?;
let _call=_budget.invoke(&_signature,&_inputs,&mut |_transfer|{
if _returned.is_some(){return Err(Diagnostic{line:1,column:1,message:"Duplicate service acceptance".into()});}
let _accepted=native::service::Accepted::new(&_signature,_transfer)?;
let _copy1=_accepted.character(1)?;
let _copy2=_accepted.decimal(2)?;
let _copy3=_accepted.decimal(3)?;
let _value=_accepted.result_decimal()?;
_arg1.put(_copy1);
_arg2.put(_copy2);
_arg3.put(_copy3);
_returned=Some(_value);Ok(())
});
_budget.leave();
_call?;
_returned.ok_or_else(||Diagnostic{line:1,column:1,message:"Service response was not accepted".into()})?
}
;
        _local4.put(native::packed(_rhs, 31, 2, native::Site::new(18, 2))?); }
    _budget.step(native::Site::new(19, 2))?;
    return native::packed(_local4.get(), 31, 2, native::Site::new(19, 2));
Err(Diagnostic{line:9,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc2(_state:&mut Globals,_budget:&mut dyn native::service::BorrowedContext) -> Result<native::Decimal,Diagnostic> {
    _budget.step(native::Site::new(23, 2))?;
    return native::integer16(_state.g0.get(), native::Site::new(23, 2));
Err(Diagnostic{line:21,column:10,message:"Missing typed procedure result".into()})
}
