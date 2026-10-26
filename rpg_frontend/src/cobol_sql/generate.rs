use super::source::{Block, Token};
use super::*;
use crate::sql::InstructionKind;
use std::fmt::Write;
pub(super) const CONTEXT_HEADER: &str = include_str!("../../include/l400_cobsql_v1.h");
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    pub storage: String,
    pub paragraphs: String,
    pub edits: Vec<(usize, usize, String)>,
}
pub(super) fn parts(
    p: &CobolSqlProgram,
    data: &[Block],
    sql: &[Block],
) -> Result<Parts, Diagnostic> {
    let prefix = &p.prefix;
    let wire = format!("{prefix}-WIRE");
    let copy = p
        .record
        .cobol_bindings(&wire)
        .map_err(|e| fail(Span::START, e.to_string()))?;
    let mut storage = format!(
        "\n*> Generated COBSQL2 working storage, no connection or transaction ownership.\n{}{}01 {prefix}-STATUS BINARY-LONG UNSIGNED VALUE 0.\n",
        copy.record, copy.storage
    );
    for h in &p.hosts {
        writeln!(storage, "01 {prefix}-OUT-{} {}.", h.alias, h.picture).unwrap();
        if let Some((digits, scale)) = numeric(h) {
            writeln!(
                storage,
                "01 {prefix}-EDIT-{} PIC -({digits})9{}.",
                h.alias,
                if scale == 0 {
                    String::new()
                } else {
                    format!(".{}", "9".repeat(scale as usize))
                }
            )
            .unwrap();
        }
    }
    let mut paragraphs = format!(
        "\n{prefix}-END.\n    GOBACK.\n{}\n{prefix}-PACK.\n    MOVE 0 TO {prefix}-STATUS\n    PERFORM {wire}-INIT\n",
        copy.procedures
    );
    for h in &p.hosts {
        let a = &h.alias;
        let name = &h.name;
        if numeric(h).is_some() {
            writeln!(paragraphs,"    IF {name} = 0 MOVE 0 TO {prefix}-EDIT-{a}\n    ELSE MOVE {name} TO {prefix}-EDIT-{a} END-IF\n    MOVE FUNCTION TRIM({prefix}-EDIT-{a} LEADING) TO {wire}-VALUE\n    COMPUTE {wire}-LENGTH = FUNCTION LENGTH(FUNCTION TRIM({prefix}-EDIT-{a} LEADING)) END-COMPUTE").unwrap();
        } else {
            writeln!(
                paragraphs,
                "    MOVE {name} TO {wire}-VALUE\n    MOVE {} TO {wire}-LENGTH",
                match h.native {
                    Type::Character(n) => n,
                    _ => unreachable!(),
                }
            )
            .unwrap();
        }
        writeln!(paragraphs,"    PERFORM {wire}-SET-{a}\n    IF {wire}-STATUS NOT = 0 MOVE 2 TO {prefix}-STATUS\n        EXIT PARAGRAPH END-IF").unwrap();
    }
    writeln!(paragraphs, "    .\n{prefix}-UNPACK.").unwrap();
    for h in &p.hosts {
        let a = &h.alias;
        writeln!(paragraphs,"    PERFORM {wire}-GET-{a}\n    IF {wire}-STATUS NOT = 0 MOVE 3 TO {prefix}-STATUS\n        EXIT PARAGRAPH END-IF").unwrap();
        if numeric(h).is_some() {
            writeln!(paragraphs,"    COMPUTE {prefix}-OUT-{a} = FUNCTION NUMVAL({wire}-VALUE(1:{wire}-LENGTH))\n        ON SIZE ERROR MOVE 3 TO {prefix}-STATUS EXIT PARAGRAPH\n    END-COMPUTE").unwrap();
        } else {
            writeln!(
                paragraphs,
                "    MOVE {wire}-VALUE(1:{}) TO {prefix}-OUT-{a}",
                match h.native {
                    Type::Character(n) => n,
                    _ => unreachable!(),
                }
            )
            .unwrap();
        }
    }
    for h in &p.hosts {
        writeln!(
            paragraphs,
            "    MOVE {prefix}-OUT-{} TO {}",
            h.alias, h.name
        )
        .unwrap();
    }
    paragraphs.push_str("    .\n");
    let c = prefix.to_ascii_lowercase().replace('-', "_");
    let instructions = p.metadata.instructions();
    for (n, instruction) in instructions.iter().enumerate() {
        if matches!(instruction.kind(), InstructionKind::DeclareCursor { .. }) {
            continue;
        }
        writeln!(paragraphs,"{prefix}-STMT-{n}.\n    PERFORM {prefix}-PACK\n    IF {prefix}-STATUS = 0\n        CALL STATIC \"{c}_sql_step\" USING\n            BY VALUE {prefix}-CONTEXT\n            BY VALUE SIZE 4 {n}\n            BY REFERENCE {wire}-RECORD\n            BY VALUE SIZE 4 {wire}-RECORD-BYTES\n            RETURNING {prefix}-STATUS\n        END-CALL\n        IF {prefix}-STATUS < 2 PERFORM {prefix}-UNPACK END-IF\n    END-IF.\n").unwrap();
    }
    let mut edits = vec![];
    for b in data {
        let mut end = b.end;
        let bytes = p.source.as_bytes();
        while bytes.get(end).is_some_and(u8::is_ascii_whitespace) {
            end += 1;
        }
        if bytes.get(end) == Some(&b'.') {
            end += 1;
        } else {
            end = b.end;
        }
        edits.push((b.start, end, String::new()));
    }
    for (n, b) in sql.iter().enumerate() {
        let text = if matches!(
            instructions[n].kind(),
            InstructionKind::DeclareCursor { .. }
        ) {
            "CONTINUE".into()
        } else {
            format!("PERFORM {prefix}-STMT-{n}")
        };
        edits.push((b.start, b.end, text));
    }
    Ok(Parts {
        storage,
        paragraphs,
        edits,
    })
}
pub(super) fn cobol(
    p: &CobolSqlProgram,
    tokens: &[Token],
    _data: &[Block],
    _sql: &[Block],
    procedure: usize,
    finish: usize,
) -> Result<String, Diagnostic> {
    let prefix = &p.prefix;
    let Parts {
        storage,
        paragraphs,
        mut edits,
    } = p.parts.clone();
    edits.push((tokens[procedure].start,tokens[procedure+2].end,format!("{storage}\nLINKAGE SECTION.\n01 {prefix}-CONTEXT USAGE POINTER.\nPROCEDURE DIVISION USING {prefix}-CONTEXT")));
    // The original period after PROCEDURE DIVISION remains part of its replacement.
    edits.last_mut().unwrap().2.push('.');
    edits.push((tokens[finish].start, tokens[finish].start, paragraphs));
    edits.sort_by_key(|e| e.0);
    let mut out = String::from(">>SOURCE FORMAT FREE\n");
    let mut from = 0;
    for (start, end, text) in edits {
        if start < from {
            return Err(fail(Span::START, "Overlapping COBOL precompiler sections"));
        }
        out.push_str(&p.source[from..start]);
        out.push_str(&text);
        from = end;
    }
    out.push_str(&p.source[from..]);
    if out.len() > 4 * 1024 * 1024 {
        return Err(fail(Span::START, "Generated COBOL exceeds4MiB"));
    }
    Ok(out)
}
fn numeric(h: &Host) -> Option<(u32, u32)> {
    match h.native {
        Type::Integer16 => Some((5, 0)),
        Type::Packed(d) => Some((d.precision() - d.scale(), d.scale())),
        _ => None,
    }
}
pub(super) fn c_bridge(p: &CobolSqlProgram) -> String {
    let n = p.prefix.to_ascii_lowercase().replace('-', "_");
    let mut out = format!(
        "/* Generated borrowed, same-thread COBSQL2 bridge. No retained pointers or installed runtime. */\n{CONTEXT_HEADER}\n#include <string.h>\n"
    );
    writeln!(out, "static const uint8_t {n}_contract[] = {{").unwrap();
    for bytes in p.contract().bytes().collect::<Vec<_>>().chunks(24) {
        for b in bytes {
            write!(out, "{b},").unwrap();
        }
        out.push('\n');
    }
    writeln!(out,"}};\nuint32_t {n}_sql_step(const l400_cobsql_context_v1 *ctx,uint32_t index,uint8_t *record,uint32_t length) {{\n    if (ctx == NULL || ctx->abi_version != 1 || ctx->contract == NULL || ctx->data == NULL || ctx->step == NULL || record == NULL || length != {}u || index >= {}u) return 3;\n    if (ctx->contract_length != sizeof({n}_contract) || memcmp(ctx->contract,{n}_contract,sizeof({n}_contract)) != 0) return 3;\n    return ctx->step(ctx->data,index,record,length);\n}}",p.record.record_len(),p.metadata.instructions().len()).unwrap();
    out
}
