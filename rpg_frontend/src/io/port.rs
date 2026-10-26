//! Typed record execution over an explicitly borrowed caller port. No snapshot,
//! connection, SQL, transaction cleanup or assumption of a persistent provider.
use super::*;

#[derive(Clone)]
pub struct File {
    binding: FileBinding,
    update: bool,
}
impl File {
    pub fn binding(&self) -> &FileBinding {
        &self.binding
    }
    pub fn update(&self) -> bool {
        self.update
    }
}
pub struct Request<'a> {
    pub file: &'a str,
    pub operation: Operation,
    pub keys: &'a [String],
    pub record: Option<&'a [u8]>,
}
pub struct Reply {
    pub status: FileStatus,
    pub record: Option<Vec<u8>>,
}
/// Implemented by the trusted caller: owned handles, same existing transaction
/// and exact field/key contracts. No default success or implicit retry/cleanup.
pub trait Port {
    fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic>;
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Diagnostic>;
    /// A malformed acknowledgement after dispatch has unknown effects.
    fn reject_uncertain(&mut self);
}
pub struct RecordProgram {
    metadata: InputSession,
    files: Vec<File>,
}
impl IoProgram {
    /// Bind schemas without reading/copying a file. Complete statement validation
    /// precedes any port operation. SETLL needs a richer positioning status and
    /// is rejected rather than emulated by a consuming/locking extra read.
    pub fn bind_port(&self, bindings: Vec<FileBinding>) -> Result<RecordProgram, Diagnostic> {
        self.bind_port_profile(bindings, false)
    }
    fn bind_port_profile(
        &self,
        bindings: Vec<FileBinding>,
        sql: bool,
    ) -> Result<RecordProgram, Diagnostic> {
        if let Some(i) = instructions(&self.program)
            .into_iter()
            .find(|i| i.op == Operation::Setll)
        {
            return Err(fail(
                i.span,
                "Borrowed record profile does not implement SETLL status; no I/O sent",
            ));
        }
        if let Some(i) = crate::sql::instructions(&self.program)
            .first()
            .filter(|_| !sql)
        {
            return Err(fail(
                i.span(),
                "EXEC SQL inside this record body requires the combined profile; caller SQL remains explicit",
            ));
        }
        let inputs = bindings
            .iter()
            .map(|b| InputFile::from_records(b, &[]))
            .collect::<Result<Vec<_>, _>>()?;
        let metadata = self.bind_inputs(inputs)?;
        let files = bindings
            .into_iter()
            .map(|binding| {
                let usage = self.program.files[&binding.file].usage;
                File {
                    binding,
                    update: usage.output || usage.update || usage.delete,
                }
            })
            .collect();
        Ok(RecordProgram { metadata, files })
    }
}
impl RecordProgram {
    pub fn files(&self) -> &[File] {
        &self.files
    }
    pub fn host_frame(&self, inputs: &BTreeMap<String, String>) -> Result<HostFrame, Diagnostic> {
        self.metadata.host_frame(inputs)
    }
    fn borrowed<'a>(&self, port: &'a mut dyn Port) -> Result<Borrowed<'a>, Diagnostic> {
        let statuses = port.prepare(&self.files)?;
        let mut inputs = self.metadata.files.clone();
        if statuses.len() != inputs.0.len() || inputs.0.keys().any(|n| !statuses.contains_key(n)) {
            port.reject_uncertain();
            return Err(fail(
                Span::START,
                "Record port returned a different file set",
            ));
        }
        for (name, file) in &mut inputs.0 {
            file.status = statuses[name];
        }
        Ok(Borrowed { inputs, port })
    }
    /// Executes actual RPG control flow; earlier effects are never rolled back by
    /// returning or dropping this borrowed view. Caller retains port/handles.
    pub fn execute(
        &self,
        frame: &mut HostFrame,
        port: &mut dyn Port,
        limits: crate::ExecutionLimits,
    ) -> Result<(), Diagnostic> {
        let mut borrowed = self.borrowed(port)?;
        runtime::execute_input(&self.metadata.program, frame, limits, &mut borrowed)
    }
    pub fn execute_native(
        &self,
        native: &crate::native::NativeIoProgram,
        frame: &mut HostFrame,
        port: &mut dyn Port,
        limits: crate::ExecutionLimits,
    ) -> Result<(), Diagnostic> {
        native.validate_program(&IoProgram {
            program: self.metadata.program.clone(),
        })?;
        let mut borrowed = self.borrowed(port)?;
        native.execute(&self.metadata.program, frame, limits, &mut borrowed)
    }
}
struct Borrowed<'a> {
    inputs: Inputs,
    port: &'a mut dyn Port,
}
impl RecordFiles for Borrowed<'_> {
    fn statuses(&self) -> BTreeMap<String, FileStatus> {
        self.inputs.statuses()
    }
    fn status(&self, file: &str, status: Status) -> bool {
        self.inputs.status(file, status)
    }
    fn operate(
        &mut self,
        i: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
    ) -> Result<Option<Record>, Diagnostic> {
        let file = self
            .inputs
            .0
            .get(&i.file)
            .ok_or_else(|| fail(i.span, "Record port file absent"))?;
        if !file.usage.allows(i.op) || i.op == Operation::Setll {
            return Err(fail(
                i.span,
                "Operation not supported by bound record usage",
            ));
        }
        let search = keys
            .into_iter()
            .zip(&file.binding.keys)
            .map(|(v, (_, kind))| {
                let v = runtime::coerce(*kind, v, i.span)?;
                runtime::text(*kind, &v, i.span)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let bytes = if i.op.writes_record() {
            let (row, _) = file.checked_record(
                record.ok_or_else(|| fail(i.span, "Missing complete record"))?,
                i.span,
            )?;
            let values = row
                .into_iter()
                .map(|(n, v)| {
                    runtime::text(file.binding.record.fields[&n], &v, i.span).map(|v| (n, v))
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
            Some(
                file.binding
                    .record
                    .binding()
                    .encode(&values)
                    .map_err(|e| fail(i.span, e.to_string()))?,
            )
        } else {
            None
        };
        let reply = self.port.execute(Request {
            file: &i.file,
            operation: i.op,
            keys: &search,
            record: bytes.as_deref(),
        })?;
        let decoded = (|| {
            let expected = match i.op {
                Operation::Chain => reply.status.found,
                Operation::Read | Operation::Reade => !reply.status.eof,
                _ => false,
            };
            if reply.record.is_some() != expected {
                return Err(fail(
                    i.span,
                    "Record acknowledgement shape differs from status",
                ));
            }
            reply
                .record
                .as_ref()
                .map(|bytes| {
                    file.binding
                        .record
                        .binding()
                        .decode(bytes)
                        .map_err(|e| fail(i.span, e.to_string()))?
                        .into_iter()
                        .map(|(n, v)| {
                            runtime::input(file.binding.record.fields[&n], &v, i.span)
                                .map(|v| (n, v))
                        })
                        .collect::<Result<Record, _>>()
                })
                .transpose()
        })();
        match decoded {
            Ok(row) => {
                self.inputs
                    .0
                    .get_mut(&i.file)
                    .expect("validated file")
                    .status = reply.status;
                Ok(row)
            }
            Err(e) => {
                self.port.reject_uncertain();
                Err(e)
            }
        }
    }
}
#[cfg(test)]
mod tests;

pub mod combined;
