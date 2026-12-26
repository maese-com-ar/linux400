//! WRKACTJOB is a filter over jobs the caller may already inspect. The
//! scheduler resolves account and subsystem identities before taking a view.
use super::{JobSelector, JobUserFilter, JobView};
use crate::scheduler::{
    JobState,
    registry::{QualifiedName, Reference},
};
use std::{collections::BTreeMap, io};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Job {
    Any,
    Name(String),
    Exact(JobSelector),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sequence {
    Number,
    Name,
    Profile,
    Subsystem,
    State,
    Cpu,
    Memory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveJobQuery {
    subsystem: Option<String>,
    object_id: Option<String>,
    user: JobUserFilter,
    job: Job,
    sequence: Sequence,
}

fn bad(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

impl ActiveJobQuery {
    pub(in crate::service) fn interactive(fields: &BTreeMap<String, String>) -> io::Result<Self> {
        let query = Self::parse(fields)?;
        if query.subsystem.is_some()
            || matches!(
                query.sequence,
                Sequence::Subsystem | Sequence::Cpu | Sequence::Memory
            )
        {
            return Err(bad(
                "Interactive sessions support SBS(*ALL) and SEQ(*JOBNBR *JOB *USER *STATUS)",
            ));
        }
        Ok(query)
    }

    pub(in crate::service) fn accepts_interactive(&self, row: &super::InteractiveJob) -> bool {
        self.accepts_job(row.number, &row.profile, &row.name)
            && match &self.user {
                JobUserFilter::All | JobUserFilter::Current => true,
                JobUserFilter::Profile(name) => row.profile.eq_ignore_ascii_case(name),
            }
    }

    pub fn parse(fields: &BTreeMap<String, String>) -> io::Result<Self> {
        if fields
            .get("TYPE")
            .is_some_and(|kind| !kind.eq_ignore_ascii_case("*BATCH"))
            || fields.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "TYPE" | "SBS" | "USER" | "JOB" | "SEQ" | "OBJID"
                )
            })
        {
            return Err(bad(
                "Use TYPE(*BATCH), SBS, USER, JOB, SEQ and optional subsystem OBJID",
            ));
        }
        let value = |key: &str| fields.get(key).map_or("*ALL", String::as_str);
        let subsystem = match value("SBS") {
            all if all.eq_ignore_ascii_case("*ALL") => None,
            s => {
                let spec = if s.contains('/') {
                    s.to_owned()
                } else {
                    format!("QSYS/{}", s.to_ascii_uppercase())
                };
                QualifiedName::parse(&spec)?;
                Some(spec)
            }
        };
        let object_id = fields.get("OBJID").cloned();
        if let Some(id) = &object_id {
            Reference::new(
                subsystem
                    .as_deref()
                    .ok_or_else(|| bad("OBJID requires one SBS"))?,
                id,
            )?;
        }
        let job = match value("JOB") {
            all if all.eq_ignore_ascii_case("*ALL") => Job::Any,
            value if value.contains('/') || value.bytes().all(|b| b.is_ascii_digit()) => {
                Job::Exact(value.parse()?)
            }
            name => {
                crate::object::validate_object_name(name)
                    .map_err(|_| bad("Invalid JOB selector"))?;
                Job::Name(name.to_ascii_uppercase())
            }
        };
        let sequence = match fields
            .get("SEQ")
            .map_or("*JOBNBR", String::as_str)
            .to_ascii_uppercase()
            .as_str()
        {
            "*JOBNBR" => Sequence::Number,
            "*JOB" => Sequence::Name,
            "*USER" => Sequence::Profile,
            "*SBS" => Sequence::Subsystem,
            "*STATUS" => Sequence::State,
            "*CPU" => Sequence::Cpu,
            "*STG" => Sequence::Memory,
            _ => {
                return Err(bad(
                    "Use SEQ(*JOBNBR), *JOB, *USER, *SBS, *STATUS, *CPU or *STG",
                ));
            }
        };
        Ok(Self {
            subsystem,
            object_id,
            user: value("USER").parse()?,
            job,
            sequence,
        })
    }

    pub(in crate::service) fn subsystem(&self) -> Option<(&str, Option<&str>)> {
        Some((self.subsystem.as_deref()?, self.object_id.as_deref()))
    }

    pub(in crate::service) fn accepts_job(&self, number: u64, profile: &str, name: &str) -> bool {
        match &self.job {
            Job::Any => true,
            Job::Name(filter) => name.eq_ignore_ascii_case(filter),
            Job::Exact(selector) => selector.matches(number, profile, name),
        }
    }

    /// Reject an inconsistent terminal response instead of silently broadening the selection.
    pub fn accepts(&self, job: &JobView, current_user: &str) -> bool {
        matches!(
            job.state,
            JobState::Starting | JobState::Running | JobState::RunningHeld | JobState::Ending
        ) && self.accepts_job(job.number, &job.user, &job.name)
            && match &self.user {
                JobUserFilter::All => true,
                JobUserFilter::Current => job.user.eq_ignore_ascii_case(current_user),
                JobUserFilter::Profile(name) => job.user.eq_ignore_ascii_case(name),
            }
            && self.subsystem.as_ref().is_none_or(|filter| {
                crate::scheduler::registry::canonical_name(&job.subsystem)
                    .is_ok_and(|s| s.as_str().eq_ignore_ascii_case(filter))
            })
    }

    /// Sort the observed rows, never re-sample a process while comparing it.
    /// Stable ordering preserves the ascending job number for ties. A missing
    /// metric follows every observation including a genuine zero.
    pub(in crate::service) fn order(
        &self,
        table: &mut crate::service::ResultTable,
    ) -> io::Result<()> {
        let (name, descending) = match self.sequence {
            Sequence::Number => return Ok(()),
            Sequence::Name => ("NAME", false),
            Sequence::Profile => ("USER", false),
            Sequence::Subsystem => ("SUBSYSTEM", false),
            Sequence::State => ("STATUS", false),
            Sequence::Cpu => ("CPU_MS", true),
            Sequence::Memory => ("RSS_KIB", true),
        };
        let index = table
            .columns
            .iter()
            .position(|k| k == name)
            .ok_or_else(|| bad("Missing job sequence column"))?;
        if table.rows.iter().any(|row| {
            row.len() != table.columns.len()
                || (descending
                    && row[index]
                        .as_ref()
                        .is_some_and(|v| v.parse::<u64>().is_err()))
        }) {
            return Err(bad("Inconsistent job observations"));
        }
        if descending {
            table.rows.sort_by_cached_key(|row| {
                std::cmp::Reverse(
                    row[index]
                        .as_ref()
                        .and_then(|value| value.parse::<u64>().ok()),
                )
            });
        } else {
            table.rows.sort_by(|a, b| a[index].cmp(&b[index]));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> io::Result<ActiveJobQuery> {
        ActiveJobQuery::parse(&crate::cl::parse_fields(text).map_err(io::Error::other)?)
    }

    #[test]
    fn qualified_job_and_subsystem_selection_require_all_parts() {
        for bad in [
            "USER(*INVALID)",
            "PID(1)",
            "SBS(QTEMP/X)",
            "JOB(12/x)",
            "JOB(0)",
            "SBS(A/B/C)",
            "OBJID(other)",
            "SBS(*ALL) OBJID(other)",
            "JOB(A*)",
            "SEQ(*ALL)",
            "SEQ(*UNKNOWN)",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let filter = parse("SBS(qbatchsbs) OBJID('AbC') JOB(000012/ALEX/RUN)").unwrap();
        assert_eq!(filter.subsystem(), Some(("QSYS/QBATCHSBS", Some("AbC"))));
        assert!(filter.accepts_job(12, "alex", "RUN"));
        assert!(!filter.accepts_job(12, "alex", "RUN2"));
        assert!(!filter.accepts_job(13, "alex", "RUN"));
        assert!(!filter.accepts_job(12, "OTHER", "RUN"));
    }

    #[test]
    fn resource_sequence_is_numeric_stable_and_keeps_unknown_after_zero() {
        for (order, column) in [("*CPU", "CPU_MS"), ("*STG", "RSS_KIB")] {
            let mut table = crate::service::ResultTable {
                columns: vec!["NUMBER".into(), column.into()],
                rows: [Some("9"), None, Some("10"), Some("0"), Some("9")]
                    .into_iter()
                    .enumerate()
                    .map(|(n, value)| vec![Some((n + 1).to_string()), value.map(String::from)])
                    .collect(),
            };
            parse(&format!("SEQ({order})"))
                .unwrap()
                .order(&mut table)
                .unwrap();
            assert_eq!(
                table
                    .rows
                    .iter()
                    .map(|r| r[0].as_deref().unwrap())
                    .collect::<Vec<_>>(),
                ["3", "1", "5", "4", "2"]
            );
        }
    }
}
