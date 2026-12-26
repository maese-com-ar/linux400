//! Source-bound entry options; no filesystem, compiler or runtime operations.
use crate::build::Revision;
use l400_rpg_frontend::{Diagnostic, Program, native::entry::Bindings};

#[path = "../../libl400/src/compiler/rpg_descriptor.rs"]
pub mod descriptor;
use descriptor::EntryDescriptor;
pub use descriptor::MAX_BINDINGS;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySpec {
    descriptor: EntryDescriptor,
}
#[derive(Debug)]
pub enum Error {
    Metadata(String),
    Source(Diagnostic),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Metadata(s) => f.write_str(s),
            Self::Source(d) => write!(f, "{d}"),
        }
    }
}
impl std::error::Error for Error {}
fn err(s: &str) -> Error {
    Error::Metadata(s.into())
}
fn compile(source: &str, profile: &str) -> Result<Program, Error> {
    if source.len() > 65536 {
        return Err(err("Source exceeds64KiB"));
    }
    match profile {
        "free" => Program::compile(source),
        "column" => Program::compile_fixed(source),
        "records" => l400_rpg_frontend::record_program::source_program(source),
        _ => return Err(err("Profile must be explicit free or column")),
    }
    .map_err(Error::Source)
}
impl EntrySpec {
    pub fn capture(
        source: &str,
        profile: &str,
        prefix: &str,
        parameters: &[&str],
        results: &[&str],
    ) -> Result<Self, Error> {
        let program = compile(source, profile)?;
        if profile != "records" {
            program
                .c_header(prefix)
                .map_err(|e| Error::Metadata(e.message))?;
        }
        let bindings = Bindings::for_program(&program, parameters, results)
            .map_err(|e| Error::Metadata(e.message))?;
        let descriptor = EntryDescriptor {
            profile: profile.into(),
            prefix: prefix.into(),
            source_sha256: Revision::of(source.as_bytes()).hex(),
            parameters: bindings.parameter_names().map(str::to_owned).collect(),
            results: bindings.result_names().map(str::to_owned).collect(),
        };
        descriptor.validate().map_err(Error::Metadata)?;
        Ok(Self { descriptor })
    }
    pub fn manifest(&self) -> String {
        self.descriptor.manifest()
    }
    pub fn from_manifest(text: &str) -> Result<Self, Error> {
        Ok(Self {
            descriptor: EntryDescriptor::from_manifest(text).map_err(Error::Metadata)?,
        })
    }
    pub fn prepare(&self, source: &str) -> Result<Program, Error> {
        if source.len() > 65536
            || Revision::of(source.as_bytes()).hex() != self.descriptor.source_sha256
        {
            return Err(err("Source changed; recapture entry bindings"));
        }
        let program = compile(source, &self.descriptor.profile)?;
        if self.descriptor.profile != "records" {
            program
                .c_header(&self.descriptor.prefix)
                .map_err(|e| Error::Metadata(e.message))?;
        }
        let parameters = self
            .descriptor
            .parameters
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let results = self
            .descriptor
            .results
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let b = Bindings::for_program(&program, &parameters, &results)
            .map_err(|e| Error::Metadata(e.message))?;
        if b.parameter_names().collect::<Vec<_>>() != parameters
            || b.result_names().collect::<Vec<_>>() != results
        {
            return Err(err("Entry names are not canonical"));
        }
        Ok(program)
    }
    pub fn record_module(
        &self,
        source: &str,
        config: &l400_rpg_frontend::record_program::Config,
    ) -> Result<String, Error> {
        self.prepare(source)?;
        if self.descriptor.profile != "records"
            || config.prefix != self.descriptor.prefix
            || config.parameters != self.descriptor.parameters
            || config.results != self.descriptor.results
        {
            return Err(err(
                "RPGREC1 prefix/arguments/results must match explicit records entry",
            ));
        }
        l400_rpg_frontend::record_program::Build::compile(source, config)
            .and_then(|b| b.linked_module())
            .map_err(Error::Source)
    }
    pub fn linked_module(&self, source: &str) -> Result<String, Error> {
        self.entry_module(source, false)
    }
    pub fn instrumented_module(&self, source: &str) -> Result<String, Error> {
        self.entry_module(source, true)
    }
    fn entry_module(&self, source: &str, inspection: bool) -> Result<String, Error> {
        if self.descriptor.profile == "records" {
            return Err(err("records entry requires explicit --record-config"));
        }
        let program = self.prepare(source)?;
        let bind = if inspection {
            l400_rpg_frontend::native::entry::emit_instrumented
        } else {
            Program::emit_linked_entry_module
        };
        bind(
            &program,
            &self.descriptor.prefix,
            &self
                .descriptor
                .parameters
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            &self
                .descriptor
                .results
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )
        .map_err(Error::Source)
    }
    pub fn report_module(
        &self,
        source: &str,
        config: &l400_rpg_frontend::report::Config,
    ) -> Result<String, Error> {
        self.prepare(source)?;
        let rpg = config
            .rpg
            .as_ref()
            .ok_or_else(|| err("RPG report requires PRTFPGM2"))?;
        if self.descriptor.profile != "free"
            || self.descriptor.prefix != rpg.prefix
            || self.descriptor.parameters != rpg.parameters
            || !self.descriptor.results.is_empty()
        {
            return Err(err(
                "RPG report requires matching free prefix/PARMVAR and empty RESULTVAR",
            ));
        }
        l400_rpg_frontend::report::ReportBuild::compile(source, config)
            .and_then(|b| b.linked_module())
            .map_err(Error::Source)
    }
    pub fn prefix(&self) -> &str {
        &self.descriptor.prefix
    }
    pub fn profile(&self) -> &str {
        &self.descriptor.profile
    }
}
#[cfg(test)]
mod report_tests {
    use super::*;
    use l400_format_file::{CompiledFile, FileName, Kind};
    use l400_rpg_frontend::report::{Config, Rpg};
    fn config() -> Config {
        let f = CompiledFile::compile(
            FileName::new("ORDAPP", "REPORT").unwrap(),
            Kind::Printer,
            "     A          R DETAIL\n     A            VALUE          5S 0   1  1\n",
        )
        .unwrap();
        Config {
            version: 2,
            entry: "rpgentry_prtf_producer_v1".into(),
            definition: String::from_utf8(f.manifest()).unwrap(),
            layout: l400_format_file::program_config::Layout {
                lines: 24,
                columns: 80,
                header: None,
                detail: "DETAIL".into(),
                total: None,
                sums: vec![],
            },
            outq: "QGPL/REPORTQ".into(),
            name: "REPORT".into(),
            rpg: Some(Rpg {
                prefix: "rpgentry".into(),
                header: None,
                details: vec!["ROW".into()],
                parameters: vec!["ROW.VALUE".into()],
            }),
        }
    }
    #[test]
    fn report_source_revision_parameters_results_and_prefix_are_bound_before_codegen() {
        let source = "**free\ndcl-ds Row qualified;\n VALUE packed(5:0);\nend-ds;\n";
        let spec = EntrySpec::capture(source, "free", "rpgentry", &["ROW.VALUE"], &[]).unwrap();
        let config = config();
        assert!(
            spec.report_module(source, &config)
                .unwrap()
                .contains("report_main")
        );
        assert!(
            spec.report_module(&(source.to_string() + "\n"), &config)
                .is_err()
        );
        for (prefix, params, results) in [
            ("other", vec!["ROW.VALUE"], vec![]),
            ("rpgentry", vec![], vec![]),
            ("rpgentry", vec!["ROW.VALUE"], vec!["ROW.VALUE"]),
        ] {
            let spec = EntrySpec::capture(source, "free", prefix, &params, &results).unwrap();
            assert!(spec.report_module(source, &config).is_err());
        }
        let mut wrong = config;
        wrong.rpg = Some(Rpg {
            prefix: "rpgentry".into(),
            header: None,
            details: vec!["MISSING".into()],
            parameters: vec!["ROW.VALUE".into()],
        });
        assert!(spec.report_module(source, &wrong).is_err());
    }
}

#[cfg(test)]
mod record_tests {
    use super::*;
    #[test]
    fn records_capture_is_source_bound_and_requires_exact_explicit_configuration() {
        let source = include_str!("../tests/record_programs/scan.rpgle");
        let config = l400_rpg_frontend::record_program::Config::decode(include_bytes!(
            "../tests/record_programs/scan.json"
        ))
        .unwrap();
        let spec = EntrySpec::capture(
            source,
            "records",
            "rpgentry",
            &["START"],
            &["COUNT", "TOTAL", "EQUAL"],
        )
        .unwrap();
        assert!(spec.manifest().contains("PROFILE records"));
        assert!(spec.linked_module(source).is_err());
        assert!(
            spec.record_module(source, &config)
                .unwrap()
                .contains("rpg_program::run_inherited")
        );
        assert!(
            spec.record_module(&(source.to_owned() + "\n"), &config)
                .is_err()
        );
        let mut bad = config;
        bad.parameters.clear();
        assert!(spec.record_module(source, &bad).is_err());
    }
}
