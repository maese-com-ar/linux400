// Reviewed own Rust fixture: all Rust allocation and trait calls stay in image.
use l400_rpg_frontend::{Diagnostic,native::{Kind,Site,service::{Parameter,Passing,Signature,Transfer,BorrowedService,BorrowedContext}}};
const ROOT:bool=__ROOT__;
fn error(message:&str)->Diagnostic{Diagnostic{line:1,column:1,message:message.into()}}
__SIGNATURES__
__IMPORTS__
pub struct Service{total:i128,count:i16,runs:i16}
fn cents(text:&str)->Result<i128,Diagnostic>{let negative=text.starts_with('-');let raw=text.trim_start_matches('-');let mut p=raw.split('.');let whole=p.next().unwrap().parse::<i128>().map_err(|_|error("whole"))?;let fraction=p.next().unwrap_or("");if fraction.len()>2||p.next().is_some(){return Err(error("scale"));}let f=if fraction.is_empty(){0}else{fraction.parse::<i128>().map_err(|_|error("fraction"))?*if fraction.len()==1{10}else{1}};Ok((whole*100+f)*if negative{-1}else{1})}
fn decimal(value:i128)->String{format!("{}{}.{:02}",if value<0{"-"}else{""},value.abs()/100,value.abs()%100)}
impl BorrowedService for Service{
 fn create()->Result<Self,Diagnostic>{Ok(Self{total:900719925474099203,count:0,runs:0})}
 fn signatures()->Vec<Signature>{signatures()}
 fn imports()->Vec<Signature>{imports()}
 fn invoke_shared(&mut self,expected:&Signature,inputs:&[&str],ctx:&mut dyn BorrowedContext)->Result<Transfer,Diagnostic>{
  let site=Site{line:1,column:1};ctx.enter(site)?;
  let result=(||{ctx.step(site)?;
   if ROOT{
    if expected.name=="LOCALCOUNT"{return Ok(Transfer{values:vec![],result:Some(self.runs.to_string())});}
    if expected.name=="OBSERVE"{let mut reply=None;ctx.invoke(&imports()[1],&[],&mut|v|{reply=Some(v);Ok(())})?;return reply.ok_or_else(||error("accept"));}
    self.runs=self.runs.checked_add(1).ok_or_else(||error("runs overflow"))?;
    let mut values=inputs.iter().map(|v|v.to_string()).collect::<Vec<_>>();let mut last=None;
    for _ in 0..2{ctx.step(site)?;let call_inputs=values.clone();ctx.invoke(&imports()[0],&call_inputs,&mut|v|{for(i,text)in &v.values{values[*i]=text.clone();}last=Some(v);Ok(())})?;}
    match inputs[4]{"9"=>return Err(error("own ordinary procedure error")),"2"=>panic!("own controlled in-process Rust unwind"),"3"=>{let mut unknown=imports()[0].clone();unknown.name="UNDECLARED".into();let _=ctx.invoke(&unknown,&values,&mut|_|Ok(()));},"4"=>return Ok(Transfer{values:vec![],result:Some("0".into())}),"5"=>{for _ in 0..1000{if ctx.step(site).is_err(){break;}}},_=>{}}
    return last.ok_or_else(||error("missing result"));
   }
   match expected.name.as_str(){
    "READ"=>Ok(Transfer{values:vec![],result:Some(decimal(self.total))}),
    "COUNTER"=>Ok(Transfer{values:vec![],result:Some(self.count.to_string())}),
    "SPIN"=>{loop{ctx.step(site)?;self.count=self.count.checked_add(1).ok_or_else(||error("count overflow"))?;}},
    "POST"=>{let next=self.total.checked_add(cents(inputs[0])?).ok_or_else(||error("total overflow"))?;let count=self.count.checked_add(1).ok_or_else(||error("count overflow"))?;self.total=next;self.count=count;Ok(Transfer{values:vec![(1,"POSTED  ".into()),(2,"8".into()),(3,if inputs[3]=="*ON"{"*OFF"}else{"*ON"}.into())],result:Some(decimal(self.total))})},
    _=>Err(error("unsupported procedure"))
   }
  })();ctx.leave();result
 }
}
