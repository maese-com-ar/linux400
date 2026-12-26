use crate::{RenderError, decimal};

/// Bounded logical decimal descriptor shared by language and format adapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecimalType {
    precision: u32,
    scale: u32,
}
impl DecimalType {
    pub fn new(precision: u32, scale: u32) -> Result<Self, RenderError> {
        if precision == 0 || precision > 31 || scale > precision {
            return Err(RenderError(
                "Decimal requires precision 1-31 and scale 0-precision".into(),
            ));
        }
        Ok(Self { precision, scale })
    }
    pub fn precision(self) -> u32 {
        self.precision
    }
    pub fn scale(self) -> u32 {
        self.scale
    }
    pub fn decode(self, text: &str) -> Result<i128, RenderError> {
        decimal::decode(text, self.precision, self.scale)
    }
    pub fn encode(self, coefficient: i128) -> Result<String, RenderError> {
        let text = decimal::encode(coefficient, self.scale);
        self.decode(&text)?;
        Ok(text)
    }
}
