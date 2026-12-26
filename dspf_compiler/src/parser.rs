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
    let mut keys: BTreeMap<String, BTreeMap<u8, crate::FunctionKey>> = BTreeMap::new();
    let mut key_kinds = BTreeMap::new();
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
            }
            let keyword = padded[44..].trim();
            if (keyword.starts_with("CF") || keyword.starts_with("CA"))
                && (padded.as_bytes()[16] == b'R' || padded[6..44].trim().is_empty())
            {
                if padded.len() > 132 || !padded.bytes().all(|b| (32..=126).contains(&b)) {
                    return Err(error(
                        index + 1,
                        45,
                        "Key declarations require printable ASCII within 132 columns",
                    ));
                }
                if !padded[..5].bytes().all(|b| b == b' ' || b.is_ascii_digit()) {
                    return Err(error(
                        index + 1,
                        1,
                        "Sequence columns accept only spaces and digits",
                    ));
                }
                if format_name.is_empty() {
                    return Err(error(
                        index + 1,
                        45,
                        "Only record-level CF/CA declarations are supported",
                    ));
                }
                let key = crate::function_keys::parse(keyword, index + 1)?;
                if key_kinds
                    .get(&key.number)
                    .is_some_and(|kind| kind != &key.kind)
                {
                    return Err(error(
                        index + 1,
                        45,
                        "A key cannot be both CF and CA in one display file",
                    ));
                }
                key_kinds.insert(key.number, key.kind);
                let format_keys = keys.entry(format_name.clone()).or_default();
                if format_keys.insert(key.number, key).is_some() {
                    return Err(error(
                        index + 1,
                        45,
                        "Duplicate function key in record format",
                    ));
                }
                if padded.as_bytes()[16] == b'R' {
                    line = padded[..44].trim_end().into();
                } else {
                    // Retain the physical line number after fully validating a
                    // declaration-only prefix. No source columns are discarded as code.
                    line = format!("{}A*", &padded[..5]);
                }
                normalized.push(line);
                continue;
            }
            if padded.as_bytes()[16] == b' ' {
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
                function_keys: keys.remove(name).unwrap_or_default(),
            },
        );
    }
    Ok(DisplayFile { formats })
}
