//! Pure report-program configuration shared by producers and the authenticated runtime.
use crate::{CompiledFile, FileName, Kind};
use l400_prtf::{PageSize, ReportPlan, SumBinding};
use serde::{Deserialize, Serialize};
use std::io;
fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, e.to_string())
}
pub const MAX_CONFIG_BYTES: usize = 65536;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub entry: String,
    pub definition: String,
    pub layout: Layout,
    pub outq: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpg: Option<Rpg>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub lines: usize,
    pub columns: usize,
    pub header: Option<String>,
    pub detail: String,
    pub total: Option<String>,
    pub sums: Vec<Sum>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sum {
    pub source: String,
    pub target: String,
}
impl Config {
    pub fn new_rpg(
        model: &CompiledFile,
        plan: &ReportPlan,
        rpg: Rpg,
        outq: &str,
        name: &str,
    ) -> io::Result<Self> {
        let mut c = Self::new(model, plan, &rpg.entry_symbol(), outq, name)?;
        c.version = 2;
        c.rpg = Some(rpg);
        c.encode()?;
        Ok(c)
    }

    pub fn new(
        model: &CompiledFile,
        plan: &ReportPlan,
        entry: &str,
        outq: &str,
        name: &str,
    ) -> io::Result<Self> {
        let value = Self {
            version: 1,
            rpg: None,
            entry: entry.into(),
            definition: String::from_utf8(model.manifest()).map_err(invalid)?,
            layout: Layout {
                lines: plan.size.lines(),
                columns: plan.size.columns(),
                header: plan.header.clone(),
                detail: plan.detail.clone(),
                total: plan.total.clone(),
                sums: plan
                    .sums
                    .iter()
                    .map(|s| Sum {
                        source: s.source.clone(),
                        target: s.target.clone(),
                    })
                    .collect(),
            },
            outq: outq.into(),
            name: name.into(),
        };
        value.encode()?;
        Ok(value)
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.is_empty() || bytes.len() > MAX_CONFIG_BYTES {
            return Err(invalid("PRTFPGM1 configuration requires1..65536 bytes"));
        }
        let value: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        value.validate()?;
        Ok(value)
    }
    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(invalid)?;
        if bytes.len() > MAX_CONFIG_BYTES {
            return Err(invalid("PRTFPGM1 configuration exceeds65536 bytes"));
        }
        Ok(bytes)
    }
    pub fn validate(&self) -> io::Result<(CompiledFile, ReportPlan)> {
        if !matches!((self.version, self.rpg.is_some()), (1, false) | (2, true))
            || self.entry.is_empty()
            || self.entry.len() > 63
            || !self.entry.as_bytes()[0].is_ascii_alphabetic()
            || !self
                .entry
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || self.entry == "main"
            || self.entry.to_ascii_lowercase().starts_with("l400_")
        {
            return Err(invalid(
                "Invalid PRTFPGM1 version or explicit native entry symbol",
            ));
        }
        let qualified = |s: &str| {
            let (l, n) = s
                .split_once('/')
                .ok_or_else(|| invalid("Explicit LIB/FILE required"))?;
            FileName::new(l, n).map_err(invalid)
        };
        qualified(&self.outq)?;
        if self.name.is_empty()
            || self.name.len() > 255
            || self.name.starts_with('.')
            || !self
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.@#$".contains(&b))
        {
            return Err(invalid("Invalid output object name"));
        }
        if let Some(rpg) = &self.rpg {
            rpg.validate(self)?;
        }
        if self.name != self.name.to_ascii_uppercase() {
            return Err(invalid("Canonical output name required"));
        }
        let model = CompiledFile::from_manifest(self.definition.as_bytes()).map_err(invalid)?;
        if model.kind() != Kind::Printer || model.file().library() == "QTEMP" {
            return Err(invalid("Cataloged non-QTEMP PRTF required"));
        }
        let plan = ReportPlan {
            size: PageSize::new(self.layout.lines, self.layout.columns).map_err(invalid)?,
            header: self.layout.header.clone(),
            detail: self.layout.detail.clone(),
            total: self.layout.total.clone(),
            sums: self
                .layout
                .sums
                .iter()
                .map(|s| SumBinding {
                    source: s.source.clone(),
                    target: s.target.clone(),
                })
                .collect(),
        };
        plan.validate(model.printer().expect("PRTF checked"))
            .map_err(invalid)?;
        Ok((model, plan))
    }
    pub fn main_source(&self, cobol: bool) -> io::Result<String> {
        if self.rpg.is_some() {
            return Err(invalid("PRTFPGM2 requires the native RPG producer"));
        }
        use std::fmt::Write;
        let bytes = self.encode()?;
        let mut out = String::from(
            "#include <stdint.h>\n#include <stddef.h>\n#include <string.h>\n#include <stdio.h>\n#include \"l400_prtf_program_v1.h\"\nextern void l400_clear_status(void);\nextern void l400_set_status_cpf(const char*);\nextern uint32_t l400_finish_program(void);\n",
        );
        writeln!(
            out,
            "extern int {}(const l400_prtf_context_v1 *const *);",
            self.entry
        )
        .unwrap();
        writeln!(
            out,
            "static const l400_prtf_program_entry_v1 l400_prtf_native_entry_v1={};",
            self.entry
        )
        .unwrap();
        if cobol {
            out.push_str("#include <libcob.h>\nstatic int l400_prtf_invoke_v1(const l400_prtf_context_v1 *const *context) {\n cob_init(0,NULL);\n int result=l400_prtf_native_entry_v1(context);\n int cleanup=cob_tidy();\n return result!=0?result:cleanup;\n}\n");
        }
        out.push_str("static const uint8_t l400_prtf_configuration_v1[]={");
        for b in bytes {
            write!(out, "{b},").unwrap();
        }
        writeln!(out,"}};\nint main(int argc,char **argv){{\n l400_clear_status();\n if(argc!=2){{fputs(\"PRTFPGM1 requires one explicit submission key\\n\",stderr);l400_set_status_cpf(\"CPF0006\");return (int)l400_finish_program();}}\n int result=l400_prtf_program_run_v1(l400_prtf_configuration_v1,sizeof(l400_prtf_configuration_v1),(const uint8_t*)argv[1],strlen(argv[1]),{});\n uint32_t status=l400_finish_program();\n return result!=0?result:(int)status;\n}}",if cobol {"l400_prtf_invoke_v1"} else {"l400_prtf_native_entry_v1"}).unwrap();
        Ok(out)
    }
}

