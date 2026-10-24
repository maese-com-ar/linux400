//! Compiled-file descriptions and catalog preflight, entirely in memory.
//! No object publication, runtime, job, filesystem, terminal or spool operations.
mod manifest;
mod reference;

pub use l400_format_bindings::{Kind, RecordBinding};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fmt,
};

pub const MAX_FILES: usize = 256;
pub const MAX_REFERENCES: usize = 256;
pub const MAX_MANIFEST_BYTES: usize = 262144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidName,
    InvalidSource,
    InvalidManifest,
    UnsupportedVersion,
    Capacity,
    DuplicateFile,
    MissingFile,
    WrongAttribute,
    MissingFormat,
    IncompatibleRecord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelError {
    pub code: ErrorCode,
    /// Zero-based dependency index when preflight fails, otherwise None.
    pub reference: Option<usize>,
    pub message: String,
}
impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.reference {
            Some(index) => write!(f, "Reference {index}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}
impl std::error::Error for ModelError {}
fn error(code: ErrorCode, message: impl Into<String>) -> ModelError {
    ModelError {
        code,
        reference: None,
        message: message.into(),
    }
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 10
        && value.as_bytes()[0].is_ascii_uppercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Exact logical *FILE name. No *LIBL, *CURLIB, paths or implicit job resolution.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileName {
    library: String,
    object: String,
}
impl FileName {
    pub fn new(library: &str, object: &str) -> Result<Self, ModelError> {
        if !name(library) || !name(object) {
            return Err(error(
                ErrorCode::InvalidName,
                "Library/file names require 1-10 A-Z/0-9/_ characters, starting with a letter",
            ));
        }
        Ok(Self {
            library: library.into(),
            object: object.into(),
        })
    }
    pub fn library(&self) -> &str {
        &self.library
    }
    pub fn object(&self) -> &str {
        &self.object
    }
}
impl fmt::Display for FileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.library, self.object)
    }
}

#[derive(Debug, Clone)]
enum Definition {
    Display(l400_dspf::DisplayFile),
    Printer(l400_prtf::PrinterFile),
}

/// A real parsed file, its source and the program-record contract of every format.
#[derive(Debug, Clone)]
pub struct CompiledFile {
    file: FileName,
    source: String,
    definition: Definition,
    records: BTreeMap<String, RecordBinding>,
}
impl CompiledFile {
    pub fn compile(file: FileName, kind: Kind, source: &str) -> Result<Self, ModelError> {
        if source.len() > 65536 {
            return Err(error(ErrorCode::Capacity, "DDS source exceeds 65536 bytes"));
        }
        let (definition, formats): (Definition, Vec<_>) = match kind {
            Kind::Display => {
                let model = l400_dspf::parse(source)
                    .map_err(|e| error(ErrorCode::InvalidSource, e.to_string()))?;
                let names = model.formats().keys().cloned().collect();
                (Definition::Display(model), names)
            }
            Kind::Printer => {
                let model = l400_prtf::parse(source)
                    .map_err(|e| error(ErrorCode::InvalidSource, e.to_string()))?;
                let names = model.formats().keys().cloned().collect();
                (Definition::Printer(model), names)
            }
        };
        let mut records = BTreeMap::new();
        for format in formats {
            let binding = RecordBinding::compile(kind, source, &format)
                .map_err(|e| error(ErrorCode::InvalidSource, format!("{file}/{format}: {e}")))?;
            records.insert(format, binding);
        }
        let compiled = Self {
            file,
            source: source.into(),
            definition,
            records,
        };
        if compiled.manifest().len() > MAX_MANIFEST_BYTES {
            return Err(error(
                ErrorCode::Capacity,
                "Compiled-file manifest exceeds 262144 bytes",
            ));
        }
        Ok(compiled)
    }
    pub fn file(&self) -> &FileName {
        &self.file
    }
    pub fn kind(&self) -> Kind {
        match self.definition {
            Definition::Display(_) => Kind::Display,
            Definition::Printer(_) => Kind::Printer,
        }
    }
    pub fn attribute(&self) -> &'static str {
        match self.kind() {
            Kind::Display => "DSPF",
            Kind::Printer => "PRTF",
        }
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn records(&self) -> &BTreeMap<String, RecordBinding> {
        &self.records
    }
    pub fn display(&self) -> Option<&l400_dspf::DisplayFile> {
        match &self.definition {
            Definition::Display(model) => Some(model),
            _ => None,
        }
    }
    pub fn printer(&self) -> Option<&l400_prtf::PrinterFile> {
        match &self.definition {
            Definition::Printer(model) => Some(model),
            _ => None,
        }
    }
    /// Pin the structural program-record interface, not screen coordinates.
    pub fn reference(&self, format: &str) -> Result<FormatReference, ModelError> {
        let record = self.records.get(format).ok_or_else(|| {
            error(
                ErrorCode::MissingFormat,
                format!("{}/{format}: format not found", self.file),
            )
        })?;
        Ok(FormatReference {
            file: self.file.clone(),
            kind: self.kind(),
            format: format.into(),
            signature: record.signature().into(),
            record_bytes: record.record_len(),
        })
    }
    fn dimensions(&self, format: &str) -> (usize, usize) {
        match &self.definition {
            Definition::Display(model) => {
                let f = &model.formats()[format];
                (f.height(), f.width())
            }
            Definition::Printer(model) => {
                let f = &model.formats()[format];
                (f.height(), f.width())
            }
        }
    }
}

