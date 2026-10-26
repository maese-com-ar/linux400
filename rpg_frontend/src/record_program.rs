//! RPGREC1: explicit native DCL-F profile. Metadata is not authority/provenance.
use crate::{
    Diagnostic, Program, Span, fail,
    io::{
        IoProgram,
        port::{
            File, RecordProgram,
            combined::{SqlPort, SqlRecordProgram},
        },
    },
    native::{NativeIoProgram, NativeSqlProgram, entry::Bindings},
    sql::{HostFrame, SqlProgram},
};
use l400_format_bindings::{Kind, RecordBinding};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
};
pub const MAX_CONFIG: usize = 128 * 1024;
fn error(e: impl ToString) -> Diagnostic {
    fail(Span::START, e.to_string())
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    pub file: String,
    pub structure: String,
    pub target: String,
    pub member: String,
    pub cursor: String,
    /// Existing L400TXT1 layout declaration only, not a PRTF/catalog identity.
    pub definition: String,
    pub format: String,
    pub keys: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub nulls: BTreeMap<String, String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub sql: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sqlstate: Option<String>,
    pub prefix: String,
    pub parameters: Vec<String>,
    pub results: Vec<String>,
    pub files: Vec<FileConfig>,
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 10
        && s.bytes()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase() || matches!(c, b'_' | b'#' | b'$' | b'@'))
        && s.bytes().all(|c| {
            c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, b'_' | b'#' | b'$' | b'@')
        })
}
impl Config {
    pub fn validate(&self) -> Result<(), Diagnostic> {
        if self.version != 1
            || self.prefix.is_empty()
            || self.prefix.len() > 64
            || !self
                .prefix
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || self.files.is_empty()
            || self.files.len() > 16
            || self.parameters.len() > 64
            || self.results.len() > 64
        {
            return Err(error("RPGREC1 version/prefix/file/argument bounds"));
        }
        let mut files = BTreeSet::new();
        let mut cursors = BTreeSet::new();
        for f in &self.files {
            let parts = f.target.split('/').collect::<Vec<_>>();
            if !component(&f.file)
                || !component(&f.cursor)
                || parts.len() != 2
                || parts.iter().any(|s| !component(s))
                || (f.member != "*FIRST" && !component(&f.member))
                || !files.insert(&f.file)
                || !cursors.insert(&f.cursor)
                || f.definition.is_empty()
                || f.definition.len() > 65536
                || f.keys.len() > 256
            {
                return Err(error(
                    "Invalid/duplicate explicit record file/target/member/cursor/layout",
                ));
            }
        }
        Ok(())
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, Diagnostic> {
        if bytes.is_empty() || bytes.len() > MAX_CONFIG {
            return Err(error("RPGREC1 config maximum128KiB"));
        }
        let c: Self = serde_json::from_slice(bytes).map_err(error)?;
        c.bytes()?;
        Ok(c)
    }
    pub fn bytes(&self) -> Result<Vec<u8>, Diagnostic> {
        self.validate()?;
        let b = serde_json::to_vec(self).map_err(error)?;
        if b.len() > MAX_CONFIG {
            return Err(error("RPGREC1 config maximum128KiB"));
        }
        Ok(b)
    }
}
/// Typed metadata only. Ordinary Program execution still rejects DCL-F/SQL.
pub fn source_program(source: &str) -> Result<Program, Diagnostic> {
    let p = crate::parser::parse_sql_input(source)?;
    if p.files.is_empty() {
        return Err(error("RPGREC1 requires DCL-F"));
    }
    Ok(p)
}
enum Body {
    Io(IoProgram, RecordProgram),
    Sql(SqlProgram, SqlRecordProgram),
}
pub enum NativeBody {
    Io(NativeIoProgram),
    Sql(NativeSqlProgram),
}
pub struct Build {
    source: String,
    config: Config,
    bindings: Bindings,
    body: Body,
}
impl Build {
    pub fn compile(source: &str, config: &Config) -> Result<Self, Diagnostic> {
        config.bytes()?;
        let raw = source_program(source)?;
        let bindings = Bindings::for_program(
            &raw,
            &config
                .parameters
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            &config
                .results
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        )?;
        let body = if config.sql {
            let p = SqlProgram::precompile_with_records(source)?;
            let files = config
                .files
                .iter()
                .map(|f| {
                    let b = RecordBinding::compile(Kind::Printer, &f.definition, &f.format)
                        .map_err(error)?;
                    if b.record_len() > 65536
                        || b.fields().iter().any(|x| {
                            !matches!(
                                x.kind(),
                                l400_prtf::DataType::Character { .. }
                                    | l400_prtf::DataType::Decimal { .. }
                            )
                        })
                    {
                        return Err(error("RPGREC1 supports bounded CHAR/DEC layouts only"));
                    }
                    IoProgram {
                        program: p.program.clone(),
                    }
                    .bind_nullable_file(
                        &f.file,
                        None,
                        &f.structure,
                        &b,
                        &f.keys.iter().map(String::as_str).collect::<Vec<_>>(),
                        &f.nulls,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut bound = p.bind_record_port(files)?;
            if let Some(host) = &config.sqlstate {
                bound = bound.with_sqlstate(host)?;
            }
            Body::Sql(p, bound)
        } else {
            if config.sqlstate.is_some() {
                return Err(error("SQLSTATE requires sql=true"));
            }
            let p = IoProgram::compile(source)?;
            let files = config
                .files
                .iter()
                .map(|f| {
                    let b = RecordBinding::compile(Kind::Printer, &f.definition, &f.format)
                        .map_err(error)?;
                    if b.record_len() > 65536
                        || b.fields().iter().any(|x| {
                            !matches!(
                                x.kind(),
                                l400_prtf::DataType::Character { .. }
                                    | l400_prtf::DataType::Decimal { .. }
                            )
                        })
                    {
                        return Err(error("RPGREC1 supports bounded CHAR/DEC layouts only"));
                    }
                    IoProgram {
                        program: p.program.clone(),
                    }
                    .bind_nullable_file(
                        &f.file,
                        None,
                        &f.structure,
                        &b,
                        &f.keys.iter().map(String::as_str).collect::<Vec<_>>(),
                        &f.nulls,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            let bound = p.bind_port(files)?;
            Body::Io(p, bound)
        };
        Ok(Self {
            source: source.into(),
            config: config.clone(),
            bindings,
            body,
        })
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn files(&self) -> &[File] {
        match &self.body {
            Body::Io(_, b) => b.files(),
            Body::Sql(_, b) => b.files(),
        }
    }
    pub fn io_metadata(&self) -> Result<&IoProgram, Diagnostic> {
        match &self.body {
            Body::Io(p, _) => Ok(p),
            _ => Err(error("Native I/O profile mismatch")),
        }
    }
    pub fn sql_metadata(&self) -> Result<&SqlProgram, Diagnostic> {
        match &self.body {
            Body::Sql(p, _) => Ok(p),
            _ => Err(error("Native SQL/record profile mismatch")),
        }
    }
    pub fn validate_native(&self, native: &NativeBody) -> Result<(), Diagnostic> {
        match (&self.body, native) {
            (Body::Io(p, _), NativeBody::Io(n)) => n.validate_program(p),
            (Body::Sql(p, _), NativeBody::Sql(n)) => n.validate_program(p),
            _ => Err(error("Native record profile mismatch")),
        }
    }
    pub fn arguments(
        &self,
        args: impl IntoIterator<Item = OsString>,
    ) -> Result<BTreeMap<String, String>, Diagnostic> {
        self.bindings.arguments(args)
    }
    pub fn execute_native(
        &self,
        native: &NativeBody,
        port: &mut dyn SqlPort,
        inputs: &BTreeMap<String, String>,
    ) -> Result<Vec<String>, Diagnostic> {
        self.validate_native(native)?;
        let mut frame: HostFrame = match &self.body {
            Body::Io(_, b) => b.host_frame(inputs)?,
            Body::Sql(_, b) => b.host_frame(inputs)?,
        };
        match (&self.body, native) {
            (Body::Io(_, b), NativeBody::Io(n)) => {
                b.execute_native(n, &mut frame, port, crate::ExecutionLimits::default())?
            }
            (Body::Sql(_, b), NativeBody::Sql(n)) => b
                .execute_native(n, &mut frame, port, crate::ExecutionLimits::default())
                .map_err(error)?,
            _ => return Err(error("Native record profile mismatch")),
        }
        self.bindings.messages(&frame.inner)
    }
    /// Same producer used by rpg400c and isolated statically linked own fixtures.
    pub fn module(&self) -> Result<String, Diagnostic> {
        let mut s = match &self.body {
            Body::Io(p, _) => p.emit_rust_module()?,
            Body::Sql(p, _) => p.emit_rust_module()?,
        };
        use std::fmt::Write;
        writeln!(
            s,
            "\nconst RECORD_CONFIG:&[u8]=&{:?};\nconst RECORD_SOURCE:&str={:?};",
            self.config.bytes()?,
            self.source
        )
        .unwrap();
        writeln!(s,"pub fn record_build()->Result<l400_rpg_frontend::record_program::Build,Diagnostic>{{let c=l400_rpg_frontend::record_program::Config::decode(RECORD_CONFIG)?;l400_rpg_frontend::record_program::Build::compile(RECORD_SOURCE,&c)}}").unwrap();
        if self.config.sql {
            s.push_str("pub fn record_native(b:&l400_rpg_frontend::record_program::Build)->Result<l400_rpg_frontend::record_program::NativeBody,Diagnostic>{Ok(l400_rpg_frontend::record_program::NativeBody::Sql(program(b.sql_metadata()?)?))}\n");
        } else {
            s.push_str("pub fn record_native(b:&l400_rpg_frontend::record_program::Build)->Result<l400_rpg_frontend::record_program::NativeBody,Diagnostic>{Ok(l400_rpg_frontend::record_program::NativeBody::Io(program(b.io_metadata()?)?))}\n");
        }
        Ok(s)
    }
    pub fn linked_module(&self) -> Result<String, Diagnostic> {
        let mut s = self.module()?;
        s.push_str(r#"
extern crate l400 as __l400_runtime;
fn record_main()->Result<Vec<String>,String>{
 let b=record_build().map_err(|e|e.to_string())?;let n=record_native(&b).map_err(|e|e.to_string())?;
 __l400_runtime::rpg_program::run_inherited(&b,&n,std::env::args_os().skip(1))
}
fn main()->std::process::ExitCode{
 __l400_runtime::ffi::l400_clear_status();
 match record_main(){Ok(messages)=>{for message in messages{if let Ok(m)=std::ffi::CString::new(message){unsafe{__l400_runtime::ffi::l400_sndpgmmsg(m.as_ptr());}}}},Err(error)=>{eprintln!("RPG records: {error}");unsafe{__l400_runtime::ffi::l400_set_status_cpf(c"CPF0006".as_ptr());}}}
 std::process::ExitCode::from(__l400_runtime::ffi::l400_finish_program() as u8)
}
"#);
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (String, Config) {
        (
            include_str!("../../source_tools/tests/record_programs/scan.rpgle").into(),
            Config::decode(include_bytes!(
                "../../source_tools/tests/record_programs/scan.json"
            ))
            .unwrap(),
        )
    }
    #[test]
    fn generic_profiles_validate_schema_arguments_and_native_kind_before_effects() {
        let (s, c) = fixture();
        let b = Build::compile(&s, &c).unwrap();
        assert!(b.io_metadata().is_ok());
        assert!(b.sql_metadata().is_err());
        assert!(b.arguments(["bad-number".into()]).is_err());
        assert!(b.arguments(["1".into(), "2".into()]).is_err());
        let mut bad = c.clone();
        bad.files[0].keys.reverse();
        assert!(Build::compile(&s, &bad).is_err());
        bad = c.clone();
        bad.results = vec!["NO_SUCH_FIELD".into()];
        assert!(Build::compile(&s, &bad).is_err());
        bad = c;
        bad.sql = true;
        assert!(Build::compile(&s, &bad).is_err());
    }
    #[test]
    fn config_rejects_unknown_fields_duplicate_handles_unsafe_targets_and_size() {
        let (_, c) = fixture();
        let mut bad = c.clone();
        bad.files.push(bad.files[0].clone());
        assert!(bad.bytes().is_err());
        bad = c.clone();
        bad.files[0].target = "../X".into();
        assert!(bad.bytes().is_err());
        bad = c;
        bad.files[0].member = "*ALL".into();
        assert!(bad.bytes().is_err());
        assert!(Config::decode(&vec![b' '; MAX_CONFIG + 1]).is_err());
        let mut v: serde_json::Value = serde_json::from_slice(include_bytes!(
            "../../source_tools/tests/record_programs/scan.json"
        ))
        .unwrap();
        v["trust"] = true.into();
        assert!(Config::decode(&serde_json::to_vec(&v).unwrap()).is_err());
    }
    #[test]
    fn explicit_status_and_sql_null_indicators_are_typed_and_do_not_alias() {
        let source = include_str!("../../source_tools/tests/record_programs/cursor_apply.rpgle");
        let config = Config::decode(include_bytes!(
            "../../source_tools/tests/record_programs/cursor_apply.json"
        ))
        .unwrap();
        Build::compile(source, &config).unwrap();
        let mut bad = config.clone();
        bad.sqlstate = Some("NEXT".into());
        assert!(Build::compile(source, &bad).is_err());
        bad = config.clone();
        bad.sqlstate = Some("MISSING".into());
        assert!(Build::compile(source, &bad).is_err());
        assert!(
            Build::compile(
                &source.replace("DeltaNull int(5)", "DeltaNull ind"),
                &config
            )
            .is_err()
        );
        assert!(Build::compile(&source.replace("into :Next;", "into :State;"), &config).is_err());
    }
    #[test]
    fn nullable_mapping_requires_distinct_typed_indicator_members() {
        let source = include_str!("../../source_tools/tests/record_programs/nullable_scan.rpgle");
        let config = Config::decode(include_bytes!(
            "../../source_tools/tests/record_programs/nullable_scan.json"
        ))
        .unwrap();
        let b = Build::compile(source, &config).unwrap();
        let binding = b.files()[0].binding();
        assert_eq!(
            binding.record().null_indicators(),
            &BTreeMap::from([("AMOUNT".into(), "AMOUNT_NULL".into())])
        );
        assert!(
            Build::compile(
                &source.replace("AMOUNT_NULL int(5)", "AMOUNT_NULL ind"),
                &config
            )
            .is_err()
        );
        for (field, indicator) in [
            ("UNKNOWN", "AMOUNT_NULL"),
            ("AMOUNT", "AMOUNT"),
            ("AMOUNT", "MISSING"),
        ] {
            let mut bad = config.clone();
            bad.files[0].nulls = BTreeMap::from([(field.into(), indicator.into())]);
            assert!(Build::compile(source, &bad).is_err(), "{field}/{indicator}");
        }
        let mut nullable_key = config.clone();
        nullable_key.files[0].nulls = BTreeMap::from([("ID".into(), "AMOUNT_NULL".into())]);
        assert!(Build::compile(source, &nullable_key).is_ok());
        let mut bad = config.clone();
        bad.files[0].nulls.clear();
        assert!(Build::compile(source, &bad).is_err());
        let raw = binding
            .record()
            .binding()
            .encode(&BTreeMap::from([
                ("DEPT".into(), "A".into()),
                ("ID".into(), "1".into()),
                ("AMOUNT".into(), "1.00".into()),
            ]))
            .unwrap();
        assert!(crate::io::InputFile::from_records(binding, &[raw]).is_err());
        let frame = b
            .io_metadata()
            .unwrap()
            .host_frame(&BTreeMap::new())
            .unwrap();
        assert!(frame.encode_record(binding.record()).is_err());
    }
}
