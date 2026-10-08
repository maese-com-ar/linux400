//! Fixed-column DDS data definitions. Unsupported constructs are diagnosed.
use crate::postgres::{Field, FieldType};
use std::collections::BTreeMap;

#[derive(Debug, thiserror::Error)]
#[error("DDS line {line}, column {column}: {message}")]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

fn error(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line,
        column,
        message: message.into(),
    }
}

#[derive(Debug, Default)]
pub struct Definition {
    pub format: String,
    pub fields: Vec<Field>,
    pub field_text: BTreeMap<String, String>,
    pub text: Option<String>,
    pub base: Option<String>,
    pub keys: Vec<String>,
    pub descending: Vec<String>,
    pub unique: bool,
    temporal_formats: std::collections::BTreeSet<String>,
}

#[derive(Clone, Copy)]
enum Level {
    File,
    Record,
    Field(usize),
    Key,
}

fn name(value: &str, line: usize, column: usize) -> Result<String, Diagnostic> {
    let value = value.trim().to_ascii_uppercase();
    if value.is_empty()
        || value.len() > 10
        || !value.as_bytes()[0].is_ascii_alphabetic()
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(error(
            line,
            column,
            "Name requires 1–10 ASCII letters, digits or underscores, beginning with a letter",
        ));
    }
    Ok(value)
}

fn keywords(
    definition: &mut Definition,
    level: Level,
    source: &str,
    line: usize,
) -> Result<(), Diagnostic> {
    let tokens = crate::cl::tokenize(source).map_err(|e| error(line, 45 + e.offset, e.message))?;
    for token in tokens {
        let parameter =
            crate::cl::named_argument(&token).map_err(|e| error(line, 45 + e.offset, e.message))?;
        match (level, token.as_str(), parameter) {
            (Level::File, "UNIQUE", None) if !definition.unique => definition.unique = true,
            (Level::Key, "DESCEND", None) => {
                let key = definition.keys.last().expect("key level").clone();
                if definition.descending.contains(&key) {
                    return Err(error(line, 45, "Duplicate DESCEND"));
                }
                definition.descending.push(key);
            }
            (Level::Field(index), _, Some((key, value)))
                if (key == "DATFMT" && definition.fields[index].kind == FieldType::Date
                    || key == "TIMFMT" && definition.fields[index].kind == FieldType::Time)
                    && value == "*ISO" =>
            {
                if !definition
                    .temporal_formats
                    .insert(definition.fields[index].name.clone())
                {
                    return Err(error(line, 45, "Duplicate temporal format"));
                }
            }
            (Level::Field(index), "ALWNULL", None) if !definition.fields[index].nullable => {
                definition.fields[index].nullable = true
            }
            (Level::Record, _, Some((key, value)))
                if key == "PFILE" && definition.base.is_none() =>
            {
                let parts = value
                    .split('/')
                    .map(|part| name(part, line, 45))
                    .collect::<Result<Vec<_>, _>>()?;
                if parts.len() > 2 {
                    return Err(error(line, 45, "PFILE requires one file"));
                }
                definition.base = Some(parts.join("/"));
            }
            (Level::Record | Level::Field(_), _, Some((key, value))) if key == "TEXT" => {
                if !value.starts_with('\'') || !value.ends_with('\'') {
                    return Err(error(line, 45, "TEXT requires a quoted literal"));
                }
                let text = crate::cl::decode_value(&value);
                if text == value {
                    return Err(error(line, 45, "TEXT requires one quoted literal"));
                }
                if text.len() > 256 {
                    return Err(error(line, 45, "TEXT exceeds 256 UTF-8 bytes"));
                }
                let previous = match level {
                    Level::Record => definition.text.replace(text),
                    Level::Field(i) => definition
                        .field_text
                        .insert(definition.fields[i].name.clone(), text),
                    _ => unreachable!(),
                };
                if previous.is_some() {
                    return Err(error(line, 45, "Duplicate TEXT"));
                }
            }
            _ => {
                return Err(error(
                    line,
                    45,
                    format!("Unsupported or duplicate keyword at this level: {token}"),
                ));
            }
        }
    }
    Ok(())
}

