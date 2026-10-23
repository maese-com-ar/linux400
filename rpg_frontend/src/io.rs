//! Explicit RPG input-file subset on validated L400TXT1 record snapshots.
//! This adapter performs actual typed key/position operations in memory; it is
//! separate from installed PF/LF storage, locks, SQL, jobs and catalog objects.
use crate::{
    Diagnostic, Expr, Program, RecordAdapter, Span, Statement, Type, Value, fail, normalize,
    parser, runtime, sql::HostFrame,
};
use l400_format_bindings::RecordBinding;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_FILES: usize = 16;
pub const MAX_RECORDS: usize = 4096;
pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct FileDeclaration {
    pub keyed: bool,
    pub span: Span,
}
#[derive(Debug, Clone, Copy)]
pub enum Status {
    Found,
    Equal,
    Eof,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    Chain,
    Setll,
    Read,
    Reade,
}
#[derive(Debug, Clone)]
pub(crate) struct InputOperation {
    pub op: Operation,
    pub file: String,
    pub key: Vec<Expr>,
    pub target: Option<String>,
    pub span: Span,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileStatus {
    pub found: bool,
    pub equal: bool,
    pub eof: bool,
}
#[derive(Debug, Clone)]
pub struct IoProgram {
    program: Program,
}
impl IoProgram {
    pub fn compile(source: &str) -> Result<Self, Diagnostic> {
        let program = parser::parse_input(source)?;
        if program.files.is_empty() {
            return Err(fail(
                Span::START,
                "Input program requires at least one DCL-F",
            ));
        }
        Ok(Self { program })
    }
    pub fn variables(&self) -> Vec<String> {
        self.program.variables()
    }
    pub fn files(&self) -> Vec<String> {
        self.program.files.keys().cloned().collect()
    }
    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        Ok(HostFrame::new(crate::Execution {
            symbols: self.program.symbols.clone(),
            values: runtime::initialize(&self.program, inputs)?,
        }))
    }
    pub fn bind_record(
        &self,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<RecordAdapter, Diagnostic> {
        self.program.bind_record(structure, binding)
    }
    /// L400TXT1 is the existing logical record codec, not a disk-file identity.
    pub fn bind_file(
        &self,
        file: &str,
        structure: &str,
        binding: &RecordBinding,
        keys: &[&str],
    ) -> Result<FileBinding, Diagnostic> {
        let file = simple(file)?;
        let decl = self
            .program
            .files
            .get(&file)
            .ok_or_else(|| fail(Span::START, "File is not declared"))?;
        let record = self.program.bind_record(structure, binding)?;
        if keys.len() > 16 || decl.keyed == keys.is_empty() {
            return Err(fail(
                decl.span,
                "KEYED requires 1..16 full key fields; unkeyed requires none",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut fields = vec![];
        for key in keys {
            let key = simple(key)?;
            if !seen.insert(key.clone()) {
                return Err(fail(decl.span, "Duplicate key field"));
            }
            let kind = *record
                .fields
                .get(&key)
                .ok_or_else(|| fail(decl.span, "Key field is not in the record layout"))?;
            fields.push((key, kind));
        }
        Ok(FileBinding {
            file,
            record,
            keys: fields,
        })
    }
    /// Validate the complete file set and all operation schemas before running
    /// any body, including operations in branches/procedures not yet reached.
    pub fn bind_inputs(&self, inputs: Vec<InputFile>) -> Result<InputSession, Diagnostic> {
        let mut files = BTreeMap::new();
        let mut bytes = 0usize;
        for input in inputs {
            bytes = bytes
                .checked_add(input.bytes)
                .ok_or_else(|| fail(Span::START, "Input size overflow"))?;
            if bytes > MAX_INPUT_BYTES {
                return Err(fail(Span::START, "Input snapshots exceed 16 MiB"));
            }
            let name = input.binding.file.clone();
            let decl = self
                .program
                .files
                .get(&name)
                .ok_or_else(|| fail(Span::START, "Input supplied for undeclared file"))?;
            input.binding.record.check(&self.program.symbols)?;
            if decl.keyed == input.binding.keys.is_empty() {
                return Err(fail(decl.span, "Input key layout differs from DCL-F"));
            }
            if files.insert(name, input).is_some() {
                return Err(fail(decl.span, "Duplicate input file"));
            }
        }
        if files.len() != self.program.files.len() {
            return Err(fail(
                Span::START,
                "Every DCL-F requires one bound input file",
            ));
        }
        validate_operations(&self.program, &self.program.body, &files)?;
        for p in &self.program.procedures {
            validate_operations(&self.program, &p.body, &files)?;
        }
        Ok(InputSession {
            program: self.program.clone(),
            files: Inputs(files),
        })
    }
    /// Native file I/O is a separate pending implementation; never omit it.
    pub fn emit_rust_module(&self) -> Result<String, Diagnostic> {
        self.program.emit_rust_module()
    }
}
fn simple(name: &str) -> Result<String, Diagnostic> {
    normalize(name)
        .filter(|n| !n.contains('.'))
        .ok_or_else(|| fail(Span::START, "Expected a simple file/field name"))
}

#[derive(Debug, Clone)]
pub struct FileBinding {
    file: String,
    record: RecordAdapter,
    keys: Vec<(String, Type)>,
}
impl FileBinding {
    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn record(&self) -> &RecordAdapter {
        &self.record
    }
    pub fn keys(&self) -> Vec<&str> {
        self.keys.iter().map(|(n, _)| n.as_str()).collect()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Character(String),
    Decimal(i128),
}
fn key(value: Value) -> Key {
    match value {
        Value::Text(v) => Key::Character(v),
        Value::Number(v) => Key::Decimal(v.coefficient),
        Value::Boolean(_) => unreachable!("Bound key type is CHAR/PACKED"),
    }
}

#[derive(Debug, Clone)]
pub struct InputFile {
    binding: FileBinding,
    rows: Vec<BTreeMap<String, Value>>,
    index: Vec<(Vec<Key>, usize)>,
    position: usize,
    status: FileStatus,
    reposition: bool,
    bytes: usize,
}
impl InputFile {
    pub fn from_records(binding: &FileBinding, records: &[Vec<u8>]) -> Result<Self, Diagnostic> {
        if records.len() > MAX_RECORDS {
            return Err(fail(Span::START, "Input file exceeds 4096 records"));
        }
        let mut bytes = 0usize;
        let mut rows = vec![];
        let mut index = vec![];
        for record in records {
            bytes = bytes
                .checked_add(record.len())
                .ok_or_else(|| fail(Span::START, "Input size overflow"))?;
            if bytes > MAX_INPUT_BYTES {
                return Err(fail(Span::START, "Input snapshot exceeds 16 MiB"));
            }
            let decoded = binding
                .record
                .binding()
                .decode(record)
                .map_err(|e| fail(Span::START, format!("{}: {e}", binding.file)))?;
            let row = decoded
                .into_iter()
                .map(|(n, text)| {
                    runtime::input(binding.record.fields[&n], &text, Span::START).map(|v| (n, v))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
            let keys = binding
                .keys
                .iter()
                .map(|(n, _)| key(row[n].clone()))
                .collect();
            index.push((keys, rows.len()));
            rows.push(row);
        }
        // Numeric keys compare scaled coefficients of the same declared type.
        // Input ordinal breaks duplicate-key ties deterministically.
        index.sort();
        Ok(Self {
            binding: binding.clone(),
            rows,
            index,
            position: 0,
            status: FileStatus::default(),
            reposition: false,
            bytes,
        })
    }
}
fn validate_operations(
    p: &Program,
    body: &[Statement],
    files: &BTreeMap<String, InputFile>,
) -> Result<(), Diagnostic> {
    for s in body {
        match s {
            Statement::Input(i) => {
                let binding = &files[&i.file].binding;
                if i.key.len()
                    != if i.op == Operation::Read {
                        0
                    } else {
                        binding.keys.len()
                    }
                {
                    return Err(fail(i.span, "Search requires the complete declared key"));
                }
                for (expr, (_, kind)) in i.key.iter().zip(&binding.keys) {
                    if expr.class != kind.class() {
                        return Err(fail(expr.span, "Search key type differs from bound field"));
                    }
                }
                if let Some(target) = &i.target {
                    p.bind_record(target, binding.record.binding())
                        .map_err(|e| fail(i.span, e.message))?;
                }
            }
            Statement::If { yes, no, .. } => {
                validate_operations(p, yes, files)?;
                validate_operations(p, no, files)?;
            }
            Statement::Loop { body, .. } => validate_operations(p, body, files)?,
            _ => (),
        }
    }
    Ok(())
}
pub struct InputSession {
    program: Program,
    files: Inputs,
}
impl InputSession {
    pub fn execute(&mut self, frame: &mut HostFrame) -> Result<(), Diagnostic> {
        self.execute_with_limits(frame, crate::ExecutionLimits::default())
    }
    pub fn execute_with_limits(
        &mut self,
        frame: &mut HostFrame,
        limits: crate::ExecutionLimits,
    ) -> Result<(), Diagnostic> {
        runtime::execute_input(&self.program, frame, limits, &mut self.files)
    }
    pub fn file_status(&self, file: &str) -> Result<FileStatus, Diagnostic> {
        let file = simple(file)?;
        self.files
            .0
            .get(&file)
            .map(|f| f.status)
            .ok_or_else(|| fail(Span::START, "Unknown input file"))
    }
    /// Explicit caller-owned snapshot reset; executing a body never rewinds it.
    pub fn rewind(&mut self, file: &str) -> Result<(), Diagnostic> {
        let file = simple(file)?;
        let f = self
            .files
            .0
            .get_mut(&file)
            .ok_or_else(|| fail(Span::START, "Unknown input file"))?;
        f.position = 0;
        f.reposition = false;
        f.status = FileStatus::default();
        Ok(())
    }
}
pub(crate) struct Inputs(BTreeMap<String, InputFile>);
impl Inputs {
    pub fn status(&self, file: &str, status: Status) -> bool {
        let s = self.0[file].status;
        match status {
            Status::Found => s.found,
            Status::Equal => s.equal,
            Status::Eof => s.eof,
        }
    }
    pub fn operate(
        &mut self,
        i: &InputOperation,
        values: Vec<Value>,
    ) -> Result<Option<BTreeMap<String, Value>>, Diagnostic> {
        let file = self
            .0
            .get_mut(&i.file)
            .ok_or_else(|| fail(i.span, "File input is not bound"))?;
        let search = values
            .into_iter()
            .zip(&file.binding.keys)
            .map(|(v, (_, kind))| runtime::coerce(*kind, v, i.span).map(key))
            .collect::<Result<Vec<_>, _>>()?;
        let lower = || file.index.partition_point(|(k, _)| k < &search);
        let row = match i.op {
            Operation::Setll => {
                let pos = lower();
                file.position = pos;
                file.status.found = pos < file.index.len();
                file.status.equal = file.index.get(pos).is_some_and(|(k, _)| *k == search);
                if file.status.found {
                    file.status.eof = false;
                    file.reposition = false;
                }
                return Ok(None);
            }
            Operation::Chain => {
                let pos = lower();
                let exists = file.index.get(pos).is_some_and(|(k, _)| *k == search);
                file.status.found = exists;
                if !exists {
                    file.reposition = true;
                    return Ok(None);
                }
                file.position = pos + 1;
                file.status.eof = false;
                file.reposition = false;
                file.index[pos].1
            }
            Operation::Read | Operation::Reade => {
                if file.reposition {
                    return Err(fail(
                        i.span,
                        "Reposition with successful CHAIN/SETLL after EOF or failed CHAIN",
                    ));
                }
                let next = file.index.get(file.position);
                if next.is_none()
                    || (i.op == Operation::Reade && next.is_some_and(|(k, _)| *k != search))
                {
                    file.status.eof = true;
                    file.reposition = true;
                    return Ok(None);
                }
                let row = next.expect("checked next record").1;
                file.position += 1;
                file.status.eof = false;
                row
            }
        };
        Ok(Some(file.rows[row].clone()))
    }
}
