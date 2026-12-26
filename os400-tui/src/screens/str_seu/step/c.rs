//! C scalar profile. The entry point is main(void). No includes other than
//! stdio, addresses, function calls, uninitialized reads or implicit casts.
use super::syntax::{comparison, expression, name, quoted};
use super::*;

fn statement(body: &str, line: usize, plan: &mut Builder) -> Result<()> {
    if body == "}" {
        return plan.end(line, None);
    }
    if let Some(tail) = body.strip_prefix('}').map(str::trim)
        && tail.strip_suffix('{').is_some_and(|s| s.trim() == "else")
    {
        return plan.alternative(line);
    }
    if let Some(block) = body.strip_suffix('{').map(str::trim) {
        let (key, rest) = block.split_once('(').ok_or("expected if or while")?;
        let is_loop = match key.trim() {
            "while" => true,
            "if" => false,
            _ => return Err("expected if or while".into()),
        };
        let test = rest.strip_suffix(')').ok_or("missing ')'")?;
        return plan.begin(line, comparison(test, true)?, is_loop);
    }
    let body = body.strip_suffix(';').ok_or("expected ';'")?.trim();
    let action = if let Some(expr) = body.strip_prefix("return ") {
        Action::Return(Some(expression(expr, true)?))
    } else if let Some(declaration) = body.strip_prefix("int ") {
        let (var, init) = declaration
            .split_once('=')
            .ok_or("initialize each int explicitly")?;
        let var = var.trim();
        if !name(var, true)
            || matches!(
                var,
                "if" | "while" | "int" | "return" | "main" | "break" | "continue" | "else"
            )
        {
            return Err("invalid int name".into());
        }
        return plan.define(line, var.into(), Kind::Int(4), expression(init, true)?);
    } else if body == "continue" || body == "break" {
        return plan.transfer(line, body == "break");
    } else if let Some(text) = body.strip_prefix("puts(").and_then(|v| v.strip_suffix(')')) {
        Action::Write(vec![quoted(text.trim(), '"')?])
    } else if let Some(expr) = body
        .strip_prefix("printf(")
        .and_then(|v| v.strip_suffix(')'))
    {
        let (fmt, expr) = expr.split_once(',').ok_or("use printf with one integer")?;
        if !matches!(fmt.trim(), "\"%d\"" | "\"%d\\n\"") {
            return Err("use the %d format".into());
        }
        Action::Write(vec![expression(expr, true)?])
    } else {
        let (var, op, expr) =
            if let Some(op) = body.strip_suffix("++").or_else(|| body.strip_suffix("--")) {
                (
                    op.trim(),
                    Some(if body.ends_with("++") { '+' } else { '-' }),
                    Expr::Literal(Value::integer(1)),
                )
            } else {
                let (target, value) = body.split_once('=').ok_or("expected a scalar assignment")?;
                let operator = target.chars().last().filter(|c| "+-*/".contains(*c));
                let name = if operator.is_some() {
                    &target[..target.len() - 1]
                } else {
                    target
                };
                (name.trim(), operator, expression(value, true)?)
            };
        if !name(var, true) {
            return Err("expected one int variable".into());
        }
        let value = if let Some(op) = op {
            Expr::binary(op, Expr::Var(var.into()), expr)
        } else {
            expr
        };
        Action::Set(var.into(), value)
    };
    plan.emit(line, action);
    Ok(())
}
pub(super) fn prepare(lines: &[String], plan: &mut Builder) -> Result<()> {
    let mut started = false;
    let mut ended = false;
    for (i, text) in lines.iter().enumerate() {
        let line = i + 1;
        let s = text.trim();
        if s.is_empty() || s.starts_with("//") {
            continue;
        }
        if !started {
            if s == "#include <stdio.h>" {
                continue;
            }
            if !matches!(
                s,
                "int main(void) {" | "int main(void){" | "int main() {" | "int main(){"
            ) {
                return Err(format!("Line {line}  Expected int main(void) {{"));
            }
            started = true;
        } else if ended {
            return Err(format!("Line {line}  Only one main function is supported"));
        } else if s == "}" && !plan.in_block() {
            ended = true;
        } else {
            statement(s, line, plan).map_err(|e| format!("Line {line}  {e}"))?;
        }
    }
    if !ended {
        return Err("Unclosed C main function".into());
    }
    Ok(())
}
