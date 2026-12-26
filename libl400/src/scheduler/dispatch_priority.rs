//! Pending dispatch priority, independent of operating-system RUNPTY.
//! Series/cursor templates keep their admitted priority contract unchanged.
use super::{JobState, ScheduledJob, aging, invalid};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub previous: u8,
    pub current: u8,
    pub effective: u8,
}

pub fn parse(value: &str) -> io::Result<u8> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("JOBPTY requires decimal digits 1..99"));
    }
    let priority = value.parse().map_err(invalid)?;
    aging::effective_priority(priority, None, None)?;
    Ok(priority)
}

pub(super) fn apply(job: &mut ScheduledJob, priority: u8) -> io::Result<Change> {
    aging::effective_priority(priority, None, None)?;
    if !matches!(job.state, JobState::Queued | JobState::Held)
        || job.process.is_some()
        || job.result.is_some()
    {
        return Err(invalid("CHGJOB requires a pending Queued/Held job"));
    }
    if job.series.is_some() || job.cursor.is_some() {
        return Err(invalid(
            "CHGJOB does not change series/cursor template members",
        ));
    }
    aging::validate_job(job)?;
    let step = aging::step(job.policy.as_ref());
    let credit = match (step, job.dispatch_age) {
        (Some(step), Some(credit)) => Some(credit.min(aging::credit_limit(priority, step)?)),
        _ => None,
    };
    let changed = Change {
        previous: job.priority,
        current: priority,
        effective: aging::effective_priority(priority, step, credit)?,
    };
    // All rejection paths precede mutation; every other field stays captured.
    job.priority = priority;
    job.dispatch_age = credit;
    Ok(changed)
}

#[cfg(test)]
mod tests;
