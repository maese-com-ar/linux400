//! Bounded compiler observations, never paths to open or grants of authority.
use crate::service::ResultTable;

pub const MAX_DIAGNOSTICS: usize = 64;
pub const MAX_MESSAGE: usize = 2048;
pub const COLUMNS: &[&str] = &[
    "SOURCE",
    "FILE_ID",
    "SOURCE_SHA256",
    "LINE",
    "COLUMN",
    "LEVEL",
    "MESSAGE",
];

pub struct Source<'a> {
    pub alias: &'a str,
    pub reference: &'a str,
    pub file_id: &'a str,
    pub content: &'a str,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub source: String,
    pub file_id: String,
    pub source_sha256: String,
    pub line: usize,
    /// Compiler-reported unit. Only ASCII/no-tab lines have a uniform unit.
    pub column: Option<usize>,
    pub level: String,
    pub message: String,
}
fn number(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|n| *n > 0)
}
fn limited(text: &str) -> String {
    let mut result = String::new();
    for c in text.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if result.len() + c.len_utf8() > MAX_MESSAGE {
            break;
        }
        result.push(c);
    }
    result
}
fn location(text: &str) -> Option<(usize, Option<usize>, &str, &str)> {
    let (line, rest) = text.split_once(':')?;
    let line = number(line)?;
    let (column, rest) = match rest.split_once(':') {
        Some((c, remainder)) if c.bytes().all(|b| b.is_ascii_digit()) => {
            (Some(number(c)?), remainder)
        }
        _ => (None, rest),
    };
    let rest = rest.trim_start();
    for (prefix, level) in [
        ("fatal error:", "ERROR"),
        ("error:", "ERROR"),
        ("warning:", "WARNING"),
        ("note:", "NOTE"),
    ] {
        if let Some(message) = rest.strip_prefix(prefix) {
            return Some((line, column, level, message.trim()));
        }
    }
    None
}
fn cl_location(text: &str) -> Option<(usize, Option<usize>, &str, &str)> {
    let (prefix, rest) = text.split_once(" line=")?;
    let code = prefix.get(prefix.len().checked_sub(7)?..)?;
    if !code.starts_with("CPF") || !code[3..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (line, rest) = rest.split_once(" column=")?;
    let (column, message) = rest.split_once(':')?;
    Some((
        number(line)?,
        Some(number(column)?),
        "ERROR",
        message.trim(),
    ))
}
pub fn parse(language: &str, output: &str, sources: &[Source<'_>]) -> Vec<Diagnostic> {
    let mut result = Vec::new();
    for text in output.lines() {
        let found = sources
            .iter()
            .find_map(|source| {
                text.strip_prefix(source.alias)
                    .or_else(|| text.strip_prefix("./")?.strip_prefix(source.alias))?
                    .strip_prefix(':')
                    .and_then(location)
                    .map(|data| (source, data))
            })
            .or_else(|| {
                (language == "clp")
                    .then(|| Some((sources.first()?, cl_location(text)?)))
                    .flatten()
            });
        let Some((source, (line, column, level, message))) = found else {
            continue;
        };
        let Some(content) = source.content.split('\n').nth(line - 1) else {
            continue;
        };
        if column.is_some_and(|c| c > content.len().saturating_mul(8) + 1) {
            continue;
        }
        let diagnostic = Diagnostic {
            source: source.reference.into(),
            file_id: source.file_id.into(),
            source_sha256: crate::spool::digest(source.content.as_bytes()),
            line,
            column,
            level: level.into(),
            message: limited(message),
        };
        if !result.contains(&diagnostic) {
            result.push(diagnostic);
        }
        if result.len() == MAX_DIAGNOSTICS {
            break;
        }
    }
    result
}
pub fn table(diagnostics: &[Diagnostic]) -> ResultTable {
    ResultTable {
        columns: COLUMNS.iter().map(|s| s.to_string()).collect(),
        rows: diagnostics
            .iter()
            .take(MAX_DIAGNOSTICS)
            .map(|d| {
                vec![
                    Some(d.source.clone()),
                    Some(d.file_id.clone()),
                    Some(d.source_sha256.clone()),
                    Some(d.line.to_string()),
                    d.column.map(|c| c.to_string()),
                    Some(d.level.clone()),
                    Some(d.message.clone()),
                ]
            })
            .collect(),
    }
}
/// Refuse an ambiguous/malformed response instead of inventing a navigation target.
pub fn from_table(table: &ResultTable) -> Option<Vec<Diagnostic>> {
    if !table
        .columns
        .iter()
        .map(String::as_str)
        .eq(COLUMNS.iter().copied())
        || table.rows.len() > MAX_DIAGNOSTICS
    {
        return None;
    }
    table
        .rows
        .iter()
        .map(|row| {
            if row.len() != COLUMNS.len() {
                return None;
            }
            let get = |i: usize| row[i].as_deref();
            let source = get(0)?;
            let file_id = get(1)?;
            let sha = get(2)?;
            let line = number(get(3)?)?;
            let column = match row[4].as_deref() {
                Some(c) => Some(number(c)?),
                None => None,
            };
            let level = get(5)?;
            let message = get(6)?;
            if source.is_empty()
                || source.chars().any(char::is_control)
                || source.len() > 1024
                || file_id.is_empty()
                || file_id.len() > 128
                || !file_id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
                || sha.len() != 64
                || !sha
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || line > 65537
                || column.is_some_and(|c| c > 524289)
                || !matches!(level, "ERROR" | "WARNING" | "NOTE")
                || message.len() > MAX_MESSAGE
                || message.chars().any(char::is_control)
            {
                return None;
            }
            Some(Diagnostic {
                source: source.into(),
                file_id: file_id.into(),
                source_sha256: sha.into(),
                line,
                column,
                level: level.into(),
                message: message.into(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_main_include_and_cl_locations_keep_captured_hash_without_path_lookup() {
        let sources = [
            Source {
                alias: "source.c",
                reference: "L/S(M)",
                file_id: "id",
                content: "one\ntwo\n",
            },
            Source {
                alias: "includes/H",
                reference: "L/S(H)",
                file_id: "id",
                content: "bad\n",
            },
        ];
        let ds = parse(
            "c",
            "source.c:2:2: error: unknown\nincludes/H:1: warning: header\n/etc/source.c:1:1: error: nope\n",
            &sources,
        );
        assert_eq!(ds.len(), 2);
        assert_eq!(ds[0].line, 2);
        assert_eq!(ds[0].column, Some(2));
        assert_eq!(ds[1].column, None);
        assert_eq!(ds[1].source_sha256, crate::spool::digest(b"bad\n"));
        let cl = parse(
            "clp",
            "✘ Compilation failed: CPF0006 line=2 column=1: undefined",
            &sources,
        );
        assert_eq!(cl.len(), 1);
        assert_eq!(from_table(&table(&ds)), Some(ds));
    }
    #[test]
    fn bounds_and_bad_locations_cannot_become_navigation_targets() {
        let src = [Source {
            alias: "source.cob",
            reference: "L/S(M)",
            file_id: "id",
            content: "x\n",
        }];
        for log in [
            "source.cob:0: error: x",
            "source.cob:999999999999999999999: error: x",
            "source.cob:4: error: x",
            "source.cob:1:0: error: x",
            "source.cob:1:99: error: x",
            "source.cob:1:1: not a diagnostic",
            "unknown:1: error: x",
        ] {
            assert!(parse("cob", log, &src).is_empty(), "{log}");
        }
        let text = (0..80)
            .map(|i| format!("source.cob:1: error: {i}{}\n", "é\u{1b}".repeat(1500)))
            .collect::<String>();
        let ds = parse("cob", &text, &src);
        assert_eq!(ds.len(), MAX_DIAGNOSTICS);
        assert!(
            ds.iter()
                .all(|d| d.message.len() <= MAX_MESSAGE && !d.message.contains('\u{1b}'))
        );
        let mut t = table(&ds);
        t.rows[0][3] = Some("0".into());
        assert!(from_table(&t).is_none());
        for (column, invalid) in [
            (0, ""),
            (0, "L/S(M)\u{1b}"),
            (1, "bad id"),
            (2, "INVALID-HASH"),
            (3, "65538"),
            (4, "524290"),
            (5, "TRUSTED"),
            (6, "terminal\u{1b}"),
        ] {
            let mut t = table(&ds);
            t.rows[0][column] = Some(invalid.into());
            assert!(from_table(&t).is_none());
        }
        let mut t = table(&ds);
        t.columns.swap(0, 1);
        assert!(from_table(&t).is_none());
        let mut t = table(&ds);
        t.rows.push(t.rows[0].clone());
        assert!(from_table(&t).is_none());
    }
}
