use super::{BoundStatement, Host, HostFrame, HostType, Mode, Parameter, SqlPlan};
use crate::{Diagnostic, Number, Symbol, Type, Value, fail, runtime};
fn symbol<'a>(frame: &'a HostFrame, host: &Host) -> Result<&'a Symbol, Diagnostic> {
    let s = frame
        .inner
        .symbols
        .get(&host.name)
        .ok_or_else(|| fail(host.at, "Host is missing from this frame"))?;
    if s.kind != host.native {
        return Err(fail(
            host.at,
            "Host frame type differs from precompiled statement",
        ));
    }
    if let Some(name) = &host.indicator
        && !frame
            .inner
            .symbols
            .get(name)
            .is_some_and(|s| s.kind == Type::Integer16)
    {
        return Err(fail(
            host.at,
            "NULL indicator is missing or has a different type",
        ));
    }
    Ok(s)
}
fn indicator(frame: &HostFrame, host: &Host) -> Option<i128> {
    host.indicator
        .as_ref()
        .map(|name| match frame.inner.values[name] {
            Value::Number(n) => n.coefficient,
            _ => unreachable!("indicator type checked"),
        })
}
impl SqlPlan {
    /// Check input and output declarations before dispatching to a database.
    pub fn validate_frame(&self, frame: &HostFrame) -> Result<(), Diagnostic> {
        for host in self.parameters.iter().chain(&self.targets) {
            symbol(frame, host)?;
        }
        Ok(())
    }
    /// Bind a typed host snapshot to positional TEXT parameters. Does not send SQL.
    pub fn bind(&self, frame: &HostFrame) -> Result<BoundStatement, Diagnostic> {
        let mut parameters = vec![];
        for host in &self.parameters {
            symbol(frame, host)?;
            let text = if indicator(frame, host).is_some_and(|n| n < 0) {
                None
            } else if host.kind == HostType::Boolean {
                Some(
                    if frame.inner.indicator(&host.name)? {
                        "true"
                    } else {
                        "false"
                    }
                    .into(),
                )
            } else {
                Some(frame.text(&host.name)?)
            };
            parameters.push(Parameter {
                host: host.name.clone(),
                kind: host.kind,
                text,
            });
        }
        Ok(BoundStatement {
            query: self.query.clone(),
            parameters,
            parts: self.parts.clone(),
        })
    }
    /// Apply one explicitly supplied row. Row acquisition/cardinality belongs to
    /// the future database executor; this is a result binding operation only.
    pub fn apply_row(
        &self,
        frame: &mut HostFrame,
        row: &[Option<String>],
    ) -> Result<(), Diagnostic> {
        if self.mode != Mode::SelectInto || row.len() != self.targets.len() {
            return Err(fail(
                self.at,
                "Row binding requires SELECT INTO and the exact target count",
            ));
        }
        let mut values = frame.inner.values.clone();
        for (host, cell) in self.targets.iter().zip(row) {
            symbol(frame, host)?;
            let is_null = cell.is_none();
            if let Some(text) = cell {
                let value = output(host, text)?;
                values.insert(host.name.clone(), value);
            } else if host.indicator.is_none() {
                return Err(fail(
                    host.at,
                    "NULL output requires an explicit INT(5) indicator",
                ));
            }
            if let Some(name) = &host.indicator {
                values.insert(
                    name.clone(),
                    Value::Number(Number {
                        coefficient: if is_null { -1 } else { 0 },
                        scale: 0,
                    }),
                );
            }
        }
        frame.inner.values = values;
        Ok(())
    }
}
fn output(host: &Host, text: &str) -> Result<Value, Diagnostic> {
    let value = match host.native {
        Type::Character(_) => {
            if text.len() > 4096 {
                return Err(fail(host.at, "SQL text exceeds host profile limit"));
            }
            Value::Text(text.into())
        }
        Type::Indicator => Value::Boolean(match text {
            "t" | "true" => true,
            "f" | "false" => false,
            _ => {
                return Err(fail(
                    host.at,
                    "Expected PostgreSQL boolean text t/f or true/false",
                ));
            }
        }),
        Type::Packed(_) | Type::Integer16 => {
            if text.len() > 128 {
                return Err(fail(host.at, "SQL numeric exceeds bounded host profile"));
            }
            let (negative, raw) = text.strip_prefix('-').map_or((false, text), |s| (true, s));
            let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
            if whole.is_empty()
                || !whole.bytes().all(|b| b.is_ascii_digit())
                || !fraction.bytes().all(|b| b.is_ascii_digit())
                || (raw.contains('.') && fraction.is_empty())
            {
                return Err(fail(
                    host.at,
                    "SQL numeric must be plain decimal; no exponent/NaN/Infinity",
                ));
            }
            let mut n = runtime::literal(raw, host.at)?;
            if negative {
                n.coefficient = -n.coefficient;
            }
            Value::Number(n)
        }
    };
    runtime::coerce(host.native, value, host.at)
}
