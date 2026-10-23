//! Reproducible record-binding inputs, independent of installed program metadata.
use crate::{Diagnostic, Program, RecordAdapter, Span, fail};
use l400_format_file::{Catalog, FileName, FormatReference, MAX_MANIFEST_BYTES};
use std::fmt::Write;
const VERSION: &str = "L400RPGRECORD1";
const PROFILE: &str = "RPG-FREE1-RECORDS1";
#[derive(Debug, Clone)]
pub struct Binding {
    pub structure: String,
    pub reference: FormatReference,
}
#[derive(Debug, Clone)]
pub struct RecordBuild {
    name: FileName,
    source: String,
    program: Program,
    input: Binding,
    output: Binding,
    input_adapter: RecordAdapter,
    output_adapter: RecordAdapter,
}
impl RecordBuild {
    /// Exact logical LIB/PGM label; no installed object/version identity is implied.
    pub fn compile(
        name: FileName,
        source: &str,
        input: Binding,
        output: Binding,
        catalog: &Catalog,
    ) -> Result<Self, Diagnostic> {
        let program = Program::compile(source)?;
        let adapter = |binding: &Binding| -> Result<RecordAdapter, Diagnostic> {
            let found = catalog
                .resolve(&binding.reference)
                .map_err(|e| fail(Span::START, e.to_string()))?;
            program.bind_record(&binding.structure, found.record)
        };
        let input_adapter = adapter(&input)?;
        let output_adapter = adapter(&output)?;
        let input = Binding {
            structure: input_adapter.structure().into(),
            ..input
        };
        let output = Binding {
            structure: output_adapter.structure().into(),
            ..output
        };
        let build = Self {
            name,
            source: source.into(),
            program,
            input,
            output,
            input_adapter,
            output_adapter,
        };
        if build.manifest().len() > MAX_MANIFEST_BYTES {
            return Err(fail(
                Span::START,
                "Record-build manifest exceeds262144 bytes",
            ));
        }
        Ok(build)
    }
    pub fn name(&self) -> &FileName {
        &self.name
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn program(&self) -> &Program {
        &self.program
    }
    pub fn input(&self) -> &Binding {
        &self.input
    }
    pub fn output(&self) -> &Binding {
        &self.output
    }
    pub fn input_adapter(&self) -> &RecordAdapter {
        &self.input_adapter
    }
    pub fn output_adapter(&self) -> &RecordAdapter {
        &self.output_adapter
    }
    pub fn header(&self, prefix: &str) -> Result<String, Diagnostic> {
        self.program
            .c_record_header(prefix, &self.input_adapter, &self.output_adapter)
    }
    pub fn rust_module(&self, prefix: &str) -> Result<String, Diagnostic> {
        self.program.emit_c_module(prefix)
    }
    /// Source plus exact ordered input/output references. No ELF or runtime state.
    pub fn manifest(&self) -> Vec<u8> {
        let mut out = format!(
            "{VERSION}\nPROGRAM {} {}\nTYPE *PGM\nPROFILE {PROFILE}\nSOURCE {}\n",
            self.name.library(),
            self.name.object(),
            self.source.len()
        );
        out.push_str(&self.source);
        out.push('\n');
        for (role, binding) in [("INPUT", &self.input), ("OUTPUT", &self.output)] {
            let reference = binding.reference.manifest();
            writeln!(out, "{role} {} {}", binding.structure, reference.len()).unwrap();
            out.push_str(std::str::from_utf8(&reference).expect("canonical ASCII reference"));
        }
        out.push_str("END\n");
        out.into_bytes()
    }
    /// Reparse the exact RPG source and resolve real current DDS contracts. Only
    /// fully validated models can generate native code; never use supplied offsets.
    pub fn from_manifest(input: &[u8], catalog: &Catalog) -> Result<Self, Diagnostic> {
        if input.len() > MAX_MANIFEST_BYTES {
            return Err(fail(
                Span::START,
                "Record-build manifest exceeds262144 bytes",
            ));
        }
        let invalid = || fail(Span::START, "Invalid/noncanonical record-build manifest");
        let text = std::str::from_utf8(input).map_err(|_| invalid())?;
        let mut cursor = Cursor { text };
        if cursor.line()? != VERSION {
            return Err(fail(Span::START, "Unsupported record-build version"));
        }
        let name = cursor
            .line()?
            .strip_prefix("PROGRAM ")
            .and_then(|s| s.split_once(' '))
            .ok_or_else(invalid)?;
        let name = FileName::new(name.0, name.1).map_err(|e| fail(Span::START, e.to_string()))?;
        if cursor.line()? != "TYPE *PGM" || cursor.line()? != format!("PROFILE {PROFILE}") {
            return Err(invalid());
        }
        let size = cursor
            .line()?
            .strip_prefix("SOURCE ")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= 65536)
            .ok_or_else(invalid)?;
        let source = cursor.take(size)?;
        if cursor.take(1)? != "\n" {
            return Err(invalid());
        }
        let mut slot = |role: &str| -> Result<Binding, Diagnostic> {
            let parts = cursor.line()?.split(' ').collect::<Vec<_>>();
            if parts.len() != 3 || parts[0] != role {
                return Err(invalid());
            }
            let structure = parts[1].to_string();
            let size = parts[2]
                .parse::<usize>()
                .ok()
                .filter(|n| *n <= MAX_MANIFEST_BYTES)
                .ok_or_else(invalid)?;
            let reference = catalog
                .reference_from_manifest(cursor.take(size)?.as_bytes())
                .map_err(|e| fail(Span::START, format!("{role}: {e}")))?;
            Ok(Binding {
                structure,
                reference,
            })
        };
        let input_binding = slot("INPUT")?;
        let output_binding = slot("OUTPUT")?;
        if cursor.text != "END\n" {
            return Err(invalid());
        }
        let build = Self::compile(name, source, input_binding, output_binding, catalog)?;
        if build.manifest() != input {
            return Err(invalid());
        }
        Ok(build)
    }
}
pub(crate) struct Cursor<'a> {
    pub(crate) text: &'a str,
}
impl<'a> Cursor<'a> {
    pub(crate) fn line(&mut self) -> Result<&'a str, Diagnostic> {
        let (line, rest) = self
            .text
            .split_once('\n')
            .ok_or_else(|| fail(Span::START, "Incomplete record-build header"))?;
        self.text = rest;
        Ok(line)
    }
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a str, Diagnostic> {
        let value = self
            .text
            .get(..n)
            .ok_or_else(|| fail(Span::START, "Incomplete record-build payload/text boundary"))?;
        self.text = &self.text[n..];
        Ok(value)
    }
}
