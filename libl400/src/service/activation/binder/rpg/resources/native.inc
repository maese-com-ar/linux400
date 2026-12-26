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
Parameter{name:"MODE".into(),kind:native::Kind::Integer16,passing:Passing::Value},
Parameter{name:"AMOUNT".into(),kind:native::Kind::Packed(18, 2),passing:Passing::Reference},
Parameter{name:"FLAG".into(),kind:native::Kind::Indicator,passing:Passing::Reference},
Parameter{name:"NOTE".into(),kind:native::Kind::Character(8),passing:Passing::Const},
],result:Some(native::Kind::Integer16)},
Signature{name:"COUNT".into(),parameters:vec![
],result:Some(native::Kind::Integer16)},
]}
fn imports()->Vec<Signature>{vec![native::service::Signature{name:"STEP".into(),parameters:vec![native::service::Parameter{name:"MODE".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Value},native::service::Parameter{name:"AMOUNT".into(),kind:native::Kind::Packed(18, 2),passing:native::service::Passing::Reference},],result:Some(native::Kind::Integer16)}]}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn invoke_shared(&mut self,expected:&Signature,inputs:&[&str],_budget:&mut dyn native::service::BorrowedContext)->Result<Transfer,Diagnostic>{
let signatures=Self::signatures();
let index=signatures.iter().position(|s|s==expected).ok_or_else(||Diagnostic{line:1,column:1,message:"Service signature mismatch".into()})?;
let mut frame=Invocation::new(&signatures[index],expected,inputs)?;
let _state=&mut self.globals;
match index {
0=>{
let arg0=native::Var::new(frame.decimal(0)?);
let arg1=native::Var::new(frame.decimal(1)?);
let arg2=native::Var::new(frame.indicator(2)?);
let arg3=native::Var::new(frame.character(3)?);
_budget.enter(native::Site::new(7, 10))?;
let result=proc1(_state,_budget,arg0.clone(),arg1.clone(),arg2.clone(),arg3.clone());
_budget.leave();
let result=result?;
frame.set(1,&native::service::decimal_text(arg1.get(),native::Kind::Packed(18, 2))?)?;
frame.set(2,&native::service::indicator_text(arg2.get()))?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Integer16)?))
},
1=>{
_budget.enter(native::Site::new(18, 10))?;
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
fn proc1(_state:&mut Globals,_budget:&mut dyn native::service::BorrowedContext, _arg0: native::Var<native::Decimal>, _arg1: native::Var<native::Decimal>, _arg2: native::Var<bool>, _arg3: native::Var<String>) -> Result<native::Decimal,Diagnostic> {
let mut _local0 = _arg1;
let mut _local1 = _arg2;
let mut _local2 = _arg0;
let mut _local3 = _arg3;
    _budget.step(native::Site::new(14, 2))?;
    { let _rhs = native::number(1i128, 0, native::Site::new(14, 11))?;
        _state.g0.put(native::integer16(native::add(_state.g0.get(), _rhs, native::Site::new(14, 2))?, native::Site::new(14, 2))?); }
    _budget.step(native::Site::new(15, 2))?;
    { let _rhs = true;
        _local1.put(_rhs); }
    _budget.step(native::Site::new(16, 2))?;
    return native::integer16({
_budget.step(native::Site::new(16, 9))?;
let _arg0 = native::Var::new(native::integer16(_local2.get(), native::Site::new(16, 14))?);
let _arg1 = _local0.clone();
let _signature=native::service::Signature{name:"STEP".into(),parameters:vec![native::service::Parameter{name:"MODE".into(),kind:native::Kind::Integer16,passing:native::service::Passing::Value},native::service::Parameter{name:"AMOUNT".into(),kind:native::Kind::Packed(18, 2),passing:native::service::Passing::Reference},],result:Some(native::Kind::Integer16)};
let _inputs=vec![native::service::decimal_text(_arg0.get(),native::Kind::Integer16)?,native::service::decimal_text(_arg1.get(),native::Kind::Packed(18, 2))?];
let mut _returned:Option<native::Decimal>=None;
_budget.enter(native::Site::new(16, 9))?;
let _call=_budget.invoke(&_signature,&_inputs,&mut |_transfer|{
if _returned.is_some(){return Err(Diagnostic{line:1,column:1,message:"Duplicate service acceptance".into()});}
let _accepted=native::service::Accepted::new(&_signature,_transfer)?;
let _copy1=_accepted.decimal(1)?;
let _value=_accepted.result_decimal()?;
_arg1.put(_copy1);
_returned=Some(_value);Ok(())
});
_budget.leave();
_call?;
_returned.ok_or_else(||Diagnostic{line:1,column:1,message:"Service response was not accepted".into()})?
}
, native::Site::new(16, 2));
Err(Diagnostic{line:7,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc2(_state:&mut Globals,_budget:&mut dyn native::service::BorrowedContext) -> Result<native::Decimal,Diagnostic> {
    _budget.step(native::Site::new(20, 2))?;
    return native::integer16(_state.g0.get(), native::Site::new(20, 2));
Err(Diagnostic{line:18,column:10,message:"Missing typed procedure result".into()})
}
