//! Explicit opt-in: no guessed timezone or replay policy, no client clock override.
use crate::scheduler::calendar::{self, Fold, MissedPolicy, Occurrence};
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