/// Capture named output structures from a native free-form RPG program without printer I/O.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rpg {
    pub prefix: String,
    pub header: Option<String>,
    pub details: Vec<String>,
    pub parameters: Vec<String>,
}
impl Rpg {
    pub fn entry_symbol(&self) -> String {
        format!("{}_prtf_producer_v1", self.prefix)
    }
    fn validate(&self, config: &Config) -> io::Result<()> {
        l400_format_bindings::validate_c_prefix(&self.prefix).map_err(invalid)?;
        let component = |s: &str| {
            !s.is_empty()
                && s.len() <= 32
                && s.as_bytes()[0].is_ascii_alphabetic()
                && s.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        };
        let mut seen = std::collections::BTreeSet::new();
        if self.entry_symbol() != config.entry
            || self.details.len() + usize::from(self.header.is_some()) > 32
            || self.header.is_some() != config.layout.header.is_some()
            || self
                .header
                .iter()
                .chain(&self.details)
                .any(|s| !component(s) || !seen.insert(s))
        {
            return Err(invalid(
                "Invalid RPG report entry/header/distinct ordered DS outputs (max32)",
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        if self.parameters.len() > 63
            || self.parameters.iter().any(|s| {
                let parts = s.split('.').collect::<Vec<_>>();
                parts.len() > 2 || parts.iter().any(|p| !component(p)) || !seen.insert(s)
            })
        {
            return Err(invalid(
                "RPG report requires at most63 distinct canonical text parameters",
            ));
        }
        Ok(())
    }
}
