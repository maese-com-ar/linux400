use super::*;
use l400_format_bindings::{CobolSources, validate_cobol_prefix};
use std::fmt::Write;
pub struct Sources {
    pub record: String,
    pub storage: String,
    pub procedures: String,
    pub args_header: String,
    pub service_header: String,
    pub shim: String,
}
impl StateLayout {
    pub fn copybooks(&self, prefix: &str) -> Result<CobolSources, Error> {
        self.binding
            .cobol_bindings(prefix)
            .map_err(|_| invalid("COBOL state prefix"))
    }
}
impl FrameLayout {
    /// Generate free-format linkage/WS/paragraphs plus a static native shim. The
    /// named module must be an IS INITIAL program with explicit state linkage.
    pub fn sources(
        &self,
        prefix: &str,
        module: &str,
        state: &StateLayout,
    ) -> Result<Sources, Error> {
        validate_cobol_prefix(prefix).map_err(|_| invalid("COBOL binding prefix"))?;
        runtime::module_name(module)?;
        let cname = prefix.to_ascii_lowercase().replace('-', "_");
        let mut copies = self
            .record
            .cobol_bindings(prefix)
            .map_err(|_| invalid("COBOL frame copybooks"))?;
        let mut nested = String::new();
        for line in copies.record.lines() {
            let trim = line.trim_start();
            if trim.starts_with("*>") {
                writeln!(nested, "{line}").unwrap();
                continue;
            }
            let (level, tail) = trim
                .split_once(' ')
                .ok_or(invalid("COBOL generated level"))?;
            let level = level
                .parse::<u32>()
                .map_err(|_| invalid("COBOL generated level"))?;
            let level = if level == 1 { 5 } else { level + 5 };
            writeln!(nested, "   {level:02} {tail}").unwrap();
        }
        let record = format!(
            "*> Full service signature + existing L400TXT1 draft record.\n01 {prefix}-FRAME.\n   05 {prefix}-CONTRACT PIC X({}).\n{nested}",
            self.prefix.len()
        );
        write!(copies.storage,"\n01 {prefix}-HOST USAGE POINTER VALUE NULL.\n01 {prefix}-FRAME-LENGTH BINARY-LONG UNSIGNED VALUE {}.\n01 {prefix}-EXPECTED-CONTRACT.\n",self.len()).unwrap();
        for bytes in self.prefix.chunks(32) {
            write!(
                copies.storage,
                "   05 FILLER PIC X({}) VALUE X\"",
                bytes.len()
            )
            .unwrap();
            for b in bytes {
                write!(copies.storage, "{b:02X}").unwrap();
            }
            copies.storage.push_str("\".\n");
        }
        write!(copies.procedures,"\n{prefix}-FRAME-INIT.\n    MOVE {prefix}-EXPECTED-CONTRACT TO {prefix}-CONTRACT\n    PERFORM {prefix}-INIT.\n{prefix}-CALL.\n    CALL STATIC \"l400_service_cobol_call_v1\"\n        USING BY REFERENCE {prefix}-HOST {prefix}-FRAME\n            {prefix}-FRAME-LENGTH\n        RETURNING {prefix}-STATUS\n    END-CALL.\n").unwrap();
        let args_header = self
            .record
            .c_header(&cname)
            .map_err(|_| invalid("COBOL C argument header"))?;
        let service_header = self.export.c_header(&format!("{cname}_svc"))?;
        let bytes = self
            .prefix
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let mut shim = format!(
            "/* Generated static GnuCOBOL procedure shim; no init/lookup/tidy. */\n#include \"{cname}.args.h\"\n#include \"{cname}.service.h\"\n#include \"l400_service_cobol_v1.h\"\nextern int {module}(unsigned char *state, unsigned char *frame);\nstatic const uint8_t {cname}_contract[]={{ {bytes} }};\nuint32_t {}(void *raw,const l400_service_call_v1 *call){{\n const l400_service_cobol_state_v1 *state=(const l400_service_cobol_state_v1*)raw;\n {cname}_record_v1 args; uint8_t frame[{}]; uint32_t rc;\n if(!{cname}_svc_matches(call)||state==NULL||state->data==NULL||state->length!={}u) return L400_SERVICE_ARGUMENT;\n if(call->result==NULL && {}) return L400_SERVICE_ARGUMENT;\n {cname}_init(&args);\n",
            self.export.native_symbol,
            self.len(),
            state.initial.len(),
            u8::from(self.export.result.is_some())
        );
        let mut input = 0;
        for (i, p) in self.export.parameters.iter().enumerate() {
            if p.mode != Mode::CopyOut {
                writeln!(shim," if({cname}_set_P{i}(&args,call->inputs[{input}].data,call->inputs[{input}].length)!=0) return L400_SERVICE_INPUT;").unwrap();
                input += 1;
            }
        }
        write!(shim," memcpy(frame,{cname}_contract,sizeof({cname}_contract)); memcpy(frame+sizeof({cname}_contract),args.bytes,sizeof(args.bytes));\n rc=(uint32_t){module}(state->data,frame); if(rc!=0) return rc;\n if(memcmp(frame,{cname}_contract,sizeof({cname}_contract))!=0) return L400_SERVICE_CONTRACT;\n memcpy(args.bytes,frame+sizeof({cname}_contract),sizeof(args.bytes));\n").unwrap();
        let mut source = 0;
        for (i, p) in self.export.parameters.iter().enumerate() {
            if p.mode == Mode::Value {
                let max = p.scalar.maximum()?;
                writeln!(shim," {{ uint8_t value[{max}]; uint32_t needed=0; if({cname}_get_P{i}(&args,value,sizeof(value),&needed)!=0 || needed!=call->inputs[{source}].length || memcmp(value,call->inputs[{source}].data,needed)!=0) return L400_SERVICE_PROVIDER; }}").unwrap();
            }
            if p.mode != Mode::CopyOut {
                source += 1;
            }
        }
        let mut out = 0;
        for (i, p) in self.export.parameters.iter().enumerate() {
            if p.mode != Mode::Value {
                writeln!(shim," if({cname}_get_P{i}(&args,call->outputs[{out}].data,call->outputs[{out}].capacity,&call->outputs[{out}].length)!=0) return L400_SERVICE_PROVIDER;").unwrap();
                out += 1;
            }
        }
        if self.export.result.is_some() {
            writeln!(shim," if({cname}_get_RESULT(&args,call->result->data,call->result->capacity,&call->result->length)!=0) return L400_SERVICE_PROVIDER;").unwrap();
        }
        shim.push_str(" return L400_SERVICE_OK;\n}\n");
        Ok(Sources {
            record,
            storage: copies.storage,
            procedures: copies.procedures,
            args_header,
            service_header,
            shim,
        })
    }
}
