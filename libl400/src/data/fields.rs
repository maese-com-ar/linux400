use super::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Values = BTreeMap<String, Option<String>>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum FieldType {
    Char(u32),
    Decimal { precision: u16, scale: u16 },
    Int64,
    Date,
    Time,
    Timestamp,
}
impl FieldType {
    /// Existing logical limits, independent of SQL type spelling.
    /// A provider may reject additional unsupported cases, never silently narrow them.
    pub fn validate(&self) -> Result<()> {
        let valid = match self {
            Self::Char(length) => (1..=1_048_576).contains(length),
            Self::Decimal { precision, scale } => {
                (1..=63).contains(precision) && scale <= precision
            }
            _ => true,
        };
        if valid {
            Ok(())
        } else {
            Err(Error::Invalid(
                "Invalid field precision, scale or length".into(),
            ))
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub kind: FieldType,
    pub nullable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logical_limits_preserve_full_decimal_and_character_ranges() {
        for kind in [
            FieldType::Char(1),
            FieldType::Char(1_048_576),
            FieldType::Decimal {
                precision: 63,
                scale: 63,
            },
            FieldType::Decimal {
                precision: 1,
                scale: 0,
            },
            FieldType::Int64,
            FieldType::Date,
            FieldType::Time,
            FieldType::Timestamp,
        ] {
            kind.validate().unwrap();
        }
        for kind in [
            FieldType::Char(0),
            FieldType::Char(1_048_577),
            FieldType::Decimal {
                precision: 0,
                scale: 0,
            },
            FieldType::Decimal {
                precision: 64,
                scale: 0,
            },
            FieldType::Decimal {
                precision: 2,
                scale: 3,
            },
        ] {
            assert_eq!(
                kind.validate().unwrap_err().to_string(),
                "Invalid field precision, scale or length"
            );
        }
    }
    #[test]
    fn catalog_json_and_null_empty_exact_values_remain_unchanged() {
        let json =
            r#"{"name":"AMOUNT","kind":{"Decimal":{"precision":63,"scale":20}},"nullable":true}"#;
        let field: Field = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&field).unwrap(), json);
        let values: Values = BTreeMap::from([
            ("NULL".into(), None),
            ("EMPTY".into(), Some(String::new())),
            (
                "DEC".into(),
                Some("-999999999999999999999999999999.00000000000000000001".into()),
            ),
        ]);
        assert_eq!(
            serde_json::from_str::<Values>(&serde_json::to_string(&values).unwrap()).unwrap(),
            values
        );
        // Compatibility aliases are the same types, not conversions with rounding.
        let old: crate::postgres::Field = field.clone();
        assert_eq!(old, field);
        let old: crate::postgres::Values = values.clone();
        assert_eq!(old, values);
    }
}
