//! Validate all closed block source before retaining selected operations.
use super::{Operation, charge, known_if, operation};
use crate::cl;

struct Parser {
    lines: Vec<Vec<String>>,
    at: usize,
    used: usize,
    operations: Vec<Operation>,
}

fn exactly(tokens: &[String], keyword: &str) -> bool {
    tokens.len() == 1 && tokens[0].eq_ignore_ascii_case(keyword)
}

impl Parser {
    fn group(&mut self, depth: usize, active: bool) -> Result<(), String> {
        if depth >= 16 {
            return Err("CLJOB1 exceeds 16 DO group levels".into());
        }
        self.sequence("ENDDO", depth + 1, active)
    }

    fn command(&mut self, tokens: &[String], depth: usize, active: bool) -> Result<(), String> {
        charge(&mut self.used)?;
        if exactly(tokens, "DO") {
            self.group(depth, active)
        } else {
            let next = operation(tokens)?;
            if active {
                self.operations.push(next);
            }
            Ok(())
        }
    }

    fn sequence(&mut self, end: &str, depth: usize, active: bool) -> Result<(), String> {
        let mut preceding_if = None;
        while let Some(tokens) = self.lines.get(self.at).cloned() {
            self.at += 1;
            if exactly(&tokens, end) {
                if end == "ENDDO" {
                    charge(&mut self.used)?;
                }
                return Ok(());
            }
            if exactly(&tokens, "ENDDO") || exactly(&tokens, "ENDPGM") {
                return Err("Mismatched CLJOB1 group/program delimiter".into());
            }
            charge(&mut self.used)?;
            // Association belongs to this sequence; nested groups cannot lend
            // an IF to an outer ELSE or consume an outer IF's alternative.
            let previous_if = preceding_if.take();
            if tokens.first().is_some_and(|v| v.eq_ignore_ascii_case("IF")) {
                let (selected, command) = known_if::parse(&tokens)?;
                self.command(&command, depth, active && selected)?;
                preceding_if = Some(selected);
            } else if tokens
                .first()
                .is_some_and(|v| v.eq_ignore_ascii_case("ELSE"))
            {
                let selected = previous_if.ok_or("CLJOB1 ELSE requires an adjacent IF")?;
                let command = known_if::parse_else(&tokens)?;
                self.command(&command, depth, active && !selected)?;
            } else if exactly(&tokens, "DO") {
                self.group(depth, active)?;
            } else {
                // Even an inactive or unreachable command is fully validated.
                let next = operation(&tokens)?;
                if active {
                    self.operations.push(next);
                }
            }
        }
        Err(format!("CLJOB1 requires closing {end}"))
    }
}

pub(super) fn compile(source: &str) -> Result<Vec<Operation>, String> {
    let lines = source
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|line| cl::tokenize(line).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    if lines.first().is_none_or(|tokens| !exactly(tokens, "PGM")) {
        return Err("CL plan requires PGM without parameters".into());
    }
    let mut parser = Parser {
        lines,
        at: 1,
        used: 0,
        operations: Vec::new(),
    };
    parser.sequence("ENDPGM", 0, true)?;
    if parser.at != parser.lines.len() {
        return Err("Text after ENDPGM is not accepted".into());
    }
    Ok(parser.operations)
}
