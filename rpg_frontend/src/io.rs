//! Explicit RPG record I/O on validated in-process L400TXT1 records.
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
pub(crate) type Record = BTreeMap<String, Value>;

pub const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct FileDeclaration {
    pub keyed: bool,
    pub usage: Usage,
    pub span: Span,
}
#[derive(Debug, Clone, Copy)]
pub enum Status {
    Found,
    Equal,
    Eof,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Chain,
    Setll,
    Read,
    Reade,
    Write,
    Update,
    Delete,
}
impl Operation {
    pub fn uses_key(self) -> bool {
        matches!(self, Self::Chain | Self::Setll | Self::Reade)
    }
    pub fn writes_record(self) -> bool {
        matches!(self, Self::Write | Self::Update)
    }
    pub fn mutates(self) -> bool {
        matches!(self, Self::Write | Self::Update | Self::Delete)
    }
}
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Usage {
    input: bool,
    output: bool,
    update: bool,
    delete: bool,
}
impl Usage {
    pub fn add(&mut self, mode: &str, at: Span) -> Result<(), Diagnostic> {
        let flag = match mode {
            "INPUT" => &mut self.input,
            "OUTPUT" => &mut self.output,
            "UPDATE" => &mut self.update,
            "DELETE" => &mut self.delete,
            _ => return Err(fail(at, "USAGE supports *INPUT/*OUTPUT/*UPDATE/*DELETE")),
        };
        if *flag {
            return Err(fail(at, "Duplicate USAGE mode"));
        }
        *flag = true;
        Ok(())
    }
    pub fn allows(self, op: Operation) -> bool {
        match op {
            Operation::Write => self.output,
            Operation::Update => self.update,
            Operation::Delete => self.delete,
            _ => self.input || self.update || self.delete,
        }
    }
}
#[derive(Debug, Clone)]
pub(crate) struct InputOperation {
    pub op: Operation,
    pub file: String,
    pub key: Vec<Expr>,
    pub target: Option<String>,
    /// Lexical DS owner; None is a global buffer, not an inferred caller scope.
    pub target_scope: Option<String>,
    pub span: Span,
    pub file_span: Span,
    pub target_span: Option<Span>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileStatus {
    pub found: bool,
    pub equal: bool,
    pub eof: bool,
}
#[derive(Debug, Clone)]
pub struct IoProgram {
    pub(crate) program: Program,
}
impl IoProgram {
    pub fn debug_sites(&self) -> Vec<crate::debug::Site> {
        self.program.debug_sites()
    }
    /// Direct typed source occurrences only; no SQL/record dispatch or execution.
    pub fn cross_reference(&self) -> Result<crate::xref::Index, Diagnostic> {
        self.program.cross_reference()
    }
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
        self.bind_file_scoped(file, None, structure, binding, keys)
    }
    /// Explicit schema prototype in one lexical procedure, or the global scope.
    /// This creates metadata only; local buffers are initialized by each call.
    pub fn bind_file_scoped(
        &self,
        file: &str,
        procedure: Option<&str>,
        structure: &str,
        binding: &RecordBinding,
        keys: &[&str],
    ) -> Result<FileBinding, Diagnostic> {
        self.bind_nullable_file(file, procedure, structure, binding, keys, &BTreeMap::new())
    }
    pub(crate) fn bind_nullable_file(
        &self,
        file: &str,
        procedure: Option<&str>,
        structure: &str,
        binding: &RecordBinding,
        keys: &[&str],
        nulls: &BTreeMap<String, String>,
    ) -> Result<FileBinding, Diagnostic> {
        let file = simple(file)?;
        let procedure = procedure.map(simple).transpose()?;
        let decl = self
            .program
            .files
            .get(&file)
            .ok_or_else(|| fail(Span::START, "File is not declared"))?;
        let record = self.program.bind_nullable_record_in_scope(
            procedure.as_deref(),
            structure,
            binding,
            nulls,
        )?;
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
            procedure,
            record,
            keys: fields,
        })
    }
    /// Validate the complete file set and all operation schemas before running
    /// any body, including operations in branches/procedures not yet reached.
    pub fn bind_inputs(&self, inputs: Vec<InputFile>) -> Result<InputSession, Diagnostic> {
        let mut files = BTreeMap::new();
        let mut bytes = 0usize;
        for mut input in inputs {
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
            input.binding.record.check(
                self.program
                    .record_symbols(input.binding.procedure.as_deref())?,
            )?;
            if decl.keyed == input.binding.keys.is_empty() {
                return Err(fail(decl.span, "Input key layout differs from DCL-F"));
            }
            input.usage = decl.usage;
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
        let mut operands = NullableOperands::new();
        for file in files.values() {
            add_operands(
                &mut operands,
                file.binding.procedure.as_deref(),
                &file.binding.record,
            )?;
        }
        collect_nullable_targets(&self.program, &self.program.body, &files, &mut operands)?;
        for proc in &self.program.procedures {
            collect_nullable_targets(&self.program, &proc.body, &files, &mut operands)?;
        }
        let mut indicators = SearchMap::new();
        validate_operations(
            &self.program,
            &self.program.body,
            &files,
            None,
            &operands,
            &mut indicators,
        )?;
        for proc in &self.program.procedures {
            validate_operations(
                &self.program,
                &proc.body,
                &files,
                Some(&proc.name),
                &operands,
                &mut indicators,
            )?;
        }
        Ok(InputSession {
            program: self.program.clone(),
            files: Inputs(files, indicators),
        })
    }
    /// Lower typed RPG control flow to Rust against the same in-memory records.
    pub fn emit_rust_module(&self) -> Result<String, Diagnostic> {
        crate::rust_backend::emit_io(&self.program)
    }
    pub(crate) fn native_contract(&self) -> String {
        format!("RPG-FREE1-NATIVE-IO-2\n{:?}", self.program)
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
    procedure: Option<String>,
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
    /// Lexical owner of the schema prototype, independent of file position/state.
    pub fn procedure(&self) -> Option<&str> {
        self.procedure.as_deref()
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

#[derive(Debug, Clone, Default)]
enum Position {
    #[default]
    Start,
    Lower(Vec<Key>),
    After((Vec<Key>, u64)),
}
#[derive(Debug, Clone)]
pub struct InputFile {
    binding: FileBinding,
    rows: BTreeMap<u64, Record>,
    index: Vec<(Vec<Key>, u64)>,
    position: Position,
    current: Option<u64>,
    next_id: u64,
    usage: Usage,
    status: FileStatus,
    reposition: bool,
    bytes: usize,
}
impl InputFile {
    pub fn from_records(binding: &FileBinding, records: &[Vec<u8>]) -> Result<Self, Diagnostic> {
        if !binding.record.nulls.is_empty() && !records.is_empty() {
            return Err(fail(
                Span::START,
                "Nullable records require an explicit mask port, not a plain snapshot",
            ));
        }
        if records.len() > MAX_RECORDS {
            return Err(fail(Span::START, "Input file exceeds 4096 records"));
        }
        let mut bytes = 0usize;
        let mut rows = BTreeMap::new();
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
            let id = rows.len() as u64;
            index.push((keys, id));
            rows.insert(id, row);
        }
        // Numeric keys compare scaled coefficients of the same declared type.
        // Input ordinal breaks duplicate-key ties deterministically.
        index.sort();
        Ok(Self {
            binding: binding.clone(),
            rows,
            index,
            position: Position::Start,
            current: None,
            next_id: records.len() as u64,
            usage: Usage::default(),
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
    procedure: Option<&str>,
    operands: &NullableOperands,
    indicators: &mut SearchMap,
) -> Result<(), Diagnostic> {
    for s in body {
        match s {
            Statement::Input(i) => {
                let binding = &files[&i.file].binding;
                if !p.files[&i.file].usage.allows(i.op) {
                    return Err(fail(i.span, "Operation is not allowed by DCL-F USAGE"));
                }
                let valid_key = if i.op.uses_key() {
                    !i.key.is_empty() && i.key.len() <= binding.keys.len()
                } else {
                    i.key.is_empty()
                };
                if !valid_key {
                    return Err(fail(
                        i.span,
                        "Search requires a nonempty leading prefix of the declared key",
                    ));
                }
                for (expr, (_, kind)) in i.key.iter().zip(&binding.keys) {
                    if expr.class != kind.class() {
                        return Err(fail(expr.span, "Search key type differs from bound field"));
                    }
                }
                indicators.insert(
                    (i.span.line, i.span.column),
                    (
                        procedure.map(str::to_string),
                        search_indicators(i, operands, procedure)?,
                    ),
                );
                if let Some(target) = &i.target {
                    p.bind_nullable_record_in_scope(
                        i.target_scope.as_deref(),
                        target,
                        binding.record.binding(),
                        &binding.record.nulls,
                    )
                    .map_err(|e| fail(i.span, e.message))?;
                }
            }
            Statement::If { yes, no, .. } => {
                validate_operations(p, yes, files, procedure, operands, indicators)?;
                validate_operations(p, no, files, procedure, operands, indicators)?;
            }
            Statement::Loop { body, .. } => {
                validate_operations(p, body, files, procedure, operands, indicators)?
            }
            _ => (),
        }
    }
    Ok(())
}

// Precompute explicit nullable DS operands from prototypes and every validated
// record target, including local buffers, before any program statement runs.
// Names are qualified by lexical owner; NULL is never guessed from a value.
type NullableOperands = BTreeMap<(Option<String>, String), String>;
pub(crate) type SearchIndicators = (Option<String>, Vec<(usize, String)>);
type SearchMap = BTreeMap<(usize, usize), SearchIndicators>;
fn add_operands(
    map: &mut NullableOperands,
    scope: Option<&str>,
    record: &RecordAdapter,
) -> Result<(), Diagnostic> {
    for (field, indicator) in &record.nulls {
        let name = (
            scope.map(str::to_string),
            format!("{}.{field}", record.structure()),
        );
        let indicator = format!("{}.{indicator}", record.structure());
        if map.get(&name).is_some_and(|old| old != &indicator) {
            return Err(fail(Span::START, "Ambiguous nullable operand mapping"));
        }
        map.insert(name, indicator);
    }
    Ok(())
}
fn collect_nullable_targets(
    p: &Program,
    body: &[Statement],
    files: &BTreeMap<String, InputFile>,
    operands: &mut NullableOperands,
) -> Result<(), Diagnostic> {
    for statement in body {
        match statement {
            Statement::Input(i) => {
                if let Some(target) = &i.target {
                    let record = &files[&i.file].binding.record;
                    let adapter = p.bind_nullable_record_in_scope(
                        i.target_scope.as_deref(),
                        target,
                        record.binding(),
                        &record.nulls,
                    )?;
                    add_operands(operands, i.target_scope.as_deref(), &adapter)?;
                }
            }
            Statement::If { yes, no, .. } => {
                collect_nullable_targets(p, yes, files, operands)?;
                collect_nullable_targets(p, no, files, operands)?;
            }
            Statement::Loop { body, .. } => collect_nullable_targets(p, body, files, operands)?,
            _ => (),
        }
    }
    Ok(())
}
fn mapped_indicator<'a>(
    name: &str,
    map: &'a NullableOperands,
    scope: Option<&str>,
) -> Option<&'a String> {
    map.get(&(scope.map(str::to_string), name.to_string()))
        .or_else(|| map.get(&(None, name.to_string())))
}
fn has_nullable_operand(expr: &Expr, map: &NullableOperands, scope: Option<&str>) -> bool {
    use crate::ExprKind;
    match &expr.kind {
        ExprKind::Variable(name) => mapped_indicator(name, map, scope).is_some(),
        ExprKind::Unary(_, value) => has_nullable_operand(value, map, scope),
        ExprKind::Binary(_, a, b) => {
            has_nullable_operand(a, map, scope) || has_nullable_operand(b, map, scope)
        }
        ExprKind::Call { args, .. } => args.iter().any(|arg| has_nullable_operand(arg, map, scope)),
        _ => false,
    }
}
fn search_indicators(
    i: &InputOperation,
    map: &NullableOperands,
    scope: Option<&str>,
) -> Result<Vec<(usize, String)>, Diagnostic> {
    let mut result = vec![];
    for (index, expr) in i.key.iter().enumerate() {
        if let crate::ExprKind::Variable(name) = &expr.kind {
            if let Some(indicator) = mapped_indicator(name, map, scope) {
                result.push((index, indicator.clone()));
            }
        } else if has_nullable_operand(expr, map, scope) {
            return Err(fail(
                expr.span,
                "Nullable search operands must be bare mapped DS fields; NULL arithmetic/calls are unsupported",
            ));
        }
    }
    fn has_call(expr: &Expr) -> bool {
        match &expr.kind {
            crate::ExprKind::Call { .. } => true,
            crate::ExprKind::Unary(_, value) => has_call(value),
            crate::ExprKind::Binary(_, a, b) => has_call(a) || has_call(b),
            _ => false,
        }
    }
    if !result.is_empty() && i.key.iter().any(has_call) {
        return Err(fail(
            i.span,
            "Nullable key lists cannot mix procedure calls; operand/indicator snapshots must be stable",
        ));
    }
    Ok(result)
}
pub struct InputSession {
    program: Program,
    files: Inputs,
}
impl InputSession {
    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        Ok(HostFrame::new(crate::Execution {
            symbols: self.program.symbols.clone(),
            values: runtime::initialize(&self.program, inputs)?,
        }))
    }
    /// One cooperative interpreter invocation over these working records.
    /// Completed mutations stay in memory; ending a run neither rewinds nor rolls back.
    pub fn debug(
        &mut self,
        frame: &mut HostFrame,
        options: &crate::debug::Options,
        handler: impl FnMut(&crate::debug::Stop) -> crate::debug::Command,
    ) -> Result<crate::debug::Report, Diagnostic> {
        crate::debug::input_session(&self.program, frame, &mut self.files, options, handler)
    }
    pub fn file_statuses(&self) -> BTreeMap<String, FileStatus> {
        self.files.statuses()
    }
    pub(crate) fn inputs_for(&mut self, program: &Program) -> Result<&mut Inputs, Diagnostic> {
        if format!("{:?}", self.program) != format!("{program:?}") {
            return Err(fail(Span::START, "Record session and SQL program differ"));
        }
        Ok(&mut self.files)
    }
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
    /// Execute a generated/compiled body against these same working records.
    /// This does not open, install or persist a PF/LF.
    pub fn execute_native(
        &mut self,
        native: &crate::native::NativeIoProgram,
        frame: &mut HostFrame,
    ) -> Result<(), Diagnostic> {
        self.execute_native_with_limits(native, frame, crate::ExecutionLimits::default())
    }
    pub fn execute_native_with_limits(
        &mut self,
        native: &crate::native::NativeIoProgram,
        frame: &mut HostFrame,
        limits: crate::ExecutionLimits,
    ) -> Result<(), Diagnostic> {
        native.execute(&self.program, frame, limits, &mut self.files)
    }
    pub fn file_status(&self, file: &str) -> Result<FileStatus, Diagnostic> {
        let file = simple(file)?;
        self.files
            .0
            .get(&file)
            .map(|f| f.status)
            .ok_or_else(|| fail(Span::START, "Unknown input file"))
    }
    /// Export owned validated buffers in current access-path order. No disk write.
    pub fn records(&self, file: &str) -> Result<Vec<Vec<u8>>, Diagnostic> {
        let file = simple(file)?;
        self.files
            .0
            .get(&file)
            .ok_or_else(|| fail(Span::START, "Unknown record file"))?
            .records()
    }
    /// Explicit caller-owned snapshot reset; executing a body never rewinds it.
    pub fn rewind(&mut self, file: &str) -> Result<(), Diagnostic> {
        let file = simple(file)?;
        let f = self
            .files
            .0
            .get_mut(&file)
            .ok_or_else(|| fail(Span::START, "Unknown input file"))?;
        f.position = Position::Start;
        f.current = None;
        f.reposition = false;
        f.status = FileStatus::default();
        Ok(())
    }
}
#[derive(Clone)]
pub(crate) struct Inputs(BTreeMap<String, InputFile>, SearchMap);
impl Inputs {
    pub fn statuses(&self) -> BTreeMap<String, FileStatus> {
        self.0
            .iter()
            .map(|(name, f)| (name.clone(), f.status))
            .collect()
    }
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
        record: Option<Record>,
    ) -> Result<Option<Record>, Diagnostic> {
        let total = self
            .0
            .values()
            .try_fold(0usize, |sum, file| sum.checked_add(file.bytes))
            .ok_or_else(|| fail(i.span, "Record size overflow"))?;
        let file = self
            .0
            .get_mut(&i.file)
            .ok_or_else(|| fail(i.span, "File input is not bound"))?;
        if !file.usage.allows(i.op) {
            return Err(fail(i.span, "Operation is not allowed by DCL-F USAGE"));
        }
        if i.op.mutates() {
            file.mutate(i, record, total)?;
            return Ok(None);
        }
        let search = values
            .into_iter()
            .zip(&file.binding.keys)
            .map(|(v, (_, kind))| runtime::coerce(*kind, v, i.span).map(key))
            .collect::<Result<Vec<_>, _>>()?;
        let row = match i.op {
            Operation::Setll => {
                let pos = file.index.partition_point(|(k, _)| k < &search);
                file.current = None;
                file.position = Position::Lower(search.clone());
                file.status.found = pos < file.index.len();
                file.status.equal = file
                    .index
                    .get(pos)
                    .is_some_and(|(k, _)| k.starts_with(&search));
                if file.status.found {
                    file.status.eof = false;
                    file.reposition = false;
                }
                return Ok(None);
            }
            Operation::Chain => {
                let pos = file.index.partition_point(|(k, _)| k < &search);
                let exists = file
                    .index
                    .get(pos)
                    .is_some_and(|(k, _)| k.starts_with(&search));
                file.status.found = exists;
                if !exists {
                    file.current = None;
                    file.reposition = true;
                    return Ok(None);
                }
                let entry = file.index[pos].clone();
                file.current = Some(entry.1);
                file.position = Position::After(entry.clone());
                file.status.eof = false;
                file.reposition = false;
                entry.1
            }
            Operation::Read | Operation::Reade => {
                if file.reposition {
                    return Err(fail(
                        i.span,
                        "Reposition with successful CHAIN/SETLL after EOF or failed CHAIN",
                    ));
                }
                let pos = match &file.position {
                    Position::Start => 0,
                    Position::Lower(key) => file.index.partition_point(|(k, _)| k < key),
                    Position::After(entry) => file.index.partition_point(|e| e <= entry),
                };
                let next = file.index.get(pos);
                if next.is_none()
                    || (i.op == Operation::Reade
                        && next.is_some_and(|(k, _)| !k.starts_with(&search)))
                {
                    file.current = None;
                    file.status.eof = true;
                    file.reposition = true;
                    return Ok(None);
                }
                let entry = next.expect("checked next record").clone();
                file.current = Some(entry.1);
                file.position = Position::After(entry.clone());
                file.status.eof = false;
                entry.1
            }
            _ => unreachable!("Mutations dispatched above"),
        };
        Ok(Some(file.rows[&row].clone()))
    }
}
impl InputFile {
    fn checked_record(&self, record: Record, at: Span) -> Result<(Record, Vec<Key>), Diagnostic> {
        if record.len() != self.binding.record.fields.len() {
            return Err(fail(at, "Record must contain the complete bound schema"));
        }
        let mut checked = Record::new();
        let mut text = BTreeMap::new();
        for (name, kind) in &self.binding.record.fields {
            let value = record
                .get(name)
                .ok_or_else(|| fail(at, format!("Missing record field {name}")))?;
            let value = runtime::coerce(*kind, value.clone(), at)?;
            text.insert(name.clone(), runtime::text(*kind, &value, at)?);
            checked.insert(name.clone(), value);
        }
        // Validate every field through the same wire codec before any row/index
        // or bookkeeping changes; a key-valid but malformed payload cannot commit.
        self.binding
            .record
            .binding()
            .encode(&text)
            .map_err(|e| fail(at, e.to_string()))?;
        let keys = self
            .binding
            .keys
            .iter()
            .map(|(n, _)| key(checked[n].clone()))
            .collect();
        Ok((checked, keys))
    }
    fn mutate(
        &mut self,
        i: &InputOperation,
        record: Option<Record>,
        total: usize,
    ) -> Result<(), Diagnostic> {
        let id = if i.op == Operation::Write {
            self.next_id
        } else {
            self.current
                .filter(|id| self.rows.contains_key(id))
                .ok_or_else(|| {
                    fail(
                        i.span,
                        "UPDATE/DELETE requires a fresh successful read of the current record",
                    )
                })?
        };
        if i.op == Operation::Write && self.rows.len() >= MAX_RECORDS {
            return Err(fail(i.span, "File exceeds 4096 live records"));
        }
        if i.op == Operation::Write && self.rows.contains_key(&id) {
            return Err(fail(i.span, "Record identity is already in use"));
        }
        let next_id = if i.op == Operation::Write {
            self.next_id
                .checked_add(1)
                .ok_or_else(|| fail(i.span, "Record identity capacity exhausted"))?
        } else {
            self.next_id
        };
        let staged = if i.op.writes_record() {
            Some(self.checked_record(
                record.ok_or_else(|| fail(i.span, "Mutation requires a complete record"))?,
                i.span,
            )?)
        } else {
            if record.is_some() {
                return Err(fail(
                    i.span,
                    "DELETE current does not accept a record payload",
                ));
            }
            None
        };
        let size = self.binding.record.binding().record_len();
        let bytes = match i.op {
            Operation::Write => self.bytes.checked_add(size),
            Operation::Delete => self.bytes.checked_sub(size),
            _ => Some(self.bytes),
        }
        .ok_or_else(|| fail(i.span, "Record byte accounting overflow"))?;
        let total = total
            .checked_sub(self.bytes)
            .and_then(|v| v.checked_add(bytes))
            .ok_or_else(|| fail(i.span, "Record byte accounting overflow"))?;
        if total > MAX_INPUT_BYTES {
            return Err(fail(i.span, "Live records exceed 16 MiB across files"));
        }
        let mut index = self.index.clone();
        if i.op != Operation::Write {
            let pos = index
                .iter()
                .position(|(_, row)| *row == id)
                .ok_or_else(|| fail(i.span, "Current record is missing from its index"))?;
            index.remove(pos);
        }
        if let Some((_, keys)) = &staged {
            let entry = (keys.clone(), id);
            let pos = index.binary_search(&entry).unwrap_or_else(|pos| pos);
            index.insert(pos, entry);
        }
        // All Result-producing validation and index staging is complete. Commit
        // exactly this row and index; earlier RPG statements are not rolled back.
        match staged {
            Some((row, _)) => {
                self.rows.insert(id, row);
            }
            None => {
                self.rows.remove(&id);
            }
        }
        self.index = index;
        self.bytes = bytes;
        self.next_id = next_id;
        self.current = None;
        if i.op == Operation::Delete {
            self.status.found = true;
        }
        Ok(())
    }
    fn records(&self) -> Result<Vec<Vec<u8>>, Diagnostic> {
        self.index
            .iter()
            .map(|(_, id)| {
                let values = self.rows[id]
                    .iter()
                    .map(|(name, value)| {
                        runtime::text(self.binding.record.fields[name], value, Span::START)
                            .map(|v| (name.clone(), v))
                    })
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                self.binding
                    .record
                    .binding()
                    .encode(&values)
                    .map_err(|e| fail(Span::START, e.to_string()))
            })
            .collect()
    }
}

pub(crate) fn instructions(program: &Program) -> Vec<&InputOperation> {
    fn walk<'a>(body: &'a [Statement], out: &mut Vec<&'a InputOperation>) {
        for statement in body {
            match statement {
                Statement::Input(i) => out.push(i),
                Statement::If { yes, no, .. } => {
                    walk(yes, out);
                    walk(no, out);
                }
                Statement::Loop { body, .. } => walk(body, out),
                _ => (),
            }
        }
    }
    let mut out = vec![];
    walk(&program.body, &mut out);
    for procedure in &program.procedures {
        walk(&procedure.body, &mut out);
    }
    out
}

