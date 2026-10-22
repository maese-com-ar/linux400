use crate::{DataType, Diagnostic, DisplayFile, Field, RecordFormat, Usage};
use std::collections::BTreeMap;

fn error(line: usize, column: usize, message: &str) -> Diagnostic {
    Diagnostic {
        line,
        column,
        message: message.into(),
    }
}

/// Shared fixed-column grammar; display input usage is explicit, never inferred.
pub fn parse(source: &str) -> Result<DisplayFile, Diagnostic> {
    if source.len() > 65536 {
        return Err(error(1, 1, "Source exceeds 65536 bytes"));
    }
    let mut normalized = Vec::new();
    let mut usages = BTreeMap::new();
    let mut format_name = String::new();
    for (index, line) in source.lines().enumerate() {
        if let Some(column) = line.bytes().position(|b| !b.is_ascii()) {
            return Err(error(
                index + 1,
                column + 1,
                "Only printable ASCII source is supported",
            ));
        }
        let mut line = line.to_owned();
        let padded = format!("{line:<44}");
        if padded.as_bytes()[5] == b'A' && padded.as_bytes()[6] != b'*' {
            if padded.as_bytes()[16] == b'R' {
                format_name = padded[18..28].trim().into();
            } else if padded.as_bytes()[16] == b' ' {
                let name = padded[18..28].trim().to_owned();
                if name.is_empty() && padded[44..].trim() == "PAGNBR" {
                    return Err(error(
                        index + 1,
                        45,
                        "PAGNBR is a printer keyword, unsupported in this display subset",
                    ));
                }
                if !name.is_empty() {
                    let usage = match padded.as_bytes()[37] {
                        b'I' => Usage::Input,
                        b'O' => Usage::Output,
                        b'B' => Usage::Both,
                        _ => {
                            return Err(error(
                                index + 1,
                                38,
                                "Named fields require explicit usage I, O or B",
                            ));
                        }
                    };
                    usages.insert((format_name.clone(), name), usage);
                    // Only the shared parser's usage slot is normalized; source
                    // positions, types, literals and diagnostics remain intact.
                    line.replace_range(37..38, "O");
                }
            }
        }
        normalized.push(line);
    }
    let parsed = l400_prtf::parse(&normalized.join("\n")).map_err(|e| Diagnostic {
        line: e.line,
        column: e.column,
        message: e.message,
    })?;
    let mut formats = BTreeMap::new();
    for (name, record) in parsed.formats() {
        let fields = record
            .fields()
            .iter()
            .map(|raw| {
                assert!(!matches!(raw.kind(), DataType::PageNumber));
                let usage = raw
                    .name()
                    .map_or(Usage::Output, |field| usages[&(name.clone(), field.into())]);
                Field {
                    raw: raw.clone(),
                    usage,
                }
            })
            .collect();
        formats.insert(
            name.clone(),
            RecordFormat {
                fields,
                height: record.height(),
                width: record.width(),
            },
        );
    }
    Ok(DisplayFile { formats })
}
