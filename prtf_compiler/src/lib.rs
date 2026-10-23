//! An explicit DDS/PRTF subset and a pure Linux/400 text report planner.
//!
//! This crate performs no I/O and does not create catalog objects or spool files.
//! See docs/architecture/D07AL-prtf-layout.md for the supported source and limits.

mod decimal;
mod logical;
pub use logical::DecimalType;
mod parser;
mod render;

use std::collections::BTreeMap;
use std::fmt;

pub use parser::parse;
pub use render::{Page, PageSize, Report, ReportPlan, SumBinding, render};

pub type Values = BTreeMap<String, String>;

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
            "PRTF line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderError(pub String);

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataType {
    Character { length: usize },
    Decimal { precision: u32, scale: u32 },
    Constant(String),
    PageNumber,
}

impl DataType {
    /// Reserved text width, including a possible minus sign and decimal point.
    pub(crate) fn width(&self) -> usize {
        match self {
            Self::Character { length } => *length,
            Self::Decimal { precision, scale } => {
                ((*precision - *scale).max(1) + *scale + u32::from(*scale > 0) + 1) as usize
            }
            Self::Constant(text) => text.len(),
            Self::PageNumber => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    name: Option<String>,
    line: usize,
    column: usize,
    kind: DataType,
}

impl Field {
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn line(&self) -> usize {
        self.line
    }
    pub fn column(&self) -> usize {
        self.column
    }
    pub fn kind(&self) -> &DataType {
        &self.kind
    }
    pub fn width(&self) -> usize {
        self.kind.width()
    }
    /// Validate a named field's logical text value, shared by report and form APIs.
    pub fn validate_value(&self, value: &str) -> Result<(), RenderError> {
        match self.kind {
            DataType::Character { length } => {
                if value.len() > length || !value.bytes().all(|b| (32..=126).contains(&b)) {
                    return Err(RenderError(format!(
                        "Expected printable ASCII fitting {length} columns; no truncation"
                    )));
                }
            }
            DataType::Decimal { precision, scale } => {
                decimal::decode(value, precision, scale)?;
            }
            _ => {
                return Err(RenderError(
                    "Generated fields do not accept input values".into(),
                ));
            }
        }
        Ok(())
    }
    /// Exact scaled coefficient, using this validated field's precision/scale.
    pub fn decimal_value(&self, value: &str) -> Result<i128, RenderError> {
        let DataType::Decimal { precision, scale } = self.kind else {
            return Err(RenderError("Field is not decimal".into()));
        };
        decimal::decode(value, precision, scale)
    }
    /// Convert a scaled coefficient without rounding or exceeding this field.
    pub fn decimal_text(&self, coefficient: i128) -> Result<String, RenderError> {
        let DataType::Decimal { scale, .. } = self.kind else {
            return Err(RenderError("Field is not decimal".into()));
        };
        let text = decimal::encode(coefficient, scale);
        self.validate_value(&text)?;
        Ok(text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFormat {
    fields: Vec<Field>,
}

impl RecordFormat {
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
    pub fn height(&self) -> usize {
        self.fields.iter().map(|f| f.line).max().unwrap_or(0)
    }
    pub fn width(&self) -> usize {
        self.fields
            .iter()
            .map(|f| f.column - 1 + f.kind.width())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterFile {
    formats: BTreeMap<String, RecordFormat>,
}

impl PrinterFile {
    pub fn formats(&self) -> &BTreeMap<String, RecordFormat> {
        &self.formats
    }
}
