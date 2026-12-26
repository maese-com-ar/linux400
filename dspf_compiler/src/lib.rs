//! Pure DSPF model and screen images, without a terminal or runtime connection.
//! Source and event semantics are an explicit Linux/400 subset; see D07AM.

mod function_keys;
mod parser;
mod session;

pub use function_keys::{FunctionKey, FunctionKind, FunctionResponse};
pub use l400_prtf::{DataType, Values};
pub use parser::parse;
pub use session::{Event, FieldError, Frame, Outcome, Region, Session, Submission, Target};
use std::{collections::BTreeMap, fmt};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "DSPF line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}
impl std::error::Error for Diagnostic {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayError(pub String);
impl fmt::Display for DisplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DisplayError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Input,
    Output,
    Both,
}
impl Usage {
    pub fn editable(self) -> bool {
        self != Self::Output
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    raw: l400_prtf::Field,
    usage: Usage,
}
impl Field {
    pub fn name(&self) -> Option<&str> {
        self.raw.name()
    }
    pub fn line(&self) -> usize {
        self.raw.line()
    }
    pub fn column(&self) -> usize {
        self.raw.column()
    }
    pub fn width(&self) -> usize {
        self.raw.width()
    }
    pub fn kind(&self) -> &DataType {
        self.raw.kind()
    }
    pub fn usage(&self) -> Usage {
        self.usage
    }
    /// Validate a complete program-record value using the shared logical type.
    pub fn validate_value(&self, value: &str) -> Result<(), l400_prtf::RenderError> {
        self.raw.validate_value(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFormat {
    fields: Vec<Field>,
    height: usize,
    width: usize,
    function_keys: BTreeMap<u8, FunctionKey>,
}
impl RecordFormat {
    pub fn function_keys(&self) -> &BTreeMap<u8, FunctionKey> {
        &self.function_keys
    }
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
    pub fn height(&self) -> usize {
        self.height
    }
    pub fn width(&self) -> usize {
        self.width
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayFile {
    formats: BTreeMap<String, RecordFormat>,
}
impl DisplayFile {
    pub fn formats(&self) -> &BTreeMap<String, RecordFormat> {
        &self.formats
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenSize {
    lines: usize,
    columns: usize,
}
impl ScreenSize {
    pub fn new(lines: usize, columns: usize) -> Result<Self, DisplayError> {
        if !matches!((lines, columns), (24, 80) | (27, 132)) {
            return Err(DisplayError(
                "Supported screen sizes are 24x80 and 27x132".into(),
            ));
        }
        Ok(Self { lines, columns })
    }
    pub fn lines(self) -> usize {
        self.lines
    }
    pub fn columns(self) -> usize {
        self.columns
    }
}

#[derive(Debug, Clone)]
pub struct SubfilePlan {
    pub format: String,
    pub first_line: usize,
    pub page_size: usize,
    pub capacity: usize,
}

/// Layout policy of this API, not SFLCTL/SFLPAG/SFLSIZ or EXFMT emulation.
#[derive(Debug, Clone)]
pub struct DisplayPlan {
    pub size: ScreenSize,
    pub format: String,
    pub subfile: Option<SubfilePlan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub values: Values,
}