/// A dependency produced from a successfully compiled file. It is data, not authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatReference {
    file: FileName,
    kind: Kind,
    format: String,
    signature: String,
    record_bytes: usize,
}
impl FormatReference {
    pub fn file(&self) -> &FileName {
        &self.file
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn format(&self) -> &str {
        &self.format
    }
    pub fn signature(&self) -> &str {
        &self.signature
    }
    pub fn record_bytes(&self) -> usize {
        self.record_bytes
    }
}

/// An isolated candidate catalog. *FILE identity is library/name; its DSPF/PRTF
/// attribute is checked after lookup and is not another namespace.
#[derive(Debug, Default)]
pub struct Catalog {
    files: BTreeMap<FileName, CompiledFile>,
}
#[derive(Debug)]
pub struct ResolvedFormat<'a> {
    pub file: &'a CompiledFile,
    pub record: &'a RecordBinding,
}
impl Catalog {
    pub fn new(files: impl IntoIterator<Item = CompiledFile>) -> Result<Self, ModelError> {
        let mut catalog = Self::default();
        for file in files {
            if catalog.files.len() == MAX_FILES {
                return Err(error(ErrorCode::Capacity, "Catalog exceeds 256 files"));
            }
            match catalog.files.entry(file.file.clone()) {
                Entry::Vacant(entry) => {
                    entry.insert(file);
                }
                Entry::Occupied(entry) => {
                    return Err(error(
                        ErrorCode::DuplicateFile,
                        format!("{}: duplicate *FILE name", entry.key()),
                    ));
                }
            }
        }
        Ok(catalog)
    }
    pub fn files(&self) -> &BTreeMap<FileName, CompiledFile> {
        &self.files
    }
    pub fn resolve(&self, reference: &FormatReference) -> Result<ResolvedFormat<'_>, ModelError> {
        let file = self.files.get(&reference.file).ok_or_else(|| {
            error(
                ErrorCode::MissingFile,
                format!("{}: *FILE not found", reference.file),
            )
        })?;
        if file.kind() != reference.kind {
            return Err(error(
                ErrorCode::WrongAttribute,
                format!(
                    "{}: DSPF/PRTF attribute does not match dependency",
                    reference.file
                ),
            ));
        }
        let record = file.records.get(&reference.format).ok_or_else(|| {
            error(
                ErrorCode::MissingFormat,
                format!("{}/{}: format not found", reference.file, reference.format),
            )
        })?;
        if record.record_len() != reference.record_bytes
            || record.signature() != reference.signature
        {
            return Err(error(
                ErrorCode::IncompatibleRecord,
                format!(
                    "{}/{}: compiled record contract has changed",
                    reference.file, reference.format
                ),
            ));
        }
        Ok(ResolvedFormat { file, record })
    }
    /// All references must resolve. No partial result or catalog mutation on error.
    pub fn preflight(
        &self,
        references: &[FormatReference],
    ) -> Result<Vec<ResolvedFormat<'_>>, ModelError> {
        if references.len() > MAX_REFERENCES {
            return Err(error(
                ErrorCode::Capacity,
                "Preflight exceeds 256 references",
            ));
        }
        references
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                self.resolve(reference).map_err(|mut e| {
                    e.reference = Some(index);
                    e
                })
            })
            .collect()
    }
}

#[cfg(feature = "program-config")]
pub mod program_config;