pub fn parse(source: &str) -> Result<Definition, Diagnostic> {
    if source.len() > 65536 {
        return Err(error(1, 1, "Source exceeds 65536 bytes"));
    }
    let mut definition = Definition::default();
    let mut level = Level::File;
    for (index, line) in source.lines().enumerate() {
        let number = index + 1;
        if line.len() > 1024 || line.contains(['\t', '\0']) {
            return Err(error(
                number,
                1,
                "Invalid control character or line exceeding 1024 bytes",
            ));
        }
        if line.trim().is_empty() {
            continue;
        }
        let padded = format!("{line:<44}");
        let bytes = padded.as_bytes();
        if bytes[5] != b'A' || !bytes[..5].iter().all(|b| b.is_ascii_digit() || *b == b' ') {
            return Err(error(number, 6, "DDS specification requires A in column 6"));
        }
        if bytes[6] == b'*' {
            continue;
        }
        if !bytes[..44].is_ascii() {
            return Err(error(number, 1, "Positional entries require ASCII"));
        }
        if bytes[6..16].iter().any(|b| *b != b' ') || bytes[17] != b' ' {
            return Err(error(
                number,
                7,
                "Conditioning and reserved positions are not supported",
            ));
        }
        if bytes[28] != b' ' || bytes[37..44].iter().any(|b| *b != b' ') {
            return Err(error(
                number,
                29,
                "Reference, usage and reserved entries are not supported",
            ));
        }
        let field_name = padded[18..28].trim();
        match bytes[16] {
            b'R' => {
                if !definition.format.is_empty() {
                    return Err(error(number, 17, "Only one record format is supported"));
                }
                if !padded[29..37].trim().is_empty() {
                    return Err(error(
                        number,
                        30,
                        "Record format cannot declare field length or type",
                    ));
                }
                definition.format = name(field_name, number, 19)?;
                level = Level::Record;
            }
            b'K' => {
                if definition.format.is_empty() || !padded[29..37].trim().is_empty() {
                    return Err(error(
                        number,
                        17,
                        "Key requires a record format and no field type",
                    ));
                }
                let key = name(field_name, number, 19)?;
                if definition.keys.contains(&key) {
                    return Err(error(number, 19, "Duplicate key field"));
                }
                definition.keys.push(key);
                level = Level::Key;
            }
            b' ' if !field_name.is_empty() => {
                if definition.format.is_empty() || matches!(level, Level::Key) {
                    return Err(error(
                        number,
                        19,
                        "Field must follow the record format and precede keys",
                    ));
                }
                if definition.base.is_some() {
                    return Err(error(
                        number,
                        19,
                        "LF field projection and overrides are not supported",
                    ));
                }
                let field_name = name(field_name, number, 19)?;
                if definition.fields.iter().any(|f| f.name == field_name)
                    || definition.fields.len() >= 256
                {
                    return Err(error(number, 19, "Duplicate field or field limit exceeded"));
                }
                let temporal = matches!(bytes[34], b'L' | b'T' | b'Z');
                if temporal
                    && (!padded[29..34].trim().is_empty() || !padded[35..37].trim().is_empty())
                {
                    return Err(error(
                        number,
                        30,
                        "Temporal fields require blank length and decimal positions",
                    ));
                }
                let length = if temporal { "0" } else { padded[29..34].trim() }
                    .parse::<u32>()
                    .map_err(|_| error(number, 30, "Invalid field length"))?;
                let decimals = padded[35..37].trim();
                let kind = match bytes[34] {
                    b'L' => FieldType::Date,
                    b'T' => FieldType::Time,
                    b'Z' => FieldType::Timestamp,
                    b'A' | b' ' if decimals.is_empty() && (1..=32766).contains(&length) => {
                        FieldType::Char(length)
                    }
                    b'P' | b'S' | b' ' if (1..=63).contains(&length) => {
                        let scale = decimals
                            .parse::<u16>()
                            .map_err(|_| error(number, 36, "Decimal positions are required"))?;
                        if scale > length as u16 {
                            return Err(error(number, 36, "Scale exceeds precision"));
                        }
                        FieldType::Decimal {
                            precision: length as u16,
                            scale,
                        }
                    }
                    _ => {
                        return Err(error(
                            number,
                            35,
                            "Unsupported data type or length; expected A, P, S, L, T or Z",
                        ));
                    }
                };
                definition.fields.push(Field {
                    name: field_name,
                    kind,
                    nullable: false,
                });
                level = Level::Field(definition.fields.len() - 1);
            }
            b' ' => {
                if !padded[29..37].trim().is_empty() {
                    return Err(error(
                        number,
                        30,
                        "Continuation cannot declare field length or type",
                    ));
                }
            }
            _ => return Err(error(number, 17, "Unsupported specification type")),
        }
        keywords(&mut definition, level, &padded[44..], number)?;
    }
    if definition.format.is_empty() {
        return Err(error(1, 17, "Record format required"));
    }
    if definition.base.is_none() && definition.fields.is_empty() {
        return Err(error(1, 19, "PF requires fields"));
    }
    if definition.base.is_some() && (definition.unique || definition.keys.is_empty()) {
        return Err(error(
            1,
            45,
            "LF requires keys; UNIQUE on LF is not supported",
        ));
    }
    if definition.unique && definition.keys.is_empty() {
        return Err(error(1, 45, "UNIQUE requires keys"));
    }
    if definition.base.is_none()
        && definition
            .keys
            .iter()
            .any(|k| !definition.fields.iter().any(|f| &f.name == k))
    {
        return Err(error(1, 19, "Key refers to an undefined field"));
    }
    Ok(definition)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(
        kind: char,
        name: &str,
        length: &str,
        datatype: char,
        scale: &str,
        keyword: &str,
    ) -> String {
        format!(
            "     A          {kind} {name:<10} {length:>5}{datatype}{scale:>2}       {keyword}\n"
        )
    }
    #[test]
    fn physical_fields_keys_nulls_and_continuation_text() {
        let source = line(' ', "", "", ' ', "", "UNIQUE")
            + &line('R', "ORDERS", "", ' ', "", "TEXT('Orders')")
            + &line(' ', "ID", "10", 'A', "", "TEXT('Customer''s ID')")
            + &line(' ', "TOTAL", "17", 'P', "2", "ALWNULL")
            + &line(' ', "", "", ' ', "", "TEXT('Importe á')")
            + &line('K', "ID", "", ' ', "", "");
        let d = parse(&source).unwrap();
        assert!(d.unique && d.fields[1].nullable);
        assert_eq!(d.field_text["ID"], "Customer's ID");
        assert_eq!(d.field_text["TOTAL"], "Importe á");
        assert_eq!(
            d.fields[1].kind,
            FieldType::Decimal {
                precision: 17,
                scale: 2
            }
        );
    }
    #[test]
    fn logical_file_inherits_from_one_physical_file() {
        let d = parse(
            &(line('R', "ORDERS", "", ' ', "", "PFILE(QGPL/ORDERS)")
                + &line('K', "ID", "", ' ', "", "")),
        )
        .unwrap();
        assert_eq!(d.base.as_deref(), Some("QGPL/ORDERS"));
        assert!(d.fields.is_empty());
    }
    #[test]
    fn unsupported_definitions_have_source_locations() {
        for suffix in [
            line(' ', "FIELD", "10", 'B', "0", ""),
            line(' ', "FIELD", "10", 'A', "", "REFFLD(OTHER)"),
            line('S', "FIELD", "", ' ', "", "COMP(EQ 1)"),
        ] {
            let error = parse(&(line('R', "REC", "", ' ', "", "") + &suffix)).unwrap_err();
            assert_eq!(error.line, 2);
            assert!(error.column >= 17);
        }
        assert!(parse("     A\tR REC").is_err());
        assert!(parse(&" ".repeat(65537)).is_err());
        let record = line('R', "REC", "", ' ', "", "");
        assert!(
            parse(&(record + &line(' ', "FIELD", "10", 'A', "", "TEXT('one' 'two')"))).is_err()
        );
    }
    #[test]
    fn duplicate_fields_keys_and_invalid_decimal_are_rejected() {
        let record = line('R', "REC", "", ' ', "", "");
        let field = line(' ', "ID", "4", 'A', "", "");
        let key = line('K', "ID", "", ' ', "", "");
        for source in [
            record.clone() + &field + &field,
            record.clone() + &field + &key + &key,
            record.clone() + &line(' ', "AMOUNT", "2", 'P', "3", ""),
            record + &field + &line('K', "ABSENT", "", ' ', "", ""),
        ] {
            assert!(parse(&source).is_err());
        }
    }
}
