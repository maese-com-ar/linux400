use crate::{DataType, Diagnostic, Field, PrinterFile, RecordFormat};
use std::collections::BTreeMap;

fn error(line: usize, column: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line,
        column,
        message: message.into(),
    }
}

fn identifier(value: &str, line: usize, column: usize) -> Result<String, Diagnostic> {
    if value.is_empty()
        || value.len() > 10
        || !value.as_bytes()[0].is_ascii_uppercase()
        || !value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(error(
            line,
            column,
            "Name requires 1-10 A-Z/0-9/_ characters, starting with A-Z",
        ));
    }
    Ok(value.to_owned())
}

fn number(value: &str, max: usize, line: usize, column: usize) -> Result<usize, Diagnostic> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(error(
            line,
            column,
            "An explicit unsigned number is required",
        ));
    }
    value
        .parse::<usize>()
        .ok()
        .filter(|n| *n <= max)
        .ok_or_else(|| error(line, column, format!("Number exceeds {max}")))
}

fn position(value: &str, line: usize, column: usize) -> Result<usize, Diagnostic> {
    let n = number(value, 255, line, column)?;
    if n == 0 {
        return Err(error(line, column, "Position requires 1-255"));
    }
    Ok(n)
}

fn literal(text: &str, line: usize) -> Result<String, Diagnostic> {
    if !text.starts_with('\'') || !text.ends_with('\'') || text.len() < 2 {
        return Err(error(
            line,
            45,
            "Expected a quoted constant or PAGNBR; other keywords are unsupported",
        ));
    }
    let mut out = String::new();
    let mut chars = text[1..text.len() - 1].chars();
    while let Some(c) = chars.next() {
        if c == '\'' && chars.next() != Some('\'') {
            return Err(error(
                line,
                45,
                "A quote in a constant must be doubled; no trailing keywords",
            ));
        }
        out.push(c);
    }
    if out.is_empty() {
        return Err(error(line, 45, "Empty constants are unsupported"));
    }
    Ok(out)
}

/// Parse fixed columns only. Every non-comment entry must belong to this subset.
pub fn parse(source: &str) -> Result<PrinterFile, Diagnostic> {
    if source.len() > 65536 {
        return Err(error(1, 1, "Source exceeds 65536 bytes"));
    }
    let mut formats = BTreeMap::<String, RecordFormat>::new();
    let mut format_lines = BTreeMap::new();
    let mut current: Option<String> = None;
    for (index, original) in source.lines().enumerate() {
        let line = index + 1;
        // str::lines removes LF/CRLF; a remaining CR is an unsupported control.
        let text = original;
        if let Some(column) = text.bytes().position(|b| !(32..=126).contains(&b)) {
            return Err(error(
                line,
                column + 1,
                "Only printable ASCII and line endings are supported",
            ));
        }
        if text.len() > 132 {
            return Err(error(line, 133, "Line exceeds 132 columns"));
        }
        if text.trim().is_empty() {
            continue;
        }
        if text.len() < 6 || text.as_bytes()[5] != b'A' {
            return Err(error(line, 6, "DDS form type A is required"));
        }
        if !text[..5].bytes().all(|b| b == b' ' || b.is_ascii_digit()) {
            return Err(error(
                line,
                1,
                "Sequence columns accept only spaces and digits",
            ));
        }
        if text.as_bytes().get(6) == Some(&b'*') {
            continue;
        }
        let padded = format!("{text:<44}");
        if let Some(column) = (6..16)
            .chain([17, 28])
            .find(|i| padded.as_bytes()[*i] != b' ')
        {
            return Err(error(
                line,
                column + 1,
                "Conditioning, references and reserved columns are unsupported",
            ));
        }
        let name = padded[18..28].trim();
        match padded.as_bytes()[16] {
            b'R' => {
                let name = identifier(name, line, 19)?;
                if !padded[29..].trim().is_empty() {
                    let column = 30
                        + padded[29..]
                            .bytes()
                            .position(|b| b != b' ')
                            .expect("nonblank record suffix");
                    return Err(error(
                        line,
                        column,
                        "Record keywords and record positioning are unsupported",
                    ));
                }
                if formats.contains_key(&name) {
                    return Err(error(line, 19, "Duplicate record format"));
                }
                if formats.len() == 32 {
                    return Err(error(line, 19, "At most 32 record formats"));
                }
                formats.insert(name.clone(), RecordFormat { fields: Vec::new() });
                format_lines.insert(name.clone(), line);
                current = Some(name);
            }
            b' ' => {
                let Some(current) = &current else {
                    return Err(error(line, 17, "Field requires a preceding R format"));
                };
                let row = position(&padded[38..41], line, 39)?;
                let column = position(&padded[41..44], line, 42)?;
                let keywords = padded[44..].trim();
                let kind = if name.is_empty() {
                    if !padded[29..38].trim().is_empty() {
                        return Err(error(
                            line,
                            30,
                            "Constant/PAGNBR fields require blank type, length, decimals and usage",
                        ));
                    }
                    if keywords == "PAGNBR" {
                        DataType::PageNumber
                    } else {
                        DataType::Constant(literal(keywords, line)?)
                    }
                } else {
                    if !keywords.is_empty() {
                        return Err(error(line, 45, "Named field keywords are unsupported"));
                    }
                    if !matches!(padded.as_bytes()[37], b' ' | b'O') {
                        return Err(error(line, 38, "Only output usage O or blank is supported"));
                    }
                    match padded.as_bytes()[34] {
                        b'A' => {
                            if !padded[35..37].trim().is_empty() {
                                return Err(error(
                                    line,
                                    36,
                                    "Character fields have no decimal positions",
                                ));
                            }
                            let length = position(&padded[29..34], line, 30)?;
                            DataType::Character { length }
                        }
                        b'S' => {
                            let precision = number(&padded[29..34], 31, line, 30)? as u32;
                            let scale =
                                number(&padded[35..37], precision as usize, line, 36)? as u32;
                            if precision == 0 {
                                return Err(error(line, 30, "Decimal precision requires 1-31"));
                            }
                            DataType::Decimal { precision, scale }
                        }
                        _ => {
                            return Err(error(
                                line,
                                35,
                                "Only explicit A and S data types are supported",
                            ));
                        }
                    }
                };
                let name = if name.is_empty() {
                    None
                } else {
                    Some(identifier(name, line, 19)?)
                };
                let field = Field {
                    name,
                    line: row,
                    column,
                    kind,
                };
                if column - 1 + field.kind.width() > 255 {
                    return Err(error(line, 42, "Text field extends beyond column 255"));
                }
                let record = formats.get_mut(current).expect("current format exists");
                if record.fields.len() == 128 {
                    return Err(error(line, 19, "At most 128 fields per format"));
                }
                for prior in &record.fields {
                    if field.name.is_some() && field.name == prior.name {
                        return Err(error(line, 19, "Duplicate field name in format"));
                    }
                    if prior.line == row
                        && column < prior.column + prior.kind.width()
                        && prior.column < column + field.kind.width()
                    {
                        return Err(error(line, 42, "Overlapping text fields are unsupported"));
                    }
                }
                record.fields.push(field);
            }
            _ => {
                return Err(error(
                    line,
                    17,
                    "Only R formats and output fields are supported",
                ));
            }
        }
    }
    if formats.is_empty() {
        return Err(error(1, 17, "At least one record format is required"));
    }
    if let Some((name, _)) = formats.iter().find(|(_, record)| record.fields.is_empty()) {
        return Err(error(
            format_lines[name],
            19,
            format!("Record format {name} has no fields"),
        ));
    }
    Ok(PrinterFile { formats })
}
