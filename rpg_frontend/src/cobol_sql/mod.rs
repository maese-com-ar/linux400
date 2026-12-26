//! Explicit free-format COBOL SQL precompilation. Native COBOL executes control
//! flow; the existing SQL plans and Session dispatch statements individually.
pub(crate) mod generate;
pub(crate) mod source;
use crate::{
    Diagnostic, Number, Program, Span, Statement, Symbol, Type, Value, fail, runtime,
    sql::{
        self, HostFrame, HostType, SqlProgram,
        scan::{Kind as K, Raw, Token as SqlToken},
    },
};
use l400_format_bindings::{Kind, RecordBinding, validate_c_prefix, validate_cobol_prefix};
use l400_prtf::{DecimalType, Values};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub alias: String,
    pub kind: HostType,
    pub picture: String,
    at: Span,
    native: Type,
}
#[derive(Debug, Clone)]
pub struct CobolSqlProgram {
    prefix: String,
    source: String,
    generated: String,
    metadata: SqlProgram,
    hosts: Vec<Host>,
    record: RecordBinding,
    state: String,
    parts: generate::Parts,
}
impl CobolSqlProgram {
    pub fn precompile(source: &str, prefix: &str) -> Result<Self, Diagnostic> {
        validate_cobol_prefix(prefix).map_err(|e| fail(Span::START, e.to_string()))?;
        if prefix.len() > 14 {
            return Err(fail(Span::START, "COBOL SQL prefix exceeds 14 characters"));
        }
        let c = prefix.to_ascii_lowercase().replace('-', "_");
        validate_c_prefix(&c).map_err(|e| fail(Span::START, e.to_string()))?;
        let (tokens, blocks) = source::scan(source)?;
        let proc_start = source::sequence(&tokens, &["PROCEDURE", "DIVISION", "."])
            .map(|i| tokens[i].start)
            .unwrap_or(usize::MAX);
        for t in &tokens {
            if (t.word == prefix || t.word.starts_with(&format!("{prefix}-")))
                && !(t.word == format!("{prefix}-STATUS") && t.start > proc_start)
            {
                return Err(fail(t.at, "COBOL SQL generated namespace is already used"));
            }
            if matches!(
                t.word.as_str(),
                "COPY"
                    | "REPLACE"
                    | "REDEFINES"
                    | "RENAMES"
                    | "OCCURS"
                    | "BASED"
                    | "LINKAGE"
                    | "SQLCA"
                    | "SQLCODE"
                    | "STOP"
            ) {
                return Err(fail(
                    t.at,
                    "Unsupported COBOL preprocessor/storage/SQLCA construct",
                ));
            }
        }
        if tokens
            .windows(2)
            .any(|t| t[0].word == ">" && t[1].word == ">")
        {
            return Err(fail(
                Span::START,
                "COBOL compiler directives are unsupported",
            ));
        }
        let procedure =
            source::sequence(&tokens, &["PROCEDURE", "DIVISION", "."]).ok_or_else(|| {
                fail(
                    Span::START,
                    "Requires one free COBOL PROCEDURE DIVISION without USING",
                )
            })?;
        if tokens.iter().filter(|t| t.word == "PROCEDURE").count() != 1
            || tokens.iter().filter(|t| t.word == "PROGRAM-ID").count() != 1
        {
            return Err(fail(Span::START, "Only one COBOL program is supported"));
        }
        let ws = source::sequence(&tokens, &["WORKING-STORAGE", "SECTION", "."])
            .ok_or_else(|| fail(Span::START, "WORKING-STORAGE SECTION is required"))?;
        let finish = source::sequence(&tokens, &["END", "PROGRAM"])
            .ok_or_else(|| fail(Span::START, "Explicit END PROGRAM is required"))?;
        if finish <= procedure || !tokens[procedure..finish].iter().any(|t| t.word == "GOBACK") {
            return Err(fail(
                Span::START,
                "Explicit GOBACK before END PROGRAM is required",
            ));
        }
        let mut begin = None;
        let mut end = None;
        let mut data_blocks = vec![];
        let mut sql_blocks = vec![];
        for block in blocks {
            let words = block
                .raw
                .tokens
                .iter()
                .map(|t| match &t.kind {
                    K::Word(s) => s.as_str(),
                    _ => "?",
                })
                .collect::<Vec<_>>();
            if words == ["BEGIN", "DECLARE", "SECTION"] {
                if begin.is_some()
                    || block.start < tokens[ws].start
                    || block.end > tokens[procedure].start
                {
                    return Err(fail(
                        block.raw.at,
                        "One DECLARE SECTION in WORKING-STORAGE is required",
                    ));
                }
                begin = Some(block.end);
                data_blocks.push(block);
            } else if words == ["END", "DECLARE", "SECTION"] {
                if end.is_some() || begin.is_none() || block.end > tokens[procedure].start {
                    return Err(fail(block.raw.at, "Unexpected END DECLARE SECTION"));
                }
                end = Some(block.start);
                data_blocks.push(block);
            } else {
                if block.start < tokens[procedure].end || block.end > tokens[finish].start {
                    return Err(fail(
                        block.raw.at,
                        "Executable SQL must be in PROCEDURE DIVISION",
                    ));
                }
                sql_blocks.push(block);
            }
        }
        let (begin, end) = begin
            .zip(end)
            .filter(|(b, e)| b < e)
            .ok_or_else(|| fail(Span::START, "BEGIN/END DECLARE SECTION required"))?;
        let declarations = tokens
            .iter()
            .filter(|t| t.start >= begin && t.end <= end)
            .cloned()
            .collect::<Vec<_>>();
        let hosts = declarations_to_hosts(&declarations)?;
        let state = hosts
            .iter()
            .find(|h| h.name == "SQLSTATE" && h.native == Type::Character(5))
            .ok_or_else(|| fail(Span::START, "Declare SQLSTATE PIC X(5) explicitly"))?
            .alias
            .clone();
        let mut symbols = BTreeMap::new();
        let mut dds = String::from("     A          R HOSTS\n");
        for h in &hosts {
            let initial = match h.native {
                Type::Character(n) => Value::Text(" ".repeat(n)),
                _ => Value::Number(Number {
                    coefficient: 0,
                    scale: match h.native {
                        Type::Packed(d) => d.scale(),
                        _ => 0,
                    },
                }),
            };
            symbols.insert(
                h.alias.clone(),
                Symbol {
                    kind: h.native,
                    span: h.at,
                    initial,
                },
            );
            let (width, tag, scale) = match h.native {
                Type::Character(n) => (n, b'A', None),
                Type::Packed(d) => (d.precision() as usize, b'S', Some(d.scale())),
                _ => (5, b'S', Some(0)),
            };
            let mut row = vec![b' '; 44];
            row[5] = b'A';
            row[18..18 + h.alias.len()].copy_from_slice(h.alias.as_bytes());
            let n = format!("{width:>5}");
            row[29..34].copy_from_slice(n.as_bytes());
            row[34] = tag;
            if let Some(s) = scale {
                let n = format!("{s:>2}");
                row[35..37].copy_from_slice(n.as_bytes());
            }
            let pos = format!("{:>3}", symbols.len());
            row[38..41].copy_from_slice(pos.as_bytes());
            row[43] = b'1';
            dds.push_str(std::str::from_utf8(&row).unwrap());
            dds.push('\n');
        }
        let record = RecordBinding::compile(Kind::Printer, &dds, "HOSTS")
            .map_err(|e| fail(Span::START, e.to_string()))?;
        if sql_blocks.is_empty() || sql_blocks.len() > 256 {
            return Err(fail(Span::START, "Requires 1..256 EXEC SQL instructions"));
        }
        let mut body = vec![];
        for b in &sql_blocks {
            let raw = alias_hosts(b.raw.clone(), &hosts)?;
            let instruction = sql::compile(raw, &symbols)?;
            if instruction
                .output_hosts()
                .iter()
                .any(|h| h.name == state || h.indicator.as_ref() == Some(&state))
            {
                return Err(fail(b.raw.at, "SQLSTATE is reserved as diagnostic output"));
            }
            body.push(Statement::Sql(instruction));
        }
        let metadata = SqlProgram {
            program: Program {
                files: BTreeMap::new(),
                symbols,
                structures: BTreeMap::new(),
                body,
                procedures: vec![],
            },
        };
        sql::validate(&metadata.program)?;
        let mut program = Self {
            prefix: prefix.into(),
            source: source.into(),
            generated: String::new(),
            metadata,
            hosts,
            record,
            state,
            parts: generate::Parts::default(),
        };
        program.parts = generate::parts(&program, &data_blocks, &sql_blocks)?;
        program.generated = generate::cobol(
            &program,
            &tokens,
            &data_blocks,
            &sql_blocks,
            procedure,
            finish,
        )?;
        Ok(program)
    }
    pub(crate) fn compose_parts(&self, context: &str) -> generate::Parts {
        let mut parts = self.parts.clone();
        parts.paragraphs = parts
            .paragraphs
            .replace(&format!("{}-CONTEXT", self.prefix), context);
        parts
    }
    pub(crate) fn prefix(&self) -> &str {
        &self.prefix
    }
    pub fn generated_source(&self) -> &str {
        &self.generated
    }
    pub fn hosts(&self) -> &[Host] {
        &self.hosts
    }
    pub fn sql_program(&self) -> &SqlProgram {
        &self.metadata
    }
    pub fn record(&self) -> &RecordBinding {
        &self.record
    }
    pub fn sqlstate_alias(&self) -> &str {
        &self.state
    }
    pub fn contract(&self) -> String {
        format!("L400COBSQL2|{}\n{}", self.prefix, self.source)
    }
    pub fn c_source(&self) -> String {
        generate::c_bridge(self)
    }
    /// Entry spelling is preserved, not inferred from the bridge prefix. The
    /// producer supports simple C identifiers only; other COBSQL2 programs can
    /// still use the existing manual GnuCOBOL integration.
    pub fn c_entry_symbol(&self) -> Result<&str, Diagnostic> {
        let (tokens, _) = source::scan(&self.source)?;
        let index = source::sequence(&tokens, &["PROGRAM-ID", "."]).ok_or_else(|| {
            fail(
                Span::START,
                "Simple PROGRAM-ID required for native producer",
            )
        })?;
        let token = tokens
            .get(index + 2)
            .ok_or_else(|| fail(Span::START, "Missing PROGRAM-ID name"))?;
        let entry = &self.source[token.start..token.end];
        validate_c_prefix(&entry.to_ascii_lowercase())
            .map_err(|_| fail(token.at, "Native producer requires a 1-40 character simple C PROGRAM-ID, without hyphens, literals or reserved namespace"))?;
        const KEYWORDS: &[&str] = &[
            "auto", "break", "case", "char", "const", "continue", "default", "do", "double",
            "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long",
            "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct",
            "switch", "typedef", "union", "unsigned", "void", "volatile", "while",
        ];
        if tokens.get(index + 3).is_none_or(|token| token.word != ".")
            || KEYWORDS.contains(&entry)
            || entry
                == format!(
                    "{}_sql_step",
                    self.prefix.to_ascii_lowercase().replace('-', "_")
                )
        {
            return Err(fail(
                token.at,
                "Native producer requires an unadorned, non-reserved PROGRAM-ID distinct from its C bridge",
            ));
        }
        Ok(entry)
    }
    /// The existing GnuCOBOL profile passes its LINKAGE pointer by reference.
    /// The calling convention is specific to this compiler profile.
    pub fn c_header(&self) -> Result<String, Diagnostic> {
        let entry = self.c_entry_symbol()?;
        let namespace = self.prefix.to_ascii_lowercase().replace('-', "_");
        Ok(format!(
            "/* Generated COBSQL2/GnuCOBOL entry. Borrow the context only for this call. */\n#ifndef L400_COBSQL_{}_ENTRY_H\n#define L400_COBSQL_{}_ENTRY_H\n{}\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\nint {entry}(const l400_cobsql_context_v1 **context);\nuint32_t {namespace}_sql_step(const l400_cobsql_context_v1 *, uint32_t, uint8_t *, uint32_t);\n#ifdef __cplusplus\n}}\n#endif\n#endif\n",
            namespace.to_ascii_uppercase(),
            namespace.to_ascii_uppercase(),
            generate::CONTEXT_HEADER
        ))
    }
    pub fn decode_frame(&self, bytes: &[u8]) -> Result<HostFrame, Diagnostic> {
        let values = self
            .record
            .decode(bytes)
            .map_err(|e| fail(Span::START, e.to_string()))?;
        self.metadata.host_frame(&values)
    }
    pub fn encode_frame(&self, frame: &HostFrame) -> Result<Vec<u8>, Diagnostic> {
        runtime::validate_frame(&self.metadata.program, frame)?;
        let values = self
            .hosts
            .iter()
            .map(|h| frame.text(&h.alias).map(|v| (h.alias.clone(), v)))
            .collect::<Result<Values, _>>()?;
        self.record
            .encode(&values)
            .map_err(|e| fail(Span::START, e.to_string()))
    }
}
fn declarations_to_hosts(tokens: &[source::Token]) -> Result<Vec<Host>, Diagnostic> {
    let mut hosts = vec![];
    let mut i = 0;
    let mut names = BTreeMap::new();
    while i < tokens.len() {
        let start = &tokens[i];
        if start.word == "." {
            i += 1;
            continue;
        }
        let end = tokens[i..]
            .iter()
            .position(|t| t.word == ".")
            .map(|n| i + n)
            .ok_or_else(|| fail(start.at, "Host declaration needs a period"))?;
        let ts = &tokens[i..end];
        let w = ts.iter().map(|t| t.word.as_str()).collect::<Vec<_>>();
        if w.len() < 7 || w[0] != "01" || w[2] != "PIC" {
            return Err(fail(
                start.at,
                "Only scalar level01 PIC host declarations are supported",
            ));
        }
        let name = w[1];
        if name.len() > 30
            || !name.as_bytes()[0].is_ascii_alphabetic()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || name.ends_with('-')
            || name.contains("--")
            || names.insert(name.to_string(), ()).is_some()
        {
            return Err(fail(ts[1].at, "Invalid or duplicate COBOL SQL host name"));
        }
        let number = |n: usize| -> Result<u32, Diagnostic> {
            w.get(n)
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| fail(start.at, "Explicit positive PIC size required"))
        };
        let (native, picture) = if w[3] == "X" && w[4] == "(" && w[6] == ")" && w.len() == 7 {
            let n = number(5)?;
            if n > 255 {
                return Err(fail(start.at, "PIC X exceeds255"));
            }
            (Type::Character(n as usize), format!("PIC X({n})"))
        } else if w[3] == "S9" && w[4] == "(" && w[6] == ")" {
            let a = number(5)?;
            if w.len() == 8 && w[7] == "COMP-5" && a == 4 {
                (Type::Integer16, "PIC S9(4) COMP-5".into())
            } else {
                let (scale, valid) = if w.len() == 8 && w[7] == "COMP-3" {
                    (0, true)
                } else if w.len() == 12
                    && w[7] == "V9"
                    && w[8] == "("
                    && w[10] == ")"
                    && w[11] == "COMP-3"
                {
                    (number(9)?, true)
                } else {
                    (0, false)
                };
                if !valid {
                    return Err(fail(
                        start.at,
                        "PIC supports signed COMP-3 with explicit sizes, or S9(4) COMP-5 indicators",
                    ));
                }
                let p = a
                    .checked_add(scale)
                    .ok_or_else(|| fail(start.at, "PIC precision overflow"))?;
                let d = DecimalType::new(p, scale).map_err(|e| fail(start.at, e.to_string()))?;
                (
                    Type::Packed(d),
                    if scale == 0 {
                        format!("PIC S9({a}) COMP-3")
                    } else {
                        format!("PIC S9({a})V9({scale}) COMP-3")
                    },
                )
            }
        } else {
            return Err(fail(start.at, "Unsupported COBOL SQL PIC/USAGE"));
        };
        hosts.push(Host {
            name: name.into(),
            alias: format!("H{}", hosts.len()),
            kind: HostType::of(native),
            picture,
            at: start.at,
            native,
        });
        if hosts.len() > 128 {
            return Err(fail(start.at, "At most128 COBOL SQL hosts"));
        }
        i = end + 1;
    }
    if hosts.is_empty() {
        return Err(fail(Span::START, "No COBOL SQL host declarations"));
    }
    Ok(hosts)
}
fn alias_hosts(mut raw: Raw, hosts: &[Host]) -> Result<Raw, Diagnostic> {
    let mut out = vec![];
    let mut i = 0;
    while i < raw.tokens.len() {
        let token = &raw.tokens[i];
        out.push(token.clone());
        i += 1;
        if token.kind != K::Colon {
            continue;
        }
        let t = raw
            .tokens
            .get(i)
            .ok_or_else(|| fail(token.at, "Missing COBOL host after ':'"))?;
        if t.start != token.end {
            return Err(fail(token.at, "COBOL host must follow ':' immediately"));
        }
        let start = t.start;
        let mut end = start;
        while raw
            .text
            .as_bytes()
            .get(end)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')
        {
            end += 1;
        }
        let name = raw.text[start..end].to_ascii_uppercase();
        let host = hosts
            .iter()
            .find(|h| h.name == name)
            .ok_or_else(|| fail(token.at, format!("Unknown COBOL host {name}")))?;
        out.push(SqlToken {
            kind: K::Word(host.alias.clone()),
            start,
            end,
            at: t.at,
        });
        while raw.tokens.get(i).is_some_and(|t| t.start < end) {
            i += 1;
        }
        if raw.tokens.get(i).is_some_and(|t| {
            matches!(&t.kind, K::Dot)
                || (t.start == end && t.kind == K::Left)
                || matches!(&t.kind,K::Word(w) if w=="OF"||w=="IN")
                    && raw
                        .tokens
                        .get(i + 1)
                        .is_some_and(|n| matches!(n.kind, K::Word(_)))
        }) {
            return Err(fail(
                token.at,
                "Qualified or subscripted COBOL hosts are unsupported",
            ));
        }
    }
    raw.tokens = out;
    Ok(raw)
}
