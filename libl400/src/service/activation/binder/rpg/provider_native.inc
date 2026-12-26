// Generated RPG local service: direct native procedure bodies, no AST execution.
use l400_rpg_frontend::{native,Diagnostic};
use native::service::{NativeService,Signature,Parameter,Passing,Invocation,Transfer};
struct Globals {
g0:native::Var<native::Decimal>,
g1:native::Var<native::Decimal>,
}
pub struct Service { globals:Globals }
impl NativeService for Service {
fn create()->Result<Self,Diagnostic>{Ok(Self{globals:Globals{
g0:native::Var::new(native::number(0i128, 0, native::Site::new(1,1))?),
g1:native::Var::new(native::number(900719925474099203i128, 2, native::Site::new(1,1))?),
}})}
fn signatures()->Vec<Signature>{vec![
Signature{name:"POST".into(),parameters:vec![
Parameter{name:"DELTA".into(),kind:native::Kind::Packed(31, 2),passing:Passing::Value},
Parameter{name:"NOTE".into(),kind:native::Kind::Character(8),passing:Passing::Reference},
Parameter{name:"RECEIPT".into(),kind:native::Kind::Integer16,passing:Passing::Reference},
Parameter{name:"FLAG".into(),kind:native::Kind::Indicator,passing:Passing::Reference},
Parameter{name:"POLICY".into(),kind:native::Kind::Integer16,passing:Passing::Const},
],result:Some(native::Kind::Packed(31, 2))},
Signature{name:"READ".into(),parameters:vec![
],result:Some(native::Kind::Packed(31, 2))},
Signature{name:"COUNTER".into(),parameters:vec![
],result:Some(native::Kind::Integer16)},
Signature{name:"ECHO".into(),parameters:vec![
Parameter{name:"TEXT".into(),kind:native::Kind::Character(8),passing:Passing::Value},
],result:Some(native::Kind::Character(8))},
Signature{name:"FLIP".into(),parameters:vec![
Parameter{name:"FLAG".into(),kind:native::Kind::Indicator,passing:Passing::Const},
],result:Some(native::Kind::Indicator)},
Signature{name:"TOUCH".into(),parameters:vec![
],result:None},
Signature{name:"SPIN".into(),parameters:vec![
],result:None},
]}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn invoke(&mut self,expected:&Signature,inputs:&[&str],limits:l400_rpg_frontend::ExecutionLimits)->Result<Transfer,Diagnostic>{
let signatures=Self::signatures();
let index=signatures.iter().position(|s|s==expected).ok_or_else(||Diagnostic{line:1,column:1,message:"Service signature mismatch".into()})?;
let mut frame=Invocation::new(&signatures[index],expected,inputs)?;
let mut _budget=native::ControlBudget::new(limits)?;
let _state=&mut self.globals;
match index {
0=>{
let arg0=native::Var::new(frame.decimal(0)?);
let arg1=native::Var::new(frame.character(1)?);
let arg2=native::Var::new(frame.decimal(2)?);
let arg3=native::Var::new(frame.indicator(3)?);
let arg4=native::Var::new(frame.decimal(4)?);
_budget.enter(native::Site::new(4, 10))?;
let result=proc0(_state,&mut _budget,arg0.clone(),arg1.clone(),arg2.clone(),arg3.clone(),arg4.clone());
_budget.leave();
let result=result?;
frame.set(1,&arg1.get())?;
frame.set(2,&native::service::decimal_text(arg2.get(),native::Kind::Integer16)?)?;
frame.set(3,&native::service::indicator_text(arg3.get()))?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Packed(31, 2))?))
},
1=>{
_budget.enter(native::Site::new(22, 10))?;
let result=proc1(_state,&mut _budget);
_budget.leave();
let result=result?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Packed(31, 2))?))
},
2=>{
_budget.enter(native::Site::new(26, 10))?;
let result=proc2(_state,&mut _budget);
_budget.leave();
let result=result?;
frame.finish(Some(native::service::decimal_text(result,native::Kind::Integer16)?))
},
3=>{
let arg0=native::Var::new(frame.character(0)?);
_budget.enter(native::Site::new(36, 10))?;
let result=proc4(_state,&mut _budget,arg0.clone());
_budget.leave();
let result=result?;
frame.finish(Some(result))
},
4=>{
let arg0=native::Var::new(frame.indicator(0)?);
_budget.enter(native::Site::new(41, 10))?;
let result=proc5(_state,&mut _budget,arg0.clone());
_budget.leave();
let result=result?;
frame.finish(Some(native::service::indicator_text(result)))
},
5=>{
_budget.enter(native::Site::new(45, 10))?;
let result=proc6(_state,&mut _budget);
_budget.leave();
result?;
frame.finish(None)
},
6=>{
_budget.enter(native::Site::new(49, 10))?;
let result=proc7(_state,&mut _budget);
_budget.leave();
result?;
frame.finish(None)
},
_=>unreachable!(),
}
}
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc0(_state:&mut Globals,_budget:&mut native::ControlBudget, _arg0: native::Var<native::Decimal>, _arg1: native::Var<String>, _arg2: native::Var<native::Decimal>, _arg3: native::Var<bool>, _arg4: native::Var<native::Decimal>) -> Result<native::Decimal,Diagnostic> {
let mut _local0 = _arg0;
let mut _local1 = _arg3;
let mut _local2 = _arg1;
let mut _local3 = _arg4;
let mut _local4 = _arg2;
    _budget.step(native::Site::new(12, 3))?;
    { let _rhs = _local0.get();
        _state.g1.put(native::packed(native::add(_state.g1.get(), _rhs, native::Site::new(12, 3))?, 31, 2, native::Site::new(12, 3))?); }
    _budget.step(native::Site::new(13, 3))?;
    { let _rhs = native::number(1i128, 0, native::Site::new(13, 12))?;
        _state.g0.put(native::integer16(native::add(_state.g0.get(), _rhs, native::Site::new(13, 3))?, native::Site::new(13, 3))?); }
    _budget.step(native::Site::new(14, 3))?;
    { let _rhs = "POSTED".to_string();
        _local2.put(native::character(_rhs, 8, native::Site::new(14, 3))?); }
    _budget.step(native::Site::new(15, 3))?;
    { let _rhs = {
_budget.step(native::Site::new(15, 13))?;
_budget.enter(native::Site::new(15, 13))?;
let _call=proc3(_state,_budget);
_budget.leave();
_call?
}
;
        _local4.put(native::integer16(_rhs, native::Site::new(15, 3))?); }
    _budget.step(native::Site::new(16, 3))?;
    { let _rhs = (!_local1.get());
        _local1.put(_rhs); }
    _budget.step(native::Site::new(17, 13))?;
    let _condition = native::compare(_local3.get(), native::number(1i128, 0, native::Site::new(17, 15))?) == std::cmp::Ordering::Equal;
    if _condition {
        _budget.step(native::Site::new(18, 5))?;
        { let _rhs = native::number(40000i128, 0, native::Site::new(18, 15))?;
            _local4.put(native::integer16(_rhs, native::Site::new(18, 5))?); }
    }
    _budget.step(native::Site::new(20, 3))?;
    return native::packed(_state.g1.get(), 31, 2, native::Site::new(20, 3));
Err(Diagnostic{line:4,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc1(_state:&mut Globals,_budget:&mut native::ControlBudget) -> Result<native::Decimal,Diagnostic> {
    _budget.step(native::Site::new(24, 3))?;
    return native::packed(_state.g1.get(), 31, 2, native::Site::new(24, 3));
Err(Diagnostic{line:22,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc2(_state:&mut Globals,_budget:&mut native::ControlBudget) -> Result<native::Decimal,Diagnostic> {
    _budget.step(native::Site::new(28, 3))?;
    return native::integer16(_state.g0.get(), native::Site::new(28, 3));
Err(Diagnostic{line:26,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc3(_state:&mut Globals,_budget:&mut native::ControlBudget) -> Result<native::Decimal,Diagnostic> {
let mut _local0 = native::Var::new(native::number(7i128, 0, native::Site::new(1,1))?);
    _budget.step(native::Site::new(33, 3))?;
    { let _rhs = native::number(1i128, 0, native::Site::new(33, 12))?;
        _local0.put(native::integer16(native::add(_local0.get(), _rhs, native::Site::new(33, 3))?, native::Site::new(33, 3))?); }
    _budget.step(native::Site::new(34, 3))?;
    return native::integer16(_local0.get(), native::Site::new(34, 3));
Err(Diagnostic{line:30,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc4(_state:&mut Globals,_budget:&mut native::ControlBudget, _arg0: native::Var<String>) -> Result<String,Diagnostic> {
let mut _local0 = _arg0;
    _budget.step(native::Site::new(38, 3))?;
    { let _rhs = "ECHO".to_string();
        _local0.put(native::character(_rhs, 8, native::Site::new(38, 3))?); }
    _budget.step(native::Site::new(39, 3))?;
    return native::character(_local0.get(), 8, native::Site::new(39, 3));
Err(Diagnostic{line:36,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc5(_state:&mut Globals,_budget:&mut native::ControlBudget, _arg0: native::Var<bool>) -> Result<bool,Diagnostic> {
let mut _local0 = _arg0;
    _budget.step(native::Site::new(43, 3))?;
    return Ok(!_local0.get());
Err(Diagnostic{line:41,column:10,message:"Missing typed procedure result".into()})
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc6(_state:&mut Globals,_budget:&mut native::ControlBudget) -> Result<(),Diagnostic> {
    _budget.step(native::Site::new(47, 3))?;
    { let _rhs = native::number(1i128, 0, native::Site::new(47, 12))?;
        _state.g0.put(native::integer16(native::add(_state.g0.get(), _rhs, native::Site::new(47, 3))?, native::Site::new(47, 3))?); }
Ok(())
}
#[allow(unused_mut, unused_assignments, unused_parens, unused_labels, unreachable_code, dead_code)]
fn proc7(_state:&mut Globals,_budget:&mut native::ControlBudget) -> Result<(),Diagnostic> {
    _budget.step(native::Site::new(51, 3))?;
    'loop0: loop {
        _budget.step(native::Site::new(51, 3))?;
        let _condition = true;
        if !_condition { break 'loop0; }
        'iteration0: {
            _budget.step(native::Site::new(52, 5))?;
            { let _rhs = native::number(1i128, 0, native::Site::new(52, 14))?;
                _state.g0.put(native::integer16(native::add(_state.g0.get(), _rhs, native::Site::new(52, 5))?, native::Site::new(52, 5))?); }
        }
    }
Ok(())
}
