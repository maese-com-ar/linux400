//! Use the same located statements, conditions and declarations as clc.
//! Lower only operations with no host effects. Never dispatch a CL command.
use super::*;
use clc::{
    ast::{Command, Condition as Test, Parameter, RelationalOperator, Statement, Value as Operand},
    declarations::{Spec, named, specification},
    expressions::Expression,
};

fn atom(value: &Operand) -> Result<Expr> {
    Ok(match value {
        Operand::Variable(name) => Expr::Var(format!("&{name}")),
        Operand::StringLiteral(text) => Expr::Literal(Value::Text(text.clone())),
        Operand::Identifier(text) => Expr::Literal(Value::number(text)?),
        _ => return Err("unsupported CL scalar".into()),
    })
}

fn arithmetic(value: &Expression) -> Result<Expr> {
    Ok(match value {
        Expression::Leaf(v) => return atom(v),
        Expression::Binary(op, l, r) => Expr::binary(*op, arithmetic(l)?, arithmetic(r)?),
        Expression::Unary(op, v) => Expr::binary(*op, Expr::zero(), arithmetic(v)?),
    })
}

fn condition(test: &Test) -> Result<Condition> {
    Ok(match test {
        Test::Logical(name) => Condition::Compare(
            Expr::Var(format!("&{name}")),
            RelationalOperator::Ne,
            Expr::zero(),
        ),
        Test::Relational {
            left,
            operator,
            right,
        } => Condition::Compare(
            atom(left)?,
            RelationalOperator::parse(operator).ok_or("unknown comparison")?,
            atom(right)?,
        ),
        Test::And(l, r) => Condition::And(Box::new(condition(l)?), Box::new(condition(r)?)),
        Test::Or(l, r) => Condition::Or(Box::new(condition(l)?), Box::new(condition(r)?)),
        Test::Not(value) => Condition::Not(Box::new(condition(value)?)),
    })
}

fn assigned(value: &Operand) -> Result<Expr> {
    if clc::logical_values::candidate(value) {
        return Ok(Expr::Truth(Box::new(condition(
            &clc::logical_values::parse(value)?,
        )?)));
    }
    if let Operand::List(_) = value {
        return arithmetic(&clc::expressions::parse(value)?);
    }
    atom(value)
}

fn command(line: usize, cmd: &Command, plan: &mut Builder) -> Result<()> {
    let execute = match cmd.name.as_str() {
        "PGM" | "ENDPGM" => return Ok(()),
        "DCL" | "CHGVAR" => {
            let Some(Operand::Variable(var)) = named(cmd, "VAR") else {
                return Err("expected VAR".into());
            };
            let name = format!("&{var}");
            let expression = named(cmd, "VALUE")
                .or_else(|| named(cmd, "VAL"))
                .map(assigned)
                .transpose()?;
            if cmd.name == "DCL" {
                let kind = match specification(cmd, false)? {
                    Spec::Integer(n) => Kind::Int(n),
                    Spec::Logical => Kind::Logical,
                    Spec::Character(n) => Kind::Text(n),
                    Spec::Decimal(d, p) if d <= 18 => Kind::Decimal {
                        digits: d as u32,
                        places: p as u32,
                        signed: true,
                    },
                    _ => {
                        return Err(
                            "use an explicit scalar type and length (DEC up to 18 digits)".into(),
                        );
                    }
                };
                let default = if matches!(kind, Kind::Text(_)) {
                    Expr::Literal(Value::Text(String::new()))
                } else {
                    Expr::zero()
                };
                return plan.define(line, name, kind, expression.unwrap_or(default));
            }
            Action::Set(name, expression.ok_or("missing VALUE")?)
        }
        "SNDPGMMSG" => Action::Write(vec![atom(named(cmd, "MSG").ok_or("use MSG(value)")?)?]),
        "LEAVE" | "ITERATE" => return plan.transfer(line, cmd.name == "LEAVE"),
        "RETURN" => Action::Return(None),
        _ => return Err("unsupported CL command".into()),
    };
    plan.emit(line, execute);
    Ok(())
}

