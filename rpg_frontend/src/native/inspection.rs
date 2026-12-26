//! Cooperative stops in an instrumented native entry. The generated code hands
//! over read-only snapshots of live lexical cells. No source interpreter,
//! process attachment, implicit connection or variable writes.
use super::{Kind, Site, SqlBinding};
use crate::{Diagnostic, Span, fail, runtime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const PROTOCOL: &str = "L400RPGDBG1";
pub const MAX_POINTS: usize = 16;
pub const MAX_STOPS: u32 = 256;
pub const MAX_PACKET: usize = 128 * 1024;
pub const MAX_CELLS: usize = 128;
pub const MAX_VALUES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub step: bool,
    pub points: Vec<usize>,
}

impl Control {
    /// The first stop always precedes the first statement.
    pub fn start(text: &str) -> Result<Self, &'static str> {
        if text.len() > 128 {
            return Err("BRKPT must fit in 128 bytes");
        }
        let mut points = Vec::new();
        if !text.eq_ignore_ascii_case("*ENTRY") {
            for token in text.split_ascii_whitespace() {
                let line = token
                    .parse::<usize>()
                    .ok()
                    .filter(|x| (1..=65536).contains(x) && x.to_string() == token)
                    .ok_or("Expected a physical source line in BRKPT")?;
                if points.contains(&line) || points.len() == MAX_POINTS {
                    return Err("BRKPT accepts at most 16 distinct statement lines");
                }
                points.push(line);
            }
            if points.is_empty() {
                return Err("Use BRKPT(*ENTRY) or specify statement lines");
            }
        }
        Ok(Self { step: true, points })
    }
    fn valid(&self, sites: &[usize]) -> bool {
        !sites.is_empty()
            && self.points.len() <= MAX_POINTS
            && self.points.iter().copied().collect::<BTreeSet<_>>().len() == self.points.len()
            && self.points.iter().all(|p| sites.contains(p))
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub name: String,
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub version: String,
    pub sequence: u32,
    pub procedure: String,
    pub line: usize,
    pub column: usize,
    pub variables: Vec<Variable>,
}

type Exchange = fn(&str) -> Result<String, String>;

/// Scoped to a single native invocation, including its procedure calls.
pub struct Driver {
    control: Control,
    sequence: u32,
    sites: &'static [usize],
    exchange: Exchange,
}

impl Driver {
    pub fn attach(
        request: Option<&str>,
        sites: &'static [usize],
        exchange: Exchange,
    ) -> Result<Option<Self>, Diagnostic> {
        let Some(text) = request else {
            return Ok(None);
        };
        let control = Control::start(text).map_err(|e| fail(Span::START, e))?;
        if !control.valid(sites) {
            return Err(fail(
                Span::START,
                "BRKPT requires executable statement lines",
            ));
        }
        Ok(Some(Self {
            control,
            sequence: 0,
            sites,
            exchange,
        }))
    }