#[cfg(test)]
mod mutation_tests {
    use super::*;
    use l400_format_bindings::Kind;

    fn fixture(usage: &str) -> InputSession {
        let p=IoProgram::compile(&format!("**free\ndcl-f Orders keyed usage({usage});dcl-ds Row qualified;DEPT char(1);ID packed(5:0);AMOUNT packed(8:2);end-ds;chain ('A':1) Orders Row;")).unwrap();
        let layout = RecordBinding::compile(
            Kind::Printer,
            include_str!("../examples/record_input.dds"),
            "LINE",
        )
        .unwrap();
        let binding = p
            .bind_file("Orders", "Row", &layout, &["DEPT", "ID"])
            .unwrap();
        let bytes = layout
            .encode(&BTreeMap::from([
                ("DEPT".into(), "A".into()),
                ("ID".into(), "1".into()),
                ("AMOUNT".into(), "1.00".into()),
            ]))
            .unwrap();
        let mut s = p
            .bind_inputs(vec![InputFile::from_records(&binding, &[bytes]).unwrap()])
            .unwrap();
        let mut f = p.host_frame(&BTreeMap::new()).unwrap();
        s.execute(&mut f).unwrap();
        s
    }
    fn op(op: Operation) -> InputOperation {
        InputOperation {
            op,
            file: "ORDERS".into(),
            target_scope: None,
            key: vec![],
            target: if op.writes_record() {
                Some("ROW".into())
            } else {
                None
            },
            span: Span::START,
            file_span: Span::START,
            target_span: None,
        }
    }
    fn row() -> Record {
        BTreeMap::from([
            ("DEPT".into(), Value::Text("A".into())),
            (
                "ID".into(),
                Value::Number(crate::Number {
                    coefficient: 1,
                    scale: 0,
                }),
            ),
            (
                "AMOUNT".into(),
                Value::Number(crate::Number {
                    coefficient: 950,
                    scale: 2,
                }),
            ),
        ])
    }
    fn state(s: &InputSession) -> String {
        format!("{:?}", s.files.0)
    }