fn statements(
    items: &[Statement],
    locations: &mut std::vec::IntoIter<usize>,
    plan: &mut Builder,
) -> Result<()> {
    for item in items {
        let line = locations.next().ok_or("Missing CL source location")?;
        match item {
            Statement::Command(cmd) => {
                command(line, cmd, plan).map_err(|e| format!("Line {line}  {e}"))?
            }
            Statement::If {
                condition: test,
                then_branch,
                else_branch,
            } => {
                plan.begin(line, condition(test)?, false)?;
                statements(then_branch, locations, plan)?;
                if !else_branch.is_empty() {
                    plan.alternative(line)?;
                    statements(else_branch, locations, plan)?;
                }
                plan.end(line, Some(false))?;
            }
            Statement::While {
                condition: test,
                body,
                until,
            } => {
                let test = condition(test)?;
                plan.begin(
                    line,
                    if *until {
                        Condition::Not(Box::new(test))
                    } else {
                        test
                    },
                    true,
                )?;
                statements(body, locations, plan)?;
                plan.end(line, Some(true))?;
            }
            Statement::MonMsg { .. } => return Err(format!("Line {line}  MONMSG requires a job")),
        }
    }
    Ok(())
}

pub(super) fn prepare(lines: &[String], plan: &mut Builder) -> Result<()> {
    let source = lines.join("\n");
    // Bound nesting before the compiler constructs and drops a recursive AST.
    let clean = l400::cl::strip_comments(&source).map_err(|err| err.message.to_string())?;
    if clean
        .lines()
        .filter(|line| {
            let line = line.trim_start().to_ascii_uppercase();
            ["IF", "DO"].iter().any(|word| line.starts_with(word))
        })
        .count()
        > 64
        || lines.iter().any(|s| s.matches('(').count() > 48)
    {
        return Err("Too many CL blocks or nested operands".into());
    }
    let (program, lines) = clc::parser::parse_located(&source).map_err(|e| e.to_string())?;
    if !matches!(program.commands.first(),Some(c) if c.name=="PGM")
        || !matches!(program.commands.last(),Some(c) if c.name=="ENDPGM")
    {
        return Err("Local CL requires PGM through ENDPGM".into());
    }
    for (i, (cmd, line)) in program.commands.iter().zip(&lines).enumerate() {
        let allowed: &[&str] = match cmd.name.as_str() {
            "PGM" if i == 0 => &[],
            "ENDPGM" if i + 1 == lines.len() => &[],
            "DCL" => &["VAR", "TYPE", "LEN", "VALUE"],
            "CHGVAR" => &["VAR", "VALUE", "VAL"],
            "SNDPGMMSG" => &["MSG"],
            "IF" => &["THEN", "COND"],
            "DOWHILE" | "DOUNTIL" => &["COND"],
            "LEAVE" | "ITERATE" | "RETURN" => &[],
            _ => {
                return Err(format!(
                    "Line {line}  {} is outside local debugging",
                    cmd.name
                ));
            }
        };
        let mut keys = BTreeSet::new();
        for arg in &cmd.parameters {
            if !matches!(arg,Parameter::Named(name,_) if allowed.contains(&name.as_str())&&keys.insert(name))
            {
                return Err(format!(
                    "Line {line}  Unsupported parameter in {}",
                    cmd.name
                ));
            }
        }
        if named(cmd, "VALUE").is_some() && named(cmd, "VAL").is_some() {
            return Err(format!("Line {line}  Use either VALUE or VAL"));
        }
    }
    let mut locations = lines.into_iter();
    statements(&program.statements, &mut locations, plan)?;
    if locations.next().is_some() {
        return Err("Unused CL locations".into());
    }
    Ok(())
}