    pub fn before(
        &mut self,
        site: Site,
        procedure: &str,
        cells: &[(SqlBinding, Kind)],
    ) -> Result<(), Diagnostic> {
        if !self.control.step && !self.control.points.contains(&site.line) {
            return Ok(());
        }
        let at = site.span();
        if cells.len() > MAX_CELLS || self.sequence == MAX_STOPS {
            return Err(fail(at, "Native inspection limit reached"));
        }
        let mut variables = Vec::with_capacity(cells.len());
        let mut bytes = 0;
        for (cell, kind) in cells {
            let value = runtime::text(kind.checked(at)?, &cell.value(), at)?;
            bytes += value.len();
            if bytes > MAX_VALUES {
                return Err(fail(at, "Native inspection values exceed 64 KiB"));
            }
            let kind = match kind {
                Kind::Character(n) => format!("CHAR({n})"),
                Kind::Packed(p, s) => format!("PACKED({p},{s})"),
                Kind::Integer16 => "INT(5)".into(),
                Kind::Indicator => "IND".into(),
            };
            variables.push(Variable {
                name: cell.name().into(),
                kind,
                value,
            });
        }
        self.sequence += 1;
        let stop = Stop {
            version: PROTOCOL.into(),
            sequence: self.sequence,
            procedure: procedure.into(),
            line: site.line,
            column: site.column,
            variables,
        };
        let payload =
            serde_json::to_string(&stop).map_err(|_| fail(at, "Invalid debug snapshot"))?;
        if payload.len() > MAX_PACKET {
            return Err(fail(at, "Native inspection packet exceeds 128 KiB"));
        }
        let answer = (self.exchange)(&payload)
            .map_err(|_| fail(at, "Native inspection channel unavailable"))?;
        if answer == "CANCEL" {
            return Err(fail(at, "Native inspection cancelled before statement"));
        }
        self.control = serde_json::from_str::<Control>(&answer)
            .ok()
            .filter(|control| control.valid(self.sites))
            .ok_or_else(|| fail(at, "Invalid native inspection response"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{Var, number};

    #[test]
    fn uninstrumented_execution_and_unknown_lines_never_exchange() {
        fn reject(_: &str) -> Result<String, String> {
            panic!("unexpected exchange")
        }
        assert!(Driver::attach(None, &[8], reject).unwrap().is_none());
        for invalid in ["", "0", "01", "+1", "7", "9", "*ALL", "8 8", "8 0", "8,9"] {
            assert!(Driver::attach(Some(invalid), &[8], reject).is_err());
        }
        assert!(Driver::attach(Some("*ENTRY"), &[], reject).is_err());
        assert!(Control::start(&format!("8{}9", " ".repeat(127))).is_err());
        let many = (1..=MAX_POINTS)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(Control::start(&many).unwrap().points.len(), MAX_POINTS);
        assert!(Control::start(&format!("{many} 99")).is_err());
    }

    #[test]
    fn stepping_observes_the_current_cells_and_continue_uses_physical_lines() {
        fn exchange(packet: &str) -> Result<String, String> {
            let stop: Stop = serde_json::from_str(packet).unwrap();
            assert_eq!(stop.version, PROTOCOL);
            assert_eq!(stop.variables[0].kind, "PACKED(7,2)");
            match stop.sequence {
                1 => {
                    assert_eq!(stop.line, 8);
                    assert_eq!(stop.variables[0].value, "12.50");
                    Ok(r#"{"step":true,"points":[12]}"#.into())
                }
                2 => {
                    assert_eq!(stop.line, 9);
                    assert_eq!(stop.variables[0].value, "-37.00");
                    Ok(r#"{"step":false,"points":[12]}"#.into())
                }
                3 => {
                    assert_eq!(stop.line, 12);
                    Ok("CANCEL".into())
                }
                _ => panic!(),
            }
        }
        let mut d = Driver::attach(Some("*ENTRY"), &[8, 9, 10, 12], exchange)
            .unwrap()
            .unwrap();
        let site = Site::new(8, 25);
        let amount = Var::new(number(1250, 2, site).unwrap());
        let cells = [(SqlBinding::decimal("TOTAL", &amount), Kind::Packed(7, 2))];
        d.before(site, "*MAIN", &cells).unwrap();
        amount.put(number(-3700, 2, site).unwrap());
        for line in [9, 10] {
            d.before(Site::new(line, 25), "*MAIN", &cells).unwrap();
        }
        let error = d.before(Site::new(12, 25), "*MAIN", &cells).unwrap_err();
        assert_eq!(error.line, 12);
        assert!(error.message.contains("cancelled"));
        assert_eq!(d.sequence, 3);
    }

    #[test]
    fn channel_errors_never_mean_continue() {
        for error in [
            "",
            "CONTINUE",
            r#"{"step":false,"points":[2]}"#,
            r#"{"step":true,"points":[],"write":1}"#,
        ] {
            assert!(
                serde_json::from_str::<Control>(error)
                    .ok()
                    .filter(|c| c.valid(&[1]))
                    .is_none()
            );
        }
        for exchange in
            [|_: &str| Err("bad transport".into()), |_| Ok("{}".into())] as [Exchange; 2]
        {
            let mut d = Driver::attach(Some("1"), &[1], exchange).unwrap().unwrap();
            assert!(d.before(Site::new(1, 1), "*MAIN", &[]).is_err());
        }
    }
}
