//! Bounded CL preparation and explicit CLJOB1 interpreted catalog format.
//!
//! This is not a native ABI or native admission token.
//! Preparation validates the whole straight-line subset before any host effect.
//! Execution borrows one host; it never opens, closes or ends a SQL context.
use crate::cl;
pub const ATTRIBUTE: &str = "CLJOB1";
const MAGIC: &[u8] = b"L400CLJOB1\n";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Operation {
    RunSql(String),
    SendMessage(String),
    Return,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    operations: Vec<Operation>,
}

/// The authenticated service adapter retains its existing job,
/// authority checks, cancellation, SQL errors and program-message delivery.
/// An error is returned unchanged, with no replay or transaction cleanup here.
pub trait Host {
    type Error;
    fn run_sql(&mut self, sql: &str) -> Result<(), Self::Error>;
    fn send_message(&mut self, text: &str) -> Result<(), Self::Error>;
}

fn literal(token: &str, keyword: &str, maximum: usize) -> Result<String, String> {
    let (key, raw) = cl::named_argument(token)
        .map_err(|e| e.to_string())?
        .ok_or("Expected a named CL character literal")?;
    if key != keyword
        || !token
            .to_ascii_uppercase()
            .starts_with(&format!("{keyword}("))
    {
        return Err("Unsupported CL parameter syntax".into());
    }
    let text = cl::decode_value(&raw);
    // Round-trip admits one single-quoted literal with doubled apostrophes,
    // never concatenation, variables, extra literals or double-quoted text.
    if !raw.starts_with('\'') || cl::quote_value(&text) != raw || text.len() > maximum {
        return Err("Expected one bounded CL character literal".into());
    }
    Ok(text)
}

impl Plan {
    /// Source is data for the closed interpreter, never native approval/ELF.
    pub fn artifact(source: &str) -> Result<Vec<u8>, String> {
        Self::compile(source)?;
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(source.as_bytes());
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let source = bytes
            .strip_prefix(MAGIC)
            .ok_or("Explicit CLJOB1 format required")?;
        Self::compile(std::str::from_utf8(source).map_err(|_| "CLJOB1 source must be UTF-8")?)
    }

    /// Initial closed subset: PGM/ENDPGM with RUNSQL SQL('literal') and
    /// SNDPGMMSG MSG('literal'), plus local RETURN without parameters.
    /// Other syntax is rejected, never skipped or
    /// handed to a shell/ELF. SQL grammar and message semantics remain the host's.
    pub fn compile(source: &str) -> Result<Self, String> {
        if source.len() > 65536 || source.contains('\0') {
            return Err("CL plan source exceeds capacity or contains NUL".into());
        }
        let source = cl::strip_comments(source).map_err(|e| e.to_string())?;
        let mut started = false;
        let mut ended = false;
        let mut operations = Vec::new();
        for line in source.lines().map(str::trim).filter(|s| !s.is_empty()) {
            let tokens = cl::tokenize(line).map_err(|e| e.to_string())?;
            if !started {
                if tokens.len() != 1 || !tokens[0].eq_ignore_ascii_case("PGM") {
                    return Err("CL plan requires PGM without parameters".into());
                }
                started = true;
                continue;
            }
            if ended {
                return Err("Text after ENDPGM is not accepted".into());
            }
            if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("ENDPGM") {
                ended = true;
                continue;
            }
            if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("RETURN") {
                if operations.len() >= 128 {
                    return Err("CL plan operation capacity".into());
                }
                operations.push(Operation::Return);
                continue;
            }
            if tokens.len() != 2 || operations.len() >= 128 {
                return Err("Unsupported CL statement or plan capacity".into());
            }
            let operation = match tokens[0].to_ascii_uppercase().as_str() {
                "RUNSQL" => {
                    let sql = literal(&tokens[1], "SQL", 5000)?;
                    if sql.is_empty() {
                        return Err("RUNSQL requires a nonempty SQL statement".into());
                    }
                    Operation::RunSql(sql)
                }
                "SNDPGMMSG" => Operation::SendMessage(literal(&tokens[1], "MSG", 4096)?),
                _ => return Err("Command is outside the closed CL plan subset".into()),
            };
            operations.push(operation);
        }
        if !started || !ended {
            return Err("CL plan requires PGM and ENDPGM".into());
        }
        Ok(Self { operations })
    }

    pub fn execute<H: Host>(&self, host: &mut H) -> Result<(), H::Error> {
        for operation in &self.operations {
            match operation {
                Operation::RunSql(sql) => host.run_sql(sql)?,
                Operation::SendMessage(text) => host.send_message(text)?,
                Operation::Return => return Ok(()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "cl_plan/tests.rs"]
mod tests;
