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
/// Explicit nullable buffer. Bytes at NULL fields are not data; the receiver
/// must validate the mask and preserve those target fields before copy-out.
pub struct NullableRequest<'a> {
    pub request: Request<'a>,
    pub nulls: &'a BTreeSet<String>,
}
pub struct NullableReply {
    pub reply: Reply,
    pub nulls: BTreeSet<String>,
}
/// Additive capability: NULL key components have explicit positions. String
/// slots at those positions are not values and must never be sent as data.
pub struct NullableKeyRequest<'a> {
    pub request: Request<'a>,
    pub nulls: &'a BTreeSet<String>,
    pub key_nulls: &'a BTreeSet<usize>,
}
/// Implemented by the trusted caller: owned handles, same existing transaction
/// and exact field/key contracts. No default success or implicit retry/cleanup.
pub trait Port {
    fn prepare(&mut self, files: &[File]) -> Result<BTreeMap<String, FileStatus>, Diagnostic>;
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Diagnostic>;
    fn execute_nullable(&mut self, _q: NullableRequest<'_>) -> Result<NullableReply, Diagnostic> {
        Err(fail(
            Span::START,
            "Caller port lacks explicit nullable record support",
        ))
    }
    fn execute_nullable_keys(
        &mut self,
        _q: NullableKeyRequest<'_>,
    ) -> Result<NullableReply, Diagnostic> {
        Err(fail(
            Span::START,
            "Caller port lacks explicit nullable key support",
        ))
    }
    /// A malformed acknowledgement after dispatch has unknown effects.
    fn reject_uncertain(&mut self);
}
pub struct RecordProgram {
    metadata: InputSession,
    files: Vec<File>,
}
impl IoProgram {
    /// Bind schemas without reading/copying a file. Complete statement validation
    /// precedes any port operation. SETLL observes position without an extra read.
    pub fn bind_port(&self, bindings: Vec<FileBinding>) -> Result<RecordProgram, Diagnostic> {
        self.bind_port_profile(bindings, false)
    }
    fn bind_port_profile(
        &self,
        bindings: Vec<FileBinding>,
        sql: bool,
    ) -> Result<RecordProgram, Diagnostic> {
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

#[cfg(test)]
mod nullable_keys;
impl RecordFiles for Borrowed<'_> {
    fn statuses(&self) -> BTreeMap<String, FileStatus> {
        self.inputs.statuses()
    }
    fn status(&self, file: &str, status: Status) -> bool {
        self.inputs.status(file, status)
    }
    fn key_indicators(&self, i: &InputOperation) -> Result<SearchIndicators, Diagnostic> {
        self.inputs.key_indicators(i)
    }
    fn operate(
        &mut self,
        i: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
    ) -> Result<Option<Record>, Diagnostic> {
        self.operate_nullable_keys(i, keys, record, &BTreeSet::new())
    }
    fn operate_nullable_keys(
        &mut self,
        i: &InputOperation,
        keys: Vec<Value>,
        record: Option<Record>,
        key_nulls: &BTreeSet<usize>,
    ) -> Result<Option<Record>, Diagnostic> {
        let file = self
            .inputs
            .0
            .get(&i.file)
            .ok_or_else(|| fail(i.span, "Record port file absent"))?;
        if !file.usage.allows(i.op) {
            return Err(fail(
                i.span,
                "Operation not supported by bound record usage",
            ));
        }
        if key_nulls.iter().any(|&n| {
            n >= keys.len()
                || file
                    .binding
                    .keys
                    .get(n)
                    .is_none_or(|(field, _)| !file.binding.record.nulls.contains_key(field))
        }) {
            return Err(fail(
                i.span,
                "NULL search component is absent or not declared nullable; no I/O sent",
            ));
        }
        let search = keys
            .into_iter()
            .zip(&file.binding.keys)
            .enumerate()
            .map(|(index, (v, (_, kind)))| {
                if key_nulls.contains(&index) {
                    return Ok(String::new());
                }
                let v = runtime::coerce(*kind, v, i.span)?;
                runtime::text(*kind, &v, i.span)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut nulls = BTreeSet::new();
        let bytes = if i.op.writes_record() {
            let mut record = record.ok_or_else(|| fail(i.span, "Missing complete record"))?;
            for (field, indicator) in &file.binding.record.nulls {
                match record.remove(indicator) {
                    Some(Value::Number(n)) if n.scale == 0 && n.coefficient == 0 => (),
                    Some(Value::Number(n)) if n.scale == 0 && n.coefficient == -1 => {
                        nulls.insert(field.clone());
                    }
                    _ => {
                        return Err(fail(
                            i.span,
                            "Record NULL indicator requires exact -1 or0; no write sent",
                        ));
                    }
                }
            }
            let (row, _) = file.checked_record(record, i.span)?;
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
        let request = Request {
            file: &i.file,
            operation: i.op,
            keys: &search,
            record: bytes.as_deref(),
        };
        let nullable_search = i.op.uses_key()
            && file
                .binding
                .keys
                .iter()
                .take(i.key.len())
                .any(|(name, _)| file.binding.record.nulls.contains_key(name));
        let (reply, nulls) = if nullable_search {
            let r = self.port.execute_nullable_keys(NullableKeyRequest {
                request,
                nulls: &nulls,
                key_nulls,
            })?;
            (r.reply, r.nulls)
        } else if file.binding.record.nulls.is_empty() {
            (self.port.execute(request)?, BTreeSet::new())
        } else {
            let r = self.port.execute_nullable(NullableRequest {
                request,
                nulls: &nulls,
            })?;
            (r.reply, r.nulls)
        };
        let decoded = (|| {
            let expected = match i.op {
                Operation::Chain => reply.status.found,
                Operation::Read | Operation::Reade => !reply.status.eof,
                _ => false,
            };
            if reply.record.is_some() != expected
                || (!expected && !nulls.is_empty())
                || nulls
                    .iter()
                    .any(|n| !file.binding.record.nulls.contains_key(n))
            {
                return Err(fail(
                    i.span,
                    "Record acknowledgement shape differs from status",
                ));
            }
            reply
                .record
                .as_ref()
                .map(|bytes| {
                    let decoded = file
                        .binding
                        .record
                        .binding()
                        .decode(bytes)
                        .map_err(|e| fail(i.span, e.to_string()))?;
                    let mut row = decoded
                        .into_iter()
                        .filter(|(name, _)| !nulls.contains(name))
                        .map(|(n, v)| {
                            runtime::input(file.binding.record.fields[&n], &v, i.span)
                                .map(|v| (n, v))
                        })
                        .collect::<Result<Record, _>>()?;
                    for (field, indicator) in &file.binding.record.nulls {
                        row.insert(
                            indicator.clone(),
                            Value::Number(crate::Number {
                                coefficient: if nulls.contains(field) { -1 } else { 0 },
                                scale: 0,
                            }),
                        );
                    }
                    Ok(row)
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
