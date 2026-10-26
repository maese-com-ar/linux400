//! COBREC1: finite native DISPLAY records, explicit borrowed caller context.
//! No filesystem file handler, connection, globals, transaction or Drop cleanup.
mod codec;
mod generate;
pub mod native;
mod runtime;
use crate::{
    Diagnostic, Span,
    cobol_sql::source::{Token, scan},
    fail,
};
use l400_format_bindings::{Kind, RecordBinding};
use l400_prtf::DataType;
pub use runtime::{Context, Context2, Fault, Io, Outcome, Report, with_io, with_io_sql};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: String,
    pub file: String,
    pub record: String,
    pub status: String,
    pub target: String,
    pub member: String,
    pub cursor: String,
    pub key: String,
    pub access: String,
    pub definition: String,
    pub format: String,
    /// Field -> signed DISPLAY indicator in WORKING-STORAGE. -1=NULL,0=present.
    #[serde(default)]
    pub nulls: BTreeMap<String, String>,
}
impl Config {
    pub fn decode(bytes: &[u8]) -> Result<Self, Diagnostic> {
        if bytes.len() > 131072 {
            return Err(error("COBREC1 configuration exceeds 128KiB"));
        }
        serde_json::from_slice(bytes).map_err(|e| error(e.to_string()))
    }
}
pub struct Program {
    config: Config,
    binding: RecordBinding,
    generated: String,
    entry: String,
    contract: Vec<u8>,
    length: usize,
    sql: Option<crate::cobol_sql::CobolSqlProgram>,
}
fn error(s: impl Into<String>) -> Diagnostic {
    fail(Span::START, s)
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 30
        && s.as_bytes()[0].is_ascii_uppercase()
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        && !s.ends_with('-')
        && !s.contains("--")
        && !s.starts_with("L400")
}
fn words(s: &str) -> Result<Vec<String>, Diagnostic> {
    token_words(s, false)
}
fn token_words(s: &str, allow_sql: bool) -> Result<Vec<String>, Diagnostic> {
    let (tokens, blocks) = scan(s)?;
    if !allow_sql && !blocks.is_empty() {
        return Err(error(
            "EXEC SQL is outside COBREC1; caller SQL stays explicit",
        ));
    }
    Ok(tokens
        .into_iter()
        .map(|t| {
            if t.word == "<LITERAL>" {
                s[t.start + 1..t.end - 1].to_string()
            } else {
                t.word
            }
        })
        .collect())
}
fn position(t: &[Token], seq: &[&str]) -> Result<usize, Diagnostic> {
    let found = t
        .windows(seq.len())
        .enumerate()
        .filter(|(_, w)| w.iter().map(|t| t.word.as_str()).eq(seq.iter().copied()))
        .map(|(n, _)| n)
        .collect::<Vec<_>>();
    if found.len() != 1 {
        return Err(error(format!("Exactly one {} required", seq.join(" "))));
    }
    Ok(found[0])
}
impl Program {
    pub fn compile(source: &str, config: Config) -> Result<Self, Diagnostic> {
        if serde_json::to_vec(&config)
            .map_err(|e| error(e.to_string()))?
            .len()
            > 131072
            || !matches!(config.version.as_str(), "COBREC1" | "COBRECSQL1")
        {
            return Err(error("Bounded COBREC1 configuration required"));
        }
        for n in [&config.file, &config.record, &config.status, &config.key] {
            if !identifier(n) {
                return Err(error("Canonical nonreserved COBOL identifier required"));
            }
        }
        if !matches!(config.access.as_str(), "DYNAMIC" | "SEQUENTIAL") {
            return Err(error("ACCESS DYNAMIC or SEQUENTIAL required"));
        }
        let component = |s: &str| {
            !s.is_empty()
                && s.len() <= 10
                && s.as_bytes()[0].is_ascii_uppercase()
                && s.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        };
        let (lib, file) = config
            .target
            .split_once('/')
            .ok_or_else(|| error("Qualified PF/LF target required"))?;
        if !component(lib)
            || !component(file)
            || !component(&config.cursor)
            || (!component(&config.member) && config.member != "*FIRST")
        {
            return Err(error("Canonical target/member/cursor required"));
        }
        let binding = RecordBinding::compile(Kind::Printer, &config.definition, &config.format)
            .map_err(|e| error(e.to_string()))?;
        if binding.fields().is_empty()
            || binding.fields().len() > 128
            || !binding.fields().iter().any(|f| f.name() == config.key)
        {
            return Err(error("1..128 fields and one declared key required"));
        }
        let mut names = BTreeSet::from([
            config.file.clone(),
            config.record.clone(),
            config.status.clone(),
        ]);
        for f in binding.fields() {
            if !identifier(f.name()) || !names.insert(f.name().to_string()) {
                return Err(error("Record names must be unique canonical identifiers"));
            }
        }
        for (field, n) in &config.nulls {
            if !binding.fields().iter().any(|f| f.name() == field)
                || !identifier(n)
                || !names.insert(n.clone())
            {
                return Err(error(
                    "Distinct NULL indicators for existing fields required",
                ));
            }
        }
        // Nullable key ordering is not implied by COBOL's RECORD KEY clause.
        if config.nulls.contains_key(&config.key) {
            return Err(error("Nullable RECORD KEY is outside COBREC1"));
        }
        let length = binding.fields().iter().try_fold(0usize, |n, f| {
            Ok(n + match f.kind() {
                DataType::Character { length } => *length,
                DataType::Decimal { precision, scale } if precision > scale => {
                    *precision as usize + 1
                }
                _ => return Err(error("Only CHAR and signed DISPLAY DEC fields supported")),
            })
        })?;
        if length > 65536 {
            return Err(error("FD record exceeds 65536 bytes"));
        }
        let combined = config.version == "COBRECSQL1";
        let (t, blocks) = scan(source)?;
        if !combined && !blocks.is_empty() {
            return Err(error("EXEC SQL is outside COBREC1"));
        }
        for tok in &t {
            if matches!(
                tok.word.as_str(),
                "COPY"
                    | "REPLACE"
                    | "REDEFINES"
                    | "RENAMES"
                    | "OCCURS"
                    | "EXTERNAL"
                    | "GLOBAL"
                    | "BASED"
                    | "LINKAGE"
                    | "ENTRY"
                    | "STOP"
                    | "CANCEL"
                    | "DELETE"
                    | "START"
                    | "UNLOCK"
                    | "COMMIT"
                    | "ROLLBACK"
                    | "SORT"
                    | "MERGE"
                    | "RELEASE"
                    | "RETURN"
                    | "ACCEPT"
            ) || tok.word == ">"
            {
                return Err(fail(tok.at, "Unsupported COBREC1 construct"));
            }
        }
        let id = position(&t, &["PROGRAM-ID", "."])?;
        let entry = t
            .get(id + 2)
            .filter(|t| identifier(&t.word))
            .ok_or_else(|| error("Simple PROGRAM-ID required"))?
            .word
            .clone();
        if source[t[id + 2].start..t[id + 2].end] != entry {
            return Err(error(
                "PROGRAM-ID must use the exact uppercase native entry spelling",
            ));
        }
        if entry.contains('-') {
            return Err(error(
                "COBREC1 PROGRAM-ID must be an unmangled uppercase C symbol",
            ));
        }
        if t.get(id + 3..id + 7).is_none_or(|w| {
            w.iter()
                .map(|t| t.word.as_str())
                .ne(["IS", "INITIAL", "PROGRAM", "."])
        }) {
            return Err(error(
                "COBREC1 requires PROGRAM-ID name IS INITIAL PROGRAM; no ambient retained WORKING-STORAGE",
            ));
        }
        let sql = if combined {
            if entry.len() > 12 {
                return Err(error("COBRECSQL1 native entry exceeds 12 characters"));
            }
            Some(crate::cobol_sql::CobolSqlProgram::precompile(
                source,
                &format!("SQ{entry}"),
            )?)
        } else {
            None
        };
        let env = position(&t, &["ENVIRONMENT", "DIVISION", "."])?;
        let data = position(&t, &["DATA", "DIVISION", "."])?;
        let fs = position(&t, &["FILE", "SECTION", "."])?;
        let ws = position(&t, &["WORKING-STORAGE", "SECTION", "."])?;
        let proc = position(&t, &["PROCEDURE", "DIVISION", "."])?;
        if !(id < env && env < data && data < fs && fs < ws && ws < proc) {
            return Err(error("Canonical COBREC1 division order required"));
        }
        let expected = format!(
            "ENVIRONMENT DIVISION. INPUT-OUTPUT SECTION. FILE-CONTROL. SELECT {} ASSIGN TO \"{}\" ORGANIZATION IS INDEXED ACCESS MODE IS {} RECORD KEY IS {} FILE STATUS IS {}.",
            config.file, config.file, config.access, config.key, config.status
        );
        if words(&source[t[env].start..t[data].start])? != words(&expected)? {
            return Err(error(
                "SELECT must exactly match the explicit COBREC1 file contract; no disk ASSIGN",
            ));
        }
        let fd = Self::fd(&config, &binding)?;
        if words(&source[t[fs].start..t[ws].start])?
            != words(&format!("FILE SECTION. FD {}. {fd}", config.file))?
        {
            return Err(error(
                "Flat FD/PIC layout differs from the explicit COBREC1 record contract",
            ));
        }
        let ws_words = token_words(&source[t[ws + 3].start..t[proc].start], combined)?;
        let declaration = |name: &str, pic: &str| -> Result<(), Diagnostic> {
            let wanted = words(&format!("01 {name} PIC {pic}."))?;
            if ws_words
                .windows(wanted.len())
                .filter(|w| *w == wanted)
                .count()
                != 1
            {
                return Err(error(format!(
                    "Exactly one canonical 01 {name} PIC {pic}. required"
                )));
            }
            Ok(())
        };
        declaration(&config.status, "XX")?;
        for n in config.nulls.values() {
            declaration(n, "S9(4) SIGN TRAILING SEPARATE")?;
        }
        // Reserve generated identifiers; duplicate field/indicator declarations are ambiguous.
        for token in &t {
            if token.word.starts_with("L400") {
                return Err(fail(token.at, "L400 identifiers are reserved"));
            }
        }
        let mut edits = vec![
            (t[env].start, t[data].start, String::new()),
            (
                t[fs].start,
                if combined {
                    t[ws + 2].end
                } else {
                    t[ws + 3].start
                },
                format!("WORKING-STORAGE SECTION.\n{fd}\n"),
            ),
        ];
        let flags = std::cmp::max(1, config.nulls.len()) * 5;
        let sql_parts = sql.as_ref().map(|s| s.compose_parts("L400-CONTEXT"));
        let sql_storage = sql_parts.as_ref().map(|p| p.storage.as_str()).unwrap_or("");
        let generated_ws = format!(
            "01 L400-FLAGS.\n  05 L400-FLAG PIC S9(4) SIGN TRAILING SEPARATE OCCURS {}.\n01 L400-RC BINARY-LONG UNSIGNED.\n{sql_storage}\nLINKAGE SECTION.\n01 L400-CONTEXT USAGE POINTER.\nPROCEDURE DIVISION USING L400-CONTEXT.\nINITIALIZE {}\n",
            flags / 5,
            config.record
        );
        edits.push((t[proc].start, t[proc + 2].end, generated_ws));
        if let Some(mut parts) = sql_parts {
            let sql = sql.as_ref().expect("composition");
            let prefix = sql.prefix();
            // Generated paragraphs return status; any bridge/binding failure must
            // complete the SAME native context and stop without another operation.
            let fatal = format!(
                "\nIF {prefix}-STATUS > 1\n CALL STATIC \"l400_cobrec_{entry}_finish\" USING BY VALUE L400-CONTEXT\n BY VALUE SIZE 4 1 RETURNING L400-RC END-CALL\n GOBACK END-IF\n"
            );
            for (_, _, text) in &mut parts.edits {
                if text.starts_with("PERFORM ") {
                    text.push_str(&fatal);
                }
            }
            edits.extend(parts.edits);
            let end = position(&t, &["END", "PROGRAM"])?;
            edits.push((t[end].start, t[end].start, parts.paragraphs));
        }

        let mut n = proc + 3;
        let mut operations = 0;
        while n < t.len() {
            let token = &t[n];
            if token.word == "GOBACK" {
                let (value, count) = if t.get(n + 1).is_some_and(|x| x.word == "RETURNING") {
                    let value = t
                        .get(n + 2)
                        .and_then(|x| x.word.parse::<i32>().ok())
                        .filter(|v| *v >= 0)
                        .ok_or_else(|| {
                            fail(
                                token.at,
                                "COBREC1 GOBACK RETURNING requires a nonnegative i32 literal",
                            )
                        })?;
                    (value, 3)
                } else {
                    (0, 1)
                };
                edits.push((token.start,t[n+count-1].end,format!("CALL STATIC \"l400_cobrec_{entry}_finish\" USING BY VALUE L400-CONTEXT\n BY VALUE SIZE 4 {value} RETURNING L400-RC END-CALL\nGOBACK\n")));
                n += count;
                continue;
            }
            let op = match token.word.as_str() {
                "OPEN" => Some((
                    if t.get(n + 1).is_some_and(|x| x.word == "INPUT") {
                        1
                    } else if t.get(n + 1).is_some_and(|x| x.word == "I-O") {
                        2
                    } else {
                        return Err(fail(
                            token.at,
                            "OPEN supports only INPUT/I-O; no create/truncate",
                        ));
                    },
                    3,
                )),
                "CLOSE" => Some((3, 2)),
                "READ" => {
                    let next = t.get(n + 2).is_some_and(|x| x.word == "NEXT");
                    let end = if next {
                        if t.get(n + 3).is_some_and(|x| x.word == "RECORD") {
                            n + 4
                        } else {
                            n + 3
                        }
                    } else {
                        n + 2
                    };
                    if t.get(end).is_none_or(|x| x.word != "END-READ") {
                        return Err(fail(
                            token.at,
                            "READ requires END-READ, no INTO/AT END/INVALID KEY phrases; inspect FILE STATUS",
                        ));
                    }
                    Some((
                        if next || config.access == "SEQUENTIAL" {
                            4
                        } else {
                            5
                        },
                        end - n + 1,
                    ))
                }
                "WRITE" | "REWRITE" => {
                    let end = if token.word == "WRITE" {
                        "END-WRITE"
                    } else {
                        "END-REWRITE"
                    };
                    if t.get(n + 2).is_none_or(|x| x.word != end) {
                        return Err(fail(
                            token.at,
                            "WRITE/REWRITE require explicit scope, no FROM/INVALID KEY",
                        ));
                    }
                    Some((if token.word == "WRITE" { 6 } else { 7 }, 3))
                }
                _ => None,
            };
            if let Some((op, count)) = op {
                let operand = if op <= 2 { n + 2 } else { n + 1 };
                let expected = if op >= 6 {
                    &config.record
                } else {
                    &config.file
                };
                if t.get(operand).is_none_or(|x| &x.word != expected) {
                    return Err(fail(
                        token.at,
                        "I/O operand differs from configured file/record",
                    ));
                }
                let mut call = String::new();
                for (i, name) in config.nulls.values().enumerate() {
                    call.push_str(&format!("MOVE {name} TO L400-FLAG({})\n", i + 1));
                }
                call.push_str(&format!("CALL STATIC \"l400_cobrec_{entry}_step\" USING\n BY VALUE L400-CONTEXT BY VALUE SIZE 4 {op}\n BY REFERENCE {} BY VALUE SIZE 4 {length}\n BY REFERENCE L400-FLAGS BY VALUE SIZE 4 {flags}\n BY REFERENCE {} RETURNING L400-RC END-CALL\nIF L400-RC NOT = 0\n CALL STATIC \"l400_cobrec_{entry}_finish\" USING BY VALUE L400-CONTEXT\n BY VALUE SIZE 4 1 RETURNING L400-RC END-CALL\n GOBACK END-IF\n",config.record,config.status));
                for (i, name) in config.nulls.values().enumerate() {
                    call.push_str(&format!("MOVE L400-FLAG({}) TO {name}\n", i + 1));
                }
                edits.push((token.start, t[n + count - 1].end, call));
                operations += 1;
                n += count;
            } else {
                n += 1;
            }
        }
        if operations == 0 || !t.iter().any(|t| t.word == "GOBACK") {
            return Err(error("Finite file operations and GOBACK required"));
        }
        // One compiled entry per module, not a general multi-program COBOL unit.
        if t.iter().filter(|t| t.word == "PROGRAM-ID").count() != 1 {
            return Err(error("One PROGRAM-ID required"));
        }
        edits.sort_by_key(|e| e.0);
        if edits.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err(error("Overlapping COBREC1 source sections"));
        }
        let mut generated = source.to_string();
        for (a, b, s) in edits.into_iter().rev() {
            generated.replace_range(a..b, &s);
        }
        if generated.len() > 4 * 1024 * 1024 {
            return Err(error("Combined COBOL output exceeds4MiB"));
        }
        // Bind the complete source as well as the file layout/target; not provenance.
        let contract = serde_json::to_vec(&(&config, source)).map_err(|e| error(e.to_string()))?;
        Ok(Self {
            config,
            binding,
            generated,
            entry,
            contract,
            length,
            sql,
        })
    }
    fn fd(c: &Config, b: &RecordBinding) -> Result<String, Diagnostic> {
        let mut s = format!("01 {}.\n", c.record);
        for f in b.fields() {
            s.push_str(&format!(
                "05 {} PIC {}.\n",
                f.name(),
                match f.kind() {
                    DataType::Character { length } => format!("X({length})"),
                    DataType::Decimal { precision, scale } => format!(
                        "S9({}){} SIGN TRAILING SEPARATE",
                        precision - scale,
                        if *scale == 0 {
                            String::new()
                        } else {
                            format!("V9({scale})")
                        }
                    ),
                    _ => return Err(error("Unsupported native PIC")),
                }
            ));
        }
        Ok(s)
    }
    pub fn sql(&self) -> Option<&crate::cobol_sql::CobolSqlProgram> {
        self.sql.as_ref()
    }
    pub fn abi_version(&self) -> u32 {
        if self.sql.is_some() { 2 } else { 1 }
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn binding(&self) -> &RecordBinding {
        &self.binding
    }
    pub fn generated_source(&self) -> &str {
        &self.generated
    }
    pub fn entry(&self) -> String {
        self.entry.replace('-', "__")
    }
    pub fn contract(&self) -> &[u8] {
        &self.contract
    }
    pub fn length(&self) -> usize {
        self.length
    }
    pub fn flags_length(&self) -> usize {
        std::cmp::max(1, self.config.nulls.len()) * 5
    }
}

#[cfg(test)]
mod tests;