    #[test]
    fn invalid_rows_leave_data_index_cursor_eligibility_and_counters_unchanged() {
        let mut s = fixture("*UPDATE:*OUTPUT:*DELETE");
        let mut bad_key = row();
        bad_key.insert(
            "ID".into(),
            Value::Number(crate::Number {
                coefficient: 100000,
                scale: 0,
            }),
        );
        let mut bad_amount = row();
        bad_amount.insert("AMOUNT".into(), Value::Text("bad".into()));
        let mut missing = row();
        missing.remove("DEPT");
        let mut extra = row();
        extra.insert("EXTRA".into(), Value::Text("x".into()));
        let mut text_key = row();
        text_key.insert("DEPT".into(), Value::Text("AB".into()));
        let mut fractional_key = row();
        fractional_key.insert(
            "ID".into(),
            Value::Number(crate::Number {
                coefficient: 15,
                scale: 1,
            }),
        );
        for operation in [Operation::Write, Operation::Update] {
            for bad in [
                &bad_key,
                &bad_amount,
                &missing,
                &extra,
                &text_key,
                &fractional_key,
            ] {
                let before = state(&s);
                assert!(
                    s.files
                        .operate(&op(operation), vec![], Some(bad.clone()))
                        .is_err()
                );
                assert_eq!(state(&s), before);
            }
        }
        s.files
            .operate(&op(Operation::Update), vec![], Some(row()))
            .unwrap();
        let bytes = s.records("Orders").unwrap();
        assert_eq!(demo_layout().decode(&bytes[0]).unwrap()["AMOUNT"], "9.50");
    }
    fn demo_layout() -> RecordBinding {
        RecordBinding::compile(
            Kind::Printer,
            include_str!("../examples/record_input.dds"),
            "LINE",
        )
        .unwrap()
    }

