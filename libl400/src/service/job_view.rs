//! Typed durable job results. A number is never interpreted as a process ID.
use super::Response;
use crate::scheduler::JobState;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

mod active;
pub use active::ActiveJobQuery;
mod interactive;
pub use interactive::{InteractiveJob, InteractiveQuery};
mod lifecycle;
mod selector;
pub use selector::JobSelector;

/// A user selector filters visibility; it never grants job authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobUserFilter {
    Current,
    All,
    Profile(String),
}
impl std::str::FromStr for JobUserFilter {
    type Err = io::Error;
    fn from_str(value: &str) -> io::Result<Self> {
        let value = value.to_ascii_uppercase();
        match value.as_str() {
            "*CURRENT" => Ok(Self::Current),
            "*ALL" => Ok(Self::All),
            _ => {
                crate::object::validate_object_name(&value).map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, "Invalid USER profile selector")
                })?;
                Ok(Self::Profile(value))
            }
        }
    }
}
impl std::fmt::Display for JobUserFilter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Current => "*CURRENT",
            Self::All => "*ALL",
            Self::Profile(profile) => profile,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobPriorityView {
    pub base: u8,
    pub effective: u8,
    pub aging_step: Option<u16>,
    pub credit: Option<u32>,
    pub run_priority: Option<u8>,
    pub nice_target: Option<i32>,
}
impl JobPriorityView {
    pub fn detail_lines(&self) -> Vec<String> {
        vec![
            format!("JOBPTY base: {} Effective: {}", self.base, self.effective),
            self.aging_step.zip(self.credit).map_or_else(
                || "Dispatch aging: Disabled".into(),
                |(step, credit)| format!("Aging: {credit} lost dispatches; {step}/point"),
            ),
            self.run_priority.zip(self.nice_target).map_or_else(
                || "RUNPTY: Inherited".into(),
                |(p, nice)| format!("RUNPTY: {p} Linux nice target: {nice}"),
            ),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobView {
    pub number: u64,
    pub name: String,
    pub user: String,
    pub uid: u32,
    pub state: JobState,
    pub queue: String,
    pub subsystem: String,
    pub command: String,
    pub process_id: Option<u32>,
    pub result: Option<String>,
    pub observation: Option<String>,
    pub sample: Option<crate::scheduler::ProcessSample>,
    pub execution_seconds: Option<u64>,
    pub database_context: Option<bool>,
    pub priority: Option<JobPriorityView>,
}

impl JobView {
    pub fn decode(response: &Response) -> io::Result<Vec<Self>> {
        let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidData, message);
        if !response.succeeded() {
            return Err(io::Error::other(format!(
                "{} {}",
                response.code, response.message
            )));
        }
        let table = lifecycle::jobs(response)?;
        let mut columns = BTreeMap::new();
        for (index, column) in table.columns.iter().enumerate() {
            if columns.insert(column.as_str(), index).is_some() {
                return Err(invalid("Duplicate job column"));
            }
        }
        for column in [
            "NUMBER",
            "NAME",
            "USER",
            "UID",
            "STATE",
            "STATUS",
            "JOBQ",
            "PID",
            "RESULT",
            "SUBSYSTEM",
            "COMMAND",
        ] {
            if !columns.contains_key(column) {
                return Err(invalid("Incomplete durable job table"));
            }
        }
        let priority_columns = [
            "JOBPTY",
            "EFFECTIVE_JOBPTY",
            "AGESTEP",
            "AGECREDIT",
            "RUNPTY",
            "NICE_TARGET",
        ];
        let present = priority_columns
            .iter()
            .filter(|c| columns.contains_key(**c))
            .count();
        if present != 0 && present != priority_columns.len() {
            return Err(invalid("Incomplete dispatch priority group"));
        }
        let mut numbers = BTreeSet::new();
        table
            .rows
            .iter()
            .map(|row| {
                if row.len() != table.columns.len() {
                    return Err(invalid("Invalid durable job row"));
                }
                let required = |name: &str| {
                    row[columns[name]]
                        .as_deref()
                        .ok_or_else(|| invalid("NULL job identity or state"))
                };
                let number: u64 = required("NUMBER")?
                    .parse()
                    .map_err(|_| invalid("Invalid job number"))?;
                if number == 0 || !numbers.insert(number) {
                    return Err(invalid("Invalid or duplicate job number"));
                }
                let uid = required("UID")?
                    .parse()
                    .map_err(|_| invalid("Invalid job UID"))?;
                let state: JobState =
                    serde_json::from_value(serde_json::Value::String(required("STATE")?.into()))
                        .map_err(|_| invalid("Unknown durable job state"))?;
                if required("STATUS")? != state.to_string() {
                    return Err(invalid("Inconsistent job state"));
                }
                let process_id = row[columns["PID"]]
                    .as_deref()
                    .map(|text| {
                        let pid: u32 = text.parse().map_err(|_| invalid("Invalid worker PID"))?;
                        if pid == 0 || pid > i32::MAX as u32 {
                            return Err(invalid("Invalid worker PID"));
                        }
                        Ok(pid)
                    })
                    .transpose()?;
                if matches!(
                    state,
                    JobState::Running | JobState::RunningHeld | JobState::Ending
                ) && process_id.is_none()
                {
                    return Err(invalid("Running job omitted worker identity"));
                }
                let extra = [
                    "PROCESS_OBSERVATION",
                    "PROCESS_STATE",
                    "CPU_MS",
                    "RSS_KIB",
                    "VIRTUAL_KIB",
                ];
                let provided = extra
                    .iter()
                    .filter(|name| columns.contains_key(**name))
                    .count();
                if provided != 0 && provided != extra.len() {
                    return Err(invalid("Incomplete process observation"));
                }
                let mut observation = None;
                let mut sample = None;
                if provided != 0 {
                    let value = required("PROCESS_OBSERVATION")?;
                    if !["CURRENT", "NOT_CURRENT", "UNAVAILABLE", "NOT_APPLICABLE"].contains(&value)
                    {
                        return Err(invalid("Unknown process observation"));
                    }
                    observation = Some(value.into());
                    if value == "CURRENT" {
                        if !matches!(
                            state,
                            JobState::Running | JobState::RunningHeld | JobState::Ending
                        ) || process_id.is_none()
                        {
                            return Err(invalid("Measurement outside current process"));
                        }
                        let state = required("PROCESS_STATE")?;
                        if state.len() != 1 || !b"RSDZTWtXxIKP".contains(&state.as_bytes()[0]) {
                            return Err(invalid("Invalid Linux process state"));
                        }
                        let numeric = |name| -> io::Result<u64> {
                            required(name)?
                                .parse()
                                .map_err(|_| invalid("Invalid process measurement"))
                        };
                        sample = Some(crate::scheduler::ProcessSample {
                            state: state.into(),
                            cpu_ms: numeric("CPU_MS")?,
                            rss_kib: numeric("RSS_KIB")?,
                            virtual_kib: numeric("VIRTUAL_KIB")?,
                        });
                    } else if extra[1..].iter().any(|name| row[columns[*name]].is_some()) {
                        return Err(invalid("Non-current observation contains measurements"));
                    }
                }
                let execution_seconds = if columns.contains_key("HOST_EXECUTION_SECONDS")
                    || columns.contains_key("EFFECTIVE_EXECUTION_SECONDS")
                {
                    if !columns.contains_key("HOST_EXECUTION_SECONDS")
                        || !columns.contains_key("EFFECTIVE_EXECUTION_SECONDS")
                    {
                        return Err(invalid("Incomplete batch execution budget"));
                    }
                    let host = required("HOST_EXECUTION_SECONDS")?
                        .parse::<u64>()
                        .map_err(|_| invalid("Invalid host budget"))?;
                    crate::scheduler::execution::validate(host)?;
                    let effective = required("EFFECTIVE_EXECUTION_SECONDS")?
                        .parse::<u64>()
                        .map_err(|_| invalid("Invalid effective budget"))?;
                    if effective == 0 || effective > host {
                        return Err(invalid("Invalid effective budget"));
                    }
                    Some(effective)
                } else {
                    None
                };
                let database_context = if columns.contains_key("DATABASE_CONTEXT") {
                    match required("DATABASE_CONTEXT")? {
                        "POSTGRESQL" => Some(true),
                        "NONE" => Some(false),
                        "UNKNOWN" => None,
                        _ => return Err(invalid("Invalid captured database context")),
                    }
                } else {
                    None
                };
                if database_context.is_some() {
                    if matches!(
                        state,
                        JobState::Queued | JobState::Held | JobState::Cancelled
                    ) {
                        return Err(invalid("Database context precedes worker admission"));
                    }
                    if !columns.contains_key("SESSION_ID") {
                        return Err(invalid("Database context lacks worker session column"));
                    }
                    let session = required("SESSION_ID")?;
                    crate::scheduler::SessionId::try_from(session.to_string())
                        .map_err(|_| invalid("Database context lacks a valid worker session"))?;
                }
                let priority = if present == 0 {
                    None
                } else {
                    if present != priority_columns.len() {
                        return Err(invalid("Incomplete dispatch priority group"));
                    }
                    let numeric = |key| -> io::Result<Option<u32>> {
                        row[columns[key]]
                            .as_deref()
                            .map(|v| v.parse().map_err(|_| invalid("Invalid priority number")))
                            .transpose()
                    };
                    let base =
                        u8::try_from(numeric("JOBPTY")?.ok_or_else(|| invalid("Missing JOBPTY"))?)
                            .map_err(|_| invalid("Invalid JOBPTY"))?;
                    let effective = u8::try_from(
                        numeric("EFFECTIVE_JOBPTY")?
                            .ok_or_else(|| invalid("Missing effective JOBPTY"))?,
                    )
                    .map_err(|_| invalid("Invalid effective JOBPTY"))?;
                    let aging_step = numeric("AGESTEP")?
                        .map(u16::try_from)
                        .transpose()
                        .map_err(|_| invalid("Invalid AGESTEP"))?;
                    let credit = numeric("AGECREDIT")?;
                    if crate::scheduler::aging::effective_priority(base, aging_step, credit)?
                        != effective
                    {
                        return Err(invalid("Inconsistent effective JOBPTY"));
                    }
                    let run_priority = numeric("RUNPTY")?
                        .map(u8::try_from)
                        .transpose()
                        .map_err(|_| invalid("Invalid RUNPTY"))?;
                    let nice_target = numeric("NICE_TARGET")?
                        .map(i32::try_from)
                        .transpose()
                        .map_err(|_| invalid("Invalid nice target"))?;
                    let expected = run_priority
                        .map(crate::scheduler::priority::linux_nice)
                        .transpose()?;
                    if expected != nice_target {
                        return Err(invalid("Inconsistent nice target"));
                    }
                    Some(JobPriorityView {
                        base,
                        effective,
                        aging_step,
                        credit,
                        run_priority,
                        nice_target,
                    })
                };
                Ok(Self {
                    number,
                    name: required("NAME")?.into(),
                    user: required("USER")?.into(),
                    uid,
                    state,
                    queue: required("JOBQ")?.into(),
                    subsystem: required("SUBSYSTEM")?.into(),
                    command: required("COMMAND")?.into(),
                    process_id,
                    result: row[columns["RESULT"]].clone(),
                    execution_seconds,
                    database_context,
                    priority,
                    observation,
                    sample,
                })
            })
            .collect()
    }
    pub fn can_end(&self) -> bool {
        matches!(
            self.state,
            JobState::Queued | JobState::Held | JobState::Running | JobState::RunningHeld
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(state: JobState, pid: Option<&str>) -> Response {
        Response {
            version: super::super::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "jobs".into(),
            session: None,
            tables: vec![super::super::ResultTable {
                columns: [
                    "NUMBER",
                    "NAME",
                    "USER",
                    "UID",
                    "STATE",
                    "STATUS",
                    "JOBQ",
                    "PID",
                    "RESULT",
                    "SUBSYSTEM",
                    "COMMAND",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                rows: vec![vec![
                    Some("77".into()),
                    Some("JOB".into()),
                    Some("USER".into()),
                    Some("1001".into()),
                    Some(format!("{state:?}")),
                    Some(state.to_string()),
                    Some("QBATCH".into()),
                    pid.map(String::from),
                    None,
                    Some("QBATCHSBS".into()),
                    Some("CALL PGM(QGPL/P)".into()),
                ]],
            }],
        }
    }
    #[test]
    fn captured_execution_budget_extension_is_finite_and_complete() {
        let mut r = response(JobState::Running, Some("1234"));
        r.tables[0].columns.extend([
            "HOST_EXECUTION_SECONDS".into(),
            "EFFECTIVE_EXECUTION_SECONDS".into(),
        ]);
        r.tables[0].rows[0].extend([Some("45".into()), Some("45".into())]);
        assert_eq!(JobView::decode(&r).unwrap()[0].execution_seconds, Some(45));
        for (host, effective) in [
            ("0", "0"),
            ("121", "30"),
            ("45", "46"),
            ("45", "0"),
            ("bad", "30"),
        ] {
            let mut bad: Response =
                serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
            let length = bad.tables[0].rows[0].len();
            bad.tables[0].rows[0][length - 2] = Some(host.into());
            bad.tables[0].rows[0][length - 1] = Some(effective.into());
            assert!(JobView::decode(&bad).is_err());
        }
        r.tables[0].columns.pop();
        r.tables[0].rows[0].pop();
        assert!(JobView::decode(&r).is_err());
    }

    #[test]
    fn pending_and_running_hold_remain_distinct_and_number_is_not_pid() {
        let pending = JobView::decode(&response(JobState::Held, None))
            .unwrap()
            .remove(0);
        let running = JobView::decode(&response(JobState::RunningHeld, Some("1234")))
            .unwrap()
            .remove(0);
        assert_ne!(pending.state, running.state);
        assert_eq!(pending.number, running.number);
        assert_eq!(running.process_id, Some(1234));
        assert!(pending.can_end() && running.can_end());
        assert!(!JobView::decode(&response(JobState::Ended, Some("1234"))).unwrap()[0].can_end());
    }
    #[test]
    fn malformed_identity_state_and_rows_are_rejected() {
        let original = response(JobState::Running, Some("1234"));
        for (column, value) in [
            (0, Some("0")),
            (3, Some("-1")),
            (4, Some("invented")),
            (5, Some("JOBQ")),
            (7, Some("0")),
            (7, None),
        ] {
            let mut test = response(JobState::Running, Some("1234"));
            test.tables[0].rows[0][column] = value.map(String::from);
            assert!(JobView::decode(&test).is_err());
        }
        let mut test = original;
        let duplicate = test.tables[0].rows[0].clone();
        test.tables[0].rows.push(duplicate);
        assert!(JobView::decode(&test).is_err());
        test.tables[0].rows.truncate(1);
        test.tables[0].rows[0].pop();
        assert!(JobView::decode(&test).is_err());
    }
    #[test]
    fn omitted_or_duplicate_schema_and_error_response_are_not_empty_success() {
        let mut test = response(JobState::Queued, None);
        test.tables[0].columns[0] = "PID".into();
        assert!(JobView::decode(&test).is_err());
        test.tables.clear();
        assert!(JobView::decode(&test).is_err());
        test.code = "CPF0001".into();
        assert!(
            JobView::decode(&test)
                .unwrap_err()
                .to_string()
                .contains("CPF0001")
        );
    }
    #[test]
    fn process_observation_requires_complete_current_identity_and_never_fabricates_zero() {
        let mut r = response(JobState::Running, Some("1234"));
        r.tables[0].columns.extend(
            [
                "PROCESS_OBSERVATION",
                "PROCESS_STATE",
                "CPU_MS",
                "RSS_KIB",
                "VIRTUAL_KIB",
            ]
            .map(String::from),
        );
        r.tables[0].rows[0].extend([
            Some("CURRENT".into()),
            Some("S".into()),
            Some("10".into()),
            Some("40".into()),
            Some("128".into()),
        ]);
        assert_eq!(
            JobView::decode(&r).unwrap()[0]
                .sample
                .as_ref()
                .unwrap()
                .cpu_ms,
            10
        );
        for change in 0..4 {
            let mut bad = response(JobState::Running, Some("1234"));
            bad.tables[0]
                .columns
                .extend(r.tables[0].columns[11..].iter().cloned());
            bad.tables[0].rows[0].extend(r.tables[0].rows[0][11..].iter().cloned());
            match change {
                0 => bad.tables[0].rows[0][11] = Some("NOT_CURRENT".into()),
                1 => bad.tables[0].rows[0][13] = Some("-1".into()),
                2 => bad.tables[0].rows[0][12] = Some("bad".into()),
                _ => {
                    bad.tables[0].rows[0].pop();
                    bad.tables[0].columns.pop();
                }
            }
            assert!(JobView::decode(&bad).is_err());
        }
        r.tables[0].rows[0][11] = Some("UNAVAILABLE".into());
        for v in &mut r.tables[0].rows[0][12..] {
            *v = None;
        }
        assert!(JobView::decode(&r).unwrap()[0].sample.is_none());
    }
    #[test]
    fn captured_database_context_requires_worker_identity_and_accepts_legacy_unknown() {
        let legacy = response(JobState::Running, Some("12"));
        assert_eq!(JobView::decode(&legacy).unwrap()[0].database_context, None);
        let mut current = response(JobState::Running, Some("12"));
        current.tables[0]
            .columns
            .extend(["SESSION_ID".into(), "DATABASE_CONTEXT".into()]);
        current.tables[0].rows[0].extend([Some("1".repeat(32)), Some("POSTGRESQL".into())]);
        assert_eq!(
            JobView::decode(&current).unwrap()[0].database_context,
            Some(true)
        );
        *current.tables[0].rows[0].last_mut().unwrap() = Some("NONE".into());
        assert_eq!(
            JobView::decode(&current).unwrap()[0].database_context,
            Some(false)
        );
        *current.tables[0].rows[0].last_mut().unwrap() = Some("ONLINE".into());
        assert!(JobView::decode(&current).is_err());
        *current.tables[0].rows[0].last_mut().unwrap() = Some("POSTGRESQL".into());
        let session_index = current.tables[0].columns.len() - 2;
        current.tables[0].rows[0][session_index] = None;
        assert!(JobView::decode(&current).is_err());
        *current.tables[0].rows[0].last_mut().unwrap() = Some("UNKNOWN".into());
        assert_eq!(JobView::decode(&current).unwrap()[0].database_context, None);
    }
    #[test]
    fn priorities_require_complete_consistent_typed_group_and_accept_legacy_absence() {
        let mut r = response(JobState::Queued, None);
        assert!(JobView::decode(&r).unwrap()[0].priority.is_none());
        let names = [
            "JOBPTY",
            "EFFECTIVE_JOBPTY",
            "AGESTEP",
            "AGECREDIT",
            "RUNPTY",
            "NICE_TARGET",
        ];
        r.tables[0].columns.extend(names.map(String::from));
        let legacy = r.tables[0].rows[0].clone();
        r.tables[0].rows[0].extend([
            Some("3".into()),
            Some("1".into()),
            Some("1".into()),
            Some("2".into()),
            Some("99".into()),
            Some("19".into()),
        ]);
        let v = JobView::decode(&r).unwrap().remove(0).priority.unwrap();
        assert_eq!((v.base, v.effective, v.credit), (3, 1, Some(2)));
        assert_eq!(
            v.detail_lines(),
            [
                "JOBPTY base: 3 Effective: 1",
                "Aging: 2 lost dispatches; 1/point",
                "RUNPTY: 99 Linux nice target: 19"
            ]
        );
        let valid = serde_json::to_vec(&r).unwrap();
        for (index, value) in [
            (0, "0"),
            (0, "100"),
            (1, "2"),
            (2, "0"),
            (2, "1001"),
            (3, "3"),
            (4, "0"),
            (4, "100"),
            (5, "18"),
            (5, "-1"),
        ] {
            r = serde_json::from_slice(&valid).unwrap();
            r.tables[0].rows[0][legacy.len() + index] = Some(value.into());
            assert!(JobView::decode(&r).is_err(), "{index}: {value}");
        }
        for index in 0..6 {
            r = serde_json::from_slice(&valid).unwrap();
            r.tables[0].rows[0][legacy.len() + index] = None;
            assert!(JobView::decode(&r).is_err());
        }
        r = serde_json::from_slice(&valid).unwrap();
        r.tables[0].rows[0] = legacy.clone();
        r.tables[0].rows[0].extend([Some("3".into()), Some("3".into()), None, None, None, None]);
        let v = JobView::decode(&r).unwrap().remove(0).priority.unwrap();
        assert_eq!(v.detail_lines()[1], "Dispatch aging: Disabled");
        r.tables[0].columns.pop();
        r.tables[0].rows.clear();
        assert!(JobView::decode(&r).is_err());
    }
}
#[test]
fn user_filters_share_canonical_profile_validation_and_reject_ambiguous_selectors() {
    for (text, expected) in [
        ("*current", "*CURRENT"),
        ("*all", "*ALL"),
        ("agent", "AGENT"),
        ("a_b-1", "A_B-1"),
    ] {
        assert_eq!(text.parse::<JobUserFilter>().unwrap().to_string(), expected);
    }
    for text in [
        "", "*PUBLIC", "*UNKNOWN", "../root", "a/b", " agent", "a b", "a\nb", "a\0b",
    ] {
        assert!(text.parse::<JobUserFilter>().is_err(), "{text:?}");
    }
    assert!("a".repeat(255).parse::<JobUserFilter>().is_ok());
    assert!("a".repeat(256).parse::<JobUserFilter>().is_err());
}
