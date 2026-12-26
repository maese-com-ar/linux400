//! Native free-RPG report snapshots. No job, filesystem, source evaluation or device.
use crate::{Diagnostic, Program, RecordAdapter, Span, Type, fail, native};
pub use l400_format_file::program_config::{Config, Rpg};
use std::collections::BTreeMap;
fn error(e: impl ToString) -> Diagnostic {
    fail(Span::START, e.to_string())
}
/// Validated source/configuration pair. Code generation uses the existing direct
/// native backend; only DDS metadata and explicit output/argv bindings are embedded.
pub struct ReportBuild {
    program: Program,
    config: Config,
}
impl ReportBuild {
    pub fn compile(source: &str, config: &Config) -> Result<Self, Diagnostic> {
        let (model, plan) = config.validate().map_err(error)?;
        let rpg = config
            .rpg
            .as_ref()
            .ok_or_else(|| error("Native RPG requires PRTFPGM2"))?;
        let program = Program::compile(source)?;
        if program.symbols.len() > 256
            || program.structures.len() > 32
            || program
                .symbols
                .values()
                .map(|s| {
                    if let Type::Character(n) = s.kind {
                        n
                    } else {
                        0
                    }
                })
                .sum::<usize>()
                > 65536
        {
            return Err(error(
                "Native report layout exceeds256 fields/32 DS/65536 CHAR bytes",
            ));
        }
        for (name, format) in rpg
            .header
            .iter()
            .zip(plan.header.iter())
            .chain(rpg.details.iter().map(|s| (s, &plan.detail)))
        {
            program.bind_record(name, &model.records()[format])?;
        }
        native::entry::Bindings::for_program(
            &program,
            &rpg.parameters
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            &[],
        )?;
        program.emit_rust_module()?; // rejects file/SQL operations before output is created
        Ok(Self {
            program,
            config: config.clone(),
        })
    }
    pub fn module(&self) -> Result<String, Diagnostic> {
        use std::fmt::Write;
        let mut s = self.program.emit_rust_module()?;
        writeln!(
            s,
            "\nconst REPORT_CONFIG: &[u8]=&{:?};",
            self.config.encode().map_err(error)?
        )
        .unwrap();
        s.push_str(r#"
unsafe extern "C" {
    fn l400_prtf_record_v1(context:*const *const std::ffi::c_void,role:*const u32,record:*const u8,length:*const u32)->u32;
}
// Inputs have already been fully validated by the same typed binding contract.
unsafe fn l400_report_with_inputs(context:*const *const std::ffi::c_void, inputs:&std::collections::BTreeMap<String,String>)->i32 {
    if context.is_null() || unsafe { (*context).is_null() } { return 1; }
    let result=(||->Result<(),Diagnostic>{
        let config=l400_rpg_frontend::report::Config::decode(REPORT_CONFIG).map_err(|e|Diagnostic{line:1,column:1,message:e.to_string()})?;
        let compiled=program()?;
        let records=l400_rpg_frontend::report::collect(&compiled,&config,inputs)?;
        // Every field, operation and output buffer succeeds before the first callback.
        for (role,bytes) in records {
            let length=bytes.len() as u32;
            if unsafe { l400_prtf_record_v1(context,&role,bytes.as_ptr(),&length) }!=0 {
                return Err(Diagnostic{line:1,column:1,message:"PRTF record callback rejected output".into()});
            }
        }
        Ok(())
    })();
    match result {Ok(())=>0,Err(error)=>{eprintln!("RPG report: {error}");1}}
}
"#);
        writeln!(s,"/// # Safety\n/// Borrowed ABI1 context must be readable, same thread, not retained.\n#[unsafe(no_mangle)]\n#[inline(never)]\npub unsafe extern \"C\" fn {}(context:*const *const std::ffi::c_void)->i32 {{ unsafe {{ l400_report_with_inputs(context,&Default::default()) }} }}",self.config.entry).unwrap();
        Ok(s)
    }
    pub fn linked_module(&self) -> Result<String, Diagnostic> {
        let mut s = self.module()?;
        s.push_str(&r#"
extern crate l400 as __l400_runtime;
fn report_main()->Result<(),Box<dyn std::error::Error>> {
    let config=l400_rpg_frontend::report::Config::decode(REPORT_CONFIG)?;
    let mut args=std::env::args_os().skip(1);
    let key=args.next().ok_or("Explicit report submission key required")?.into_string().map_err(|_|"Submission key must be text")?;
    let compiled=program()?;
    let names=config.rpg.as_ref().ok_or("Missing RPG profile")?.parameters.iter().map(String::as_str).collect::<Vec<_>>();
    let bindings=native::entry::Bindings::for_native(&compiled,&names,&[])?;
    let inputs=bindings.arguments(args)?;
    __l400_runtime::report_spool::program::run_inherited(&config,&key,|context|unsafe {
        if inputs.is_empty() { __REPORT_ENTRY__(context.cast()) } else { l400_report_with_inputs(context.cast(),&inputs) }
    })?;
    Ok(())
}
fn main()->std::process::ExitCode {
    __l400_runtime::ffi::l400_clear_status();
    if let Err(error)=report_main() {
        eprintln!("RPG report: {error}");
        if __l400_runtime::ffi::l400_last_cpf_code()==0 {
            unsafe { __l400_runtime::ffi::l400_set_status_cpf(c"CPF0006".as_ptr()); }
        }
    }
    std::process::ExitCode::from(__l400_runtime::ffi::l400_finish_program() as u8)
}
"#.replace("__REPORT_ENTRY__", &self.config.entry));
        Ok(s)
    }
}
/// Execute an already compiled native body, then encode every selected DS before
/// any external callback. This is an ordered snapshot, not dynamic RPG WRITE.
pub fn collect(
    program: &native::NativeProgram,
    config: &Config,
    inputs: &BTreeMap<String, String>,
) -> Result<Vec<(u32, Vec<u8>)>, Diagnostic> {
    let (model, plan) = config.validate().map_err(error)?;
    let rpg = config
        .rpg
        .as_ref()
        .ok_or_else(|| error("Native RPG requires PRTFPGM2"))?;
    let mut adapters: Vec<(u32, RecordAdapter)> = vec![];
    if let Some(ds) = &rpg.header {
        adapters.push((
            1,
            program.bind_record(ds, &model.records()[plan.header.as_ref().unwrap()])?,
        ));
    }
    for ds in &rpg.details {
        adapters.push((2, program.bind_record(ds, &model.records()[&plan.detail])?));
    }
    let size = adapters
        .iter()
        .try_fold(0usize, |n, (_, a)| n.checked_add(a.binding().record_len()))
        .ok_or_else(|| error("Report input size overflow"))?;
    if size > 4 * 1024 * 1024 {
        return Err(error("Report inputs exceed4MiB"));
    }
    let execution = program.execute(inputs)?;
    adapters
        .iter()
        .map(|(role, a)| Ok((*role, execution.encode_record(a)?)))
        .collect()
}
#[cfg(test)]
mod tests;