    #[test]
    fn aggregate_capacity_failure_keeps_current_record_and_all_state() {
        let mut s = fixture("*UPDATE:*OUTPUT:*DELETE");
        let before = state(&s);
        let file = s.files.0.get_mut("ORDERS").unwrap();
        assert!(
            file.mutate(&op(Operation::Write), Some(row()), MAX_INPUT_BYTES)
                .is_err()
        );
        assert_eq!(state(&s), before);
        s.files
            .operate(&op(Operation::Delete), vec![], None)
            .unwrap();
        assert!(s.records("Orders").unwrap().is_empty());
    }
    #[test]
    fn operation_contract_is_checked_at_the_model_boundary() {
        let mut s = fixture("*INPUT");
        for operation in [Operation::Write, Operation::Update, Operation::Delete] {
            let before = state(&s);
            let record = operation.writes_record().then(row);
            assert!(s.files.operate(&op(operation), vec![], record).is_err());
            assert_eq!(state(&s), before);
        }
    }
}

/// Internal typed execution surface shared by snapshots and caller-owned ports.
pub(crate) trait RecordFiles {
    fn statuses(&self) -> BTreeMap<String, FileStatus>;
    fn status(&self, file: &str, status: Status) -> bool;
    fn key_indicators(&self, _i: &InputOperation) -> Result<SearchIndicators, Diagnostic> {
        Ok((None, vec![]))
    }
    fn operate(
        &mut self,
        instruction: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
    ) -> Result<Option<Record>, Diagnostic>;
    fn operate_nullable_keys(
        &mut self,
        i: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
        nulls: &BTreeSet<usize>,
    ) -> Result<Option<Record>, Diagnostic> {
        if !nulls.is_empty() {
            return Err(fail(
                i.span,
                "Nullable search keys require an explicit mask port",
            ));
        }
        self.operate(i, keys, record)
    }
}
impl RecordFiles for Inputs {
    fn statuses(&self) -> BTreeMap<String, FileStatus> {
        Inputs::statuses(self)
    }
    fn status(&self, file: &str, status: Status) -> bool {
        Inputs::status(self, file, status)
    }
    fn key_indicators(&self, i: &InputOperation) -> Result<SearchIndicators, Diagnostic> {
        self.1
            .get(&(i.span.line, i.span.column))
            .cloned()
            .ok_or_else(|| fail(i.span, "Record instruction is not bound"))
    }
    fn operate(
        &mut self,
        i: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
    ) -> Result<Option<Record>, Diagnostic> {
        Inputs::operate(self, i, keys, record)
    }
}
pub mod port;
