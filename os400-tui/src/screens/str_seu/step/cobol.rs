//! Free GnuCOBOL elementary fields. Decimal storage is exact. Unsupported
//! pictures, implicit scope endings and nonlocal verbs fail at preparation.
use super::syntax::{comparison, expression, name, quoted};
use super::*;

fn width(s: &str, letter: char) -> Result<u32> {
    if !s.is_empty() && s.chars().all(|c| c == letter) {
        return Ok(s.len() as u32);
    }
    s.strip_prefix(letter)
        .and_then(|s| s.strip_prefix('('))
        .and_then(|s| s.strip_suffix(')'))
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| (1..=512).contains(n))
        .ok_or_else(|| "invalid PICTURE".into())
}
fn picture(s: &str) -> Result<Kind> {
    if s.starts_with('X') {
        return Ok(Kind::Text(width(s, 'X')? as usize));
    }
    let signed = s.starts_with('S');
    let s = s.strip_prefix('S').unwrap_or(s);
    let (whole, places) = if let Some((left, right)) = s.split_once('V') {
        (left, width(right, '9')?)
    } else {
        (s, 0)
    };
    let digits = width(whole, '9')? + places;
    if digits > 18 {
        return Err("PICTURE exceeds 18 digits".into());
    }
    Ok(Kind::Decimal {
        digits,
        places,
        signed,
    })
}
fn scalar(s: &str) -> Result<Expr> {
    let s = s.trim();
    if s.starts_with(['"', '\'']) {
        return quoted(s, s.as_bytes()[0] as char);
    }
    if matches!(s, "ZERO" | "ZEROS") {
        return Ok(Expr::zero());
    }
    expression(s, false)
}
fn field(s: &str, line: usize, plan: &mut Builder) -> Result<()> {
    let (spec, value) = s
        .split_once(" VALUE ")
        .map_or((s, None), |(left, right)| (left, Some(right)));
    let spec: Vec<_> = spec.split_whitespace().collect();
    let [level, var, pic, format] = spec.as_slice() else {
        return Err("use 01 name PIC ... VALUE ...".into());
    };
    if !matches!(*level, "01" | "77") || !matches!(*pic, "PIC" | "PICTURE") || !name(var, false) {
        return Err("use an elementary 01 or 77 item".into());
    }
    let kind = picture(format)?;
    let initial = if let Some(raw) = value {
        scalar(raw)?
    } else if matches!(kind, Kind::Text(_)) {
        Expr::Literal(Value::Text(String::new()))
    } else {
        Expr::zero()
    };
    plan.define(line, var.to_string(), kind, initial)
}

fn verb(s: &str, line: usize, plan: &mut Builder) -> Result<()> {
    let op = if let Some(expr) = s.strip_prefix("IF ") {
        return plan.begin(
            line,
            comparison(expr.strip_suffix(" THEN").unwrap_or(expr), false)?,
            false,
        );
    } else if s == "ELSE" {
        return plan.alternative(line);
    } else if s == "END-IF" {
        return plan.end(line, Some(false));
    } else if let Some(expr) = s.strip_prefix("PERFORM UNTIL ") {
        return plan.begin(
            line,
            Condition::Not(Box::new(comparison(expr, false)?)),
            true,
        );
    } else if s == "END-PERFORM" {
        return plan.end(line, Some(true));
    } else if matches!(s, "STOP RUN" | "GOBACK") {
        Action::Return(None)
    } else if let Some(text) = s.strip_prefix("DISPLAY ") {
        Action::Write(vec![scalar(text)?])
    } else {
        let (verb, body) = s.split_once(' ').ok_or("expected COBOL statement")?;
        let (var, value) = if verb == "COMPUTE" {
            let (var, expr) = body
                .split_once('=')
                .ok_or("use COMPUTE name = expression")?;
            (var.trim(), expression(expr, false)?)
        } else {
            let (marker, op) = match verb {
                "ADD" => (" TO ", Some('+')),
                "SUBTRACT" => (" FROM ", Some('-')),
                "MULTIPLY" => (" BY ", Some('*')),
                "MOVE" => (" TO ", None),
                _ => return Err("verb outside local debugger".into()),
            };
            let (source, target) = body
                .rsplit_once(marker)
                .ok_or("expected an elementary receiver")?;
            let var = target.trim();
            let value = scalar(source)?;
            (
                var,
                if let Some(op) = op {
                    Expr::binary(op, Expr::Var(var.into()), value)
                } else {
                    value
                },
            )
        };
        if !name(var, false) {
            return Err("invalid receiver".into());
        }
        Action::Set(var.into(), value)
    };
    plan.emit(line, op);
    Ok(())
}

pub(super) fn prepare(lines: &[String], plan: &mut Builder) -> Result<()> {
    enum Phase {
        Header,
        Id,
        Data,
        Storage,
        Fields,
        Body,
        End,
    }
    use Phase::*;
    let mut phase = Header;
    let mut id = None;
    for (i, raw) in lines.iter().enumerate() {
        let line = i + 1;
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with("*>") {
            continue;
        }
        // Preserve case inside literals.
        let boundary = raw.find(['\'', '"']).unwrap_or(raw.len());
        let text = raw[..boundary].to_ascii_uppercase() + &raw[boundary..];
        let s = text.strip_suffix('.').unwrap_or(&text).trim();
        phase = match phase {
            Header if text == "IDENTIFICATION DIVISION." => Id,
            Id if text.ends_with('.') && s.starts_with("PROGRAM-ID.") => {
                let value = s["PROGRAM-ID.".len()..].trim();
                if !name(value, false) {
                    return Err(format!("Line {line}  Invalid PROGRAM-ID"));
                }
                id = Some(value.to_owned());
                Data
            }
            Data if text == "DATA DIVISION." => Storage,
            Storage if text == "WORKING-STORAGE SECTION." => Fields,
            Data | Fields if text == "PROCEDURE DIVISION." => Body,
            Fields if text.ends_with('.') => {
                field(s, line, plan).map_err(|e| format!("Line {line}  {e}"))?;
                Fields
            }
            Body if s
                .strip_prefix("END PROGRAM ")
                .is_some_and(|v| Some(v) == id.as_deref())
                && text.ends_with('.') =>
            {
                End
            }
            Body => {
                verb(s, line, plan).map_err(|e| format!("Line {line}  {e}"))?;
                if text.ends_with('.') && plan.in_block() {
                    return Err(format!(
                        "Line {line}  Close the scope explicitly before a period"
                    ));
                }
                Body
            }
            _ => {
                return Err(format!(
                    "Line {line}  Expected free COBOL with elementary items"
                ));
            }
        };
    }
    if !matches!(phase, Body | End) {
        return Err("Missing PROCEDURE DIVISION".into());
    }
    Ok(())
}
