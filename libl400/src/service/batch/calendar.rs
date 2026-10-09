//! Explicit opt-in: no guessed timezone or replay policy, no client clock override.
use crate::scheduler::calendar::{self, Cadence, Fold, MissedPolicy, Occurrence, Recurrence};
use std::{collections::BTreeMap, io};
pub(super) fn admission(f: &BTreeMap<String, String>) -> io::Result<Option<Occurrence>> {
    let keys = ["AT", "TIMEZONE", "FOLD", "MISSED", "GRACE"];
    if !keys.iter().any(|k| f.contains_key(*k)) {
        return Ok(None);
    }
    let required = |k: &str| {
        f.get(k)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| io::Error::other(format!("{k} required for single calendar occurrence")))
    };
    let fold = match f.get("FOLD").map_or("*REJECT", String::as_str) {
        "*REJECT" => Fold::Reject,
        "*FIRST" => Fold::First,
        "*LAST" => Fold::Last,
        _ => return Err(io::Error::other("Invalid FOLD")),
    };
    let missed = match required("MISSED")?.as_str() {
        "*RUNONCE" => MissedPolicy::RunOnce,
        "*SKIP" => MissedPolicy::Skip,
        _ => return Err(io::Error::other("Explicit MISSED(*RUNONCE|*SKIP) required")),
    };
    let grace = required("GRACE")?.parse().map_err(io::Error::other)?;
    calendar::resolve(required("AT")?, required("TIMEZONE")?, fold, grace, missed).map(Some)
}
pub(super) struct CursorPlan {
    pub start_local: String,
    pub zone: calendar::CapturedZone,
    pub cadence: Cadence,
    pub fold: Fold,
    pub grace: u32,
    pub missed: MissedPolicy,
    pub window: u16,
}
pub(super) enum Plan {
    Cursor(CursorPlan),
    Single(Option<Occurrence>),
    Recurring(Cadence, Vec<Occurrence>),
}
pub(super) fn plan(f: &BTreeMap<String, String>) -> io::Result<Plan> {
    if !f.contains_key("REPEAT") && !f.contains_key("COUNT") && !f.contains_key("WINDOW") {
        return admission(f).map(Plan::Single);
    }
    let cadence = match f.get("REPEAT").map(String::as_str) {
        Some("*DAILY") => Cadence::Daily,
        Some("*WEEKLY") => Cadence::Weekly,
        _ => return Err(io::Error::other("Explicit REPEAT(*DAILY|*WEEKLY) required")),
    };
    let count = f
        .get("COUNT")
        .ok_or_else(|| io::Error::other("COUNT required"))?;
    let required = |k: &str| {
        f.get(k)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| io::Error::other(format!("{k} required for recurrence")))
    };
    let fold = match f.get("FOLD").map_or("*REJECT", String::as_str) {
        "*REJECT" => Fold::Reject,
        "*FIRST" => Fold::First,
        "*LAST" => Fold::Last,
        _ => return Err(io::Error::other("Invalid FOLD")),
    };
    let missed = match required("MISSED")?.as_str() {
        "*RUNONCE" => MissedPolicy::RunOnce,
        "*SKIP" => MissedPolicy::Skip,
        _ => return Err(io::Error::other("Explicit MISSED required")),
    };
    let grace = required("GRACE")?.parse().map_err(io::Error::other)?;
    if count == "*UNBOUNDED" {
        let window: u16 = required("WINDOW")?.parse().map_err(io::Error::other)?;
        if !(1..=32).contains(&window) {
            return Err(io::Error::other("WINDOW requires1..32"));
        }
        let zone = calendar::CapturedZone::read(required("TIMEZONE")?)?;
        zone.resolve(required("AT")?, fold, grace, missed)?;
        return Ok(Plan::Cursor(CursorPlan {
            start_local: required("AT")?.clone(),
            zone,
            cadence,
            fold,
            grace,
            missed,
            window,
        }));
    }
    if f.contains_key("WINDOW") {
        return Err(io::Error::other("WINDOW only applies to COUNT(*UNBOUNDED)"));
    }
    let count = count.parse().map_err(io::Error::other)?;
    calendar::resolve_recurrence(
        required("AT")?,
        required("TIMEZONE")?,
        fold,
        required("GRACE")?.parse().map_err(io::Error::other)?,
        missed,
        Recurrence { cadence, count },
    )
    .map(|v| Plan::Recurring(cadence, v))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_complete_calendar_parameters_and_no_clock_override() {
        for args in [
            "AT(2026-01-01T00:00:00)",
            "TIMEZONE(Etc/UTC)",
            "FOLD(*FIRST)",
            "AT(2026-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(86401)",
            "AT(2026-03-08T02:30:00) TIMEZONE(America/New_York) MISSED(*SKIP) GRACE(0)",
        ] {
            assert!(admission(&crate::cl::parse_fields(args).unwrap()).is_err());
        }
        assert_eq!(admission(&BTreeMap::new()).unwrap(), None);
    }
}
#[cfg(test)]
mod recurrence_tests {
    use super::*;
    #[test]
    fn daily_requires_explicit_complete_parameters_and_bounded_count() {
        for args in [
            "REPEAT(*DAILY)",
            "COUNT(3)",
            "REPEAT(*HOURLY) COUNT(3)",
            "REPEAT(*DAILY) COUNT(0)",
            "AT(2026-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0) COUNT(3)",
        ] {
            assert!(plan(&crate::cl::parse_fields(args).unwrap()).is_err());
        }
        assert!(matches!(
            plan(&BTreeMap::new()).unwrap(),
            Plan::Single(None)
        ));
    }
}
#[cfg(test)]
mod weekly_tests {
    use super::*;
    #[test]
    fn weekly_is_explicit_and_retains_complete_bounded_calendar_contract() {
        let f = crate::cl::parse_fields("REPEAT(*WEEKLY)").unwrap();
        assert_eq!(plan(&f).err().unwrap().to_string(), "COUNT required");
        for source in [
            "REPEAT(*MONTHLY) COUNT(3)",
            "REPEAT(*WEEKLY) COUNT(3)",
            "REPEAT(*WEEKLY) COUNT(1) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) MISSED(*RUNONCE) GRACE(0)",
            "REPEAT(*WEEKLY) COUNT(3) AT(2030-01-01T00:00:00) TIMEZONE(Etc/UTC) GRACE(0)",
        ] {
            assert!(plan(&crate::cl::parse_fields(source).unwrap()).is_err());
        }
        let repeat = crate::cmd::COMMAND_METADATA
            .iter()
            .find(|c| c.name == "SBMJOB")
            .unwrap()
            .parameters
            .iter()
            .find(|p| p.name == "REPEAT")
            .unwrap();
        assert!(repeat.values.contains("*DAILY") && repeat.values.contains("*WEEKLY"));
        assert_eq!(repeat.default, "");
    }
}
