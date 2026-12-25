//! L400TXT1 typed record buffers; no command, catalog, runtime or terminal I/O.
mod c_api;
mod c_source;
mod cobol_source;
pub mod response;

use l400_prtf::{DataType, Values};
use std::fmt;

pub use c_api::{CField, CRequest};
pub use c_source::validate_c_prefix;
pub use cobol_source::{CobolSources, validate_cobol_prefix};
pub use response::ResponseBinding;
pub use response::validation::ValidationBinding;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    InvalidArgument = 1,
    InvalidSource = 2,
    UnknownFormat = 3,
    Capacity = 4,
    InvalidRecord = 5,
    Internal = 6,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingError {
    pub status: Status,
    pub field: Option<usize>,
    pub message: String,
}
impl fmt::Display for BindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for BindingError {}
fn error(status: Status, message: impl Into<String>) -> BindingError {
    BindingError {
        status,
        field: None,
        message: message.into(),
    }
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Display = 1,
    Printer = 2,
}

#[derive(Debug, Clone)]
enum FieldSource {
    Display(l400_dspf::Field),
    Printer(l400_prtf::Field),
}
impl FieldSource {
    fn name(&self) -> &str {
        match self {
            Self::Display(f) => f.name(),
            Self::Printer(f) => f.name(),
        }
        .expect("only named fields are bound")
    }
    fn kind(&self) -> &DataType {
        match self {
            Self::Display(f) => f.kind(),
            Self::Printer(f) => f.kind(),
        }
    }
    fn width(&self) -> usize {
        match self {
            Self::Display(f) => f.width(),
            Self::Printer(f) => f.width(),
        }
    }
    fn usage(&self) -> u32 {
        match self {
            Self::Display(f) => match f.usage() {
                l400_dspf::Usage::Output => 0,
                l400_dspf::Usage::Input => 1,
                l400_dspf::Usage::Both => 2,
            },
            Self::Printer(_) => 0,
        }
    }
    fn validate(&self, text: &str) -> Result<(), String> {
        match self {
            Self::Display(f) => f.validate_value(text),
            Self::Printer(f) => f.validate_value(text),
        }
        .map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct FieldBinding {
    source: FieldSource,
    offset: usize,
}
impl FieldBinding {
    pub fn name(&self) -> &str {
        self.source.name()
    }
    pub fn kind(&self) -> &DataType {
        self.source.kind()
    }
    pub fn width(&self) -> usize {
        self.source.width()
    }
    /// Offset of the little-endian u16 length prefix, not of the value bytes.
    pub fn offset(&self) -> usize {
        self.offset
    }
    pub fn usage(&self) -> u32 {
        self.source.usage()
    }
}

#[derive(Debug, Clone)]
pub struct RecordBinding {
    signature: String,
    fields: Vec<FieldBinding>,
    record_len: usize,
}
impl RecordBinding {
    pub fn compile(kind: Kind, source: &str, format: &str) -> Result<Self, BindingError> {
        if source.len() > 65536 || format.is_empty() || format.len() > 10 || !format.is_ascii() {
            return Err(error(
                Status::InvalidArgument,
                "Source/name exceeds the bounded binding contract",
            ));
        }
        let fields = match kind {
            Kind::Display => {
                let definition = l400_dspf::parse(source)
                    .map_err(|e| error(Status::InvalidSource, e.to_string()))?;
                definition
                    .formats()
                    .get(format)
                    .ok_or_else(|| error(Status::UnknownFormat, "Unknown display format"))?
                    .fields()
                    .iter()
                    .filter(|f| f.name().is_some())
                    .cloned()
                    .map(FieldSource::Display)
                    .collect::<Vec<_>>()
            }
            Kind::Printer => {
                let definition = l400_prtf::parse(source)
                    .map_err(|e| error(Status::InvalidSource, e.to_string()))?;
                definition
                    .formats()
                    .get(format)
                    .ok_or_else(|| error(Status::UnknownFormat, "Unknown printer format"))?
                    .fields()
                    .iter()
                    .filter(|f| f.name().is_some())
                    .cloned()
                    .map(FieldSource::Printer)
                    .collect::<Vec<_>>()
            }
        };
        let mut signature = format!("L400TXT1|{}|{format}", kind as u32);
        let mut relative = 0;
        for field in &fields {
            let (tag, p, s) = match field.kind() {
                DataType::Character { .. } => ("A", 0, 0),
                DataType::Decimal { precision, scale } => ("D", *precision, *scale),
                _ => unreachable!("generated fields excluded"),
            };
            signature.push_str(&format!(
                "|{}:{tag}:{}:{p}:{s}:{}:{relative}",
                field.name(),
                field.width(),
                field.usage()
            ));
            relative += 2 + field.width();
        }
        if signature.len() > u16::MAX as usize {
            return Err(error(
                Status::Capacity,
                "Schema signature exceeds u16 length",
            ));
        }
        let header_len = 6 + signature.len();
        let record_len = header_len + relative;
        if record_len > 65535 {
            return Err(error(Status::Capacity, "Record buffer exceeds 65535 bytes"));
        }
        let mut offset = header_len;
        let fields = fields
            .into_iter()
            .map(|source| {
                let field = FieldBinding { offset, source };
                offset += 2 + field.width();
                field
            })
            .collect();
        Ok(Self {
            signature,
            fields,
            record_len,
        })
    }
    pub fn fields(&self) -> &[FieldBinding] {
        &self.fields
    }
    pub fn signature(&self) -> &str {
        &self.signature
    }
    pub fn record_len(&self) -> usize {
        self.record_len
    }
    /// Prepare a buffer for a caller to fill; empty decimal slots are not values.
    pub fn initialize(&self) -> Vec<u8> {
        let mut output = vec![0; self.record_len];
        output[..4].copy_from_slice(b"L4T1");
        output[4..6].copy_from_slice(&(self.signature.len() as u16).to_le_bytes());
        output[6..6 + self.signature.len()].copy_from_slice(self.signature.as_bytes());
        output
    }
    pub fn encode(&self, values: &Values) -> Result<Vec<u8>, BindingError> {
        if values.len() != self.fields.len()
            || self.fields.iter().any(|f| !values.contains_key(f.name()))
        {
            return Err(error(
                Status::InvalidRecord,
                "Missing or extra record fields",
            ));
        }
        for (index, field) in self.fields.iter().enumerate() {
            field
                .source
                .validate(&values[field.name()])
                .map_err(|message| BindingError {
                    status: Status::InvalidRecord,
                    field: Some(index),
                    message: format!("{}: {message}", field.name()),
                })?;
        }
        let mut output = self.initialize();
        for field in &self.fields {
            let value = values[field.name()].as_bytes();
            output[field.offset..field.offset + 2]
                .copy_from_slice(&(value.len() as u16).to_le_bytes());
            output[field.offset + 2..field.offset + 2 + value.len()].copy_from_slice(value);
        }
        Ok(output)
    }
    /// Capacity and complete input are checked before modifying the destination.
    pub fn encode_into(
        &self,
        values: &Values,
        destination: &mut [u8],
    ) -> Result<usize, BindingError> {
        if destination.len() < self.record_len {
            return Err(error(
                Status::Capacity,
                "Record buffer capacity is insufficient",
            ));
        }
        let encoded = self.encode(values)?;
        destination[..encoded.len()].copy_from_slice(&encoded);
        Ok(encoded.len())
    }
    pub fn decode(&self, input: &[u8]) -> Result<Values, BindingError> {
        let header_len = 6 + self.signature.len();
        if input.len() != self.record_len
            || input[..4] != *b"L4T1"
            || u16::from_le_bytes([input[4], input[5]]) as usize != self.signature.len()
            || input[6..header_len] != *self.signature.as_bytes()
        {
            return Err(error(
                Status::InvalidRecord,
                "Record length, version or compiled schema does not match",
            ));
        }
        let mut values = Values::new();
        for (index, field) in self.fields.iter().enumerate() {
            let fail = |message: &str| BindingError {
                status: Status::InvalidRecord,
                field: Some(index),
                message: format!("{}: {message}", field.name()),
            };
            let len = u16::from_le_bytes([input[field.offset], input[field.offset + 1]]) as usize;
            if len > field.width() {
                return Err(fail("Value length exceeds its slot"));
            }
            let slot = &input[field.offset + 2..field.offset + 2 + field.width()];
            if slot[len..].iter().any(|b| *b != 0) {
                return Err(fail("Unused slot bytes must be zero"));
            }
            let text = std::str::from_utf8(&slot[..len]).map_err(|_| fail("Value is not text"))?;
            field.source.validate(text).map_err(|m| fail(&m))?;
            values.insert(field.name().into(), text.into());
        }
        Ok(values)
    }
}
