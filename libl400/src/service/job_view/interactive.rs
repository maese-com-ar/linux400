//! Interactive observations are only meaningful for a live connection. The
//! session key is the identity. Display numbers never authorize an action.
use super::{ActiveJobQuery, JobSelector};
use crate::scheduler::SessionId;
use crate::service::{Response, ResultTable, SessionInfo, invalid};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

#[derive(Clone, Debug)]
pub struct InteractiveJob {
    pub number: u64,
    pub name: String,
    pub profile: String,
    pub uid: u32,
    pub status: String,
    pub command: Option<String>,
    pub session: SessionId,
    pub age_seconds: u64,
    pub current: bool,
}

const COLUMNS: &[&str] = &[
    "NUMBER",
    "USER",
    "NAME",
    "UID",
    "STATUS",
    "COMMAND",
    "AGE_SECONDS",
    "SESSION_ID",
    "CURRENT",
];

#[derive(Clone, Debug)]
pub enum InteractiveQuery {
    List(ActiveJobQuery),
    One {
        job: Option<JobSelector>,
        session: Option<SessionId>,
        log: Option<(u64, usize)>,
    },
}

impl InteractiveQuery {
    /// The batch namespace remains the default for a numbered job.
    /// A session pin can narrow an interactive lookup but cannot select it.
    pub fn parse(command: &str, args: &[String]) -> io::Result<Option<Self>> {
        if !matches!(command, "WRKACTJOB" | "WRKJOB" | "DSPJOBLOG") {
            return Ok(None);
        }
        if args
            .iter()
            .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
        {
            return Err(invalid("Use keyword parameters for a job query"));
        }
        let mut values = crate::cl::parse_fields(&args.join(" ")).map_err(invalid)?;
        let active = command == "WRKACTJOB";
        let current = !active && values.get("JOB").is_none_or(|s| s == "*");
        match values
            .remove("TYPE")
            .as_deref()
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            None | Some("*BATCH") if !current => {
                if values.contains_key("SESSION") {
                    return Err(invalid("SESSION requires TYPE(*INTERACT)"));
                }
                return Ok(None);
            }
            None | Some("*INTERACT") => (),
            _ => {
                return Err(invalid(
                    "Use TYPE(*INTERACT) or TYPE(*BATCH) with a batch selector",
                ));
            }
        }
        if active {
            return ActiveJobQuery::interactive(&values).map(|q| Some(Self::List(q)));
        }
        let job = if current {
            values.remove("JOB");
            None
        } else {
            Some(
                values
                    .remove("JOB")
                    .ok_or_else(|| invalid("JOB required"))?
                    .parse()?,
            )
        };
        let session = values
            .remove("SESSION")
            .map(SessionId::try_from)
            .transpose()?;
        let log = if command == "DSPJOBLOG" {
            let from = positive(&mut values, "FROM", 1)?;
            let limit = positive(&mut values, "MAXENT", 1024)?;
            if limit > 1024 {
                return Err(invalid("Use MAXENT(1..1024)"));
            }
            Some((from, limit as usize))
        } else {
            None
        };
        if !values.is_empty() {
            return Err(invalid("Unsupported interactive job parameter"));
        }
        Ok(Some(Self::One { job, session, log }))
    }

    pub(in crate::service) fn matches(&self, row: &InteractiveJob) -> bool {
        match self {
            Self::List(query) => query.accepts_interactive(row),
            Self::One { job, session, .. } => {
                job.as_ref().map_or(row.current, |j| {
                    j.matches(row.number, &row.profile, &row.name)
                }) && session.as_ref().is_none_or(|s| s == &row.session)
            }
        }
    }

    pub(in crate::service) fn table(&self, rows: &[InteractiveJob]) -> io::Result<ResultTable> {
        let mut table = ResultTable {
            columns: COLUMNS.iter().map(|s| s.to_string()).collect(),
            rows: rows
                .iter()
                .map(|j| {
                    vec![
                        Some(format!("{:06}", j.number)),
                        Some(j.profile.clone()),
                        Some(j.name.clone()),
                        Some(j.uid.to_string()),
                        Some(j.status.clone()),
                        j.command.clone(),
                        Some(j.age_seconds.to_string()),
                        Some(j.session.as_str().into()),
                        Some(if j.current { "*YES" } else { "*NO" }.into()),
                    ]
                })
                .collect(),
        };
        if let Self::List(query) = self {
            query.order(&mut table)?;
        }
        Ok(table)
    }

    pub fn jobs(&self, response: &Response) -> io::Result<Vec<InteractiveJob>> {
        let bad = || invalid("Inconsistent interactive job response");
        let [table] = response.tables.as_slice() else {
            return Err(bad());
        };
        if !response.succeeded()
            || table.columns != COLUMNS
            || table.rows.len() > super::super::MAX_CLIENTS
            || matches!(self, Self::One { log: Some(_), .. })
            || (matches!(self, Self::One { .. }) && table.rows.len() != 1)
        {
            return Err(bad());
        }
        let info = response.session.as_ref().ok_or_else(bad)?;
        let mut numbers = BTreeSet::new();
        let mut ids = BTreeSet::new();
        let mut rows = Vec::new();
        for row in &table.rows {
            let job = InteractiveJob::decode(row, info)?;
            if !numbers.insert(job.number)
                || !ids.insert(job.session.as_str().to_owned())
                || !self.matches(&job)
            {
                return Err(bad());
            }
            rows.push(job);
        }
        Ok(rows)
    }
}

fn positive(values: &mut BTreeMap<String, String>, key: &str, default: u64) -> io::Result<u64> {
    let Some(v) = values.remove(key) else {
        return Ok(default);
    };
    v.parse()
        .ok()
        .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| invalid(format!("Use a positive {key}")))
}

impl InteractiveJob {
    pub fn qualified_name(&self) -> String {
        format!("{:06}/{}/{}", self.number, self.profile, self.name)
    }
    pub fn reference(&self) -> Vec<String> {
        vec![
            format!("JOB({})", self.qualified_name()),
            "TYPE(*INTERACT)".into(),
            format!("SESSION('{}')", self.session.as_str()),
        ]
    }
    pub(in crate::service) fn device(id: &SessionId) -> String {
        format!("QPADEV{}", id.as_str()[28..].to_ascii_uppercase())
    }
    fn decode(row: &[Option<String>], info: &SessionInfo) -> io::Result<Self> {
        let bad = || invalid("Invalid interactive job identity or observation");
        let [
            Some(n),
            Some(profile),
            Some(name),
            Some(uid),
            Some(status),
            command,
            Some(age),
            Some(id),
            Some(current),
        ] = row
        else {
            return Err(bad());
        };
        let session = SessionId::try_from(id.clone())?;
        let number = n.parse::<u64>().map_err(|_| bad())?;
        let here = id == &info.job_id;
        if !(1..=999999).contains(&number)
            || n != &format!("{number:06}")
            || uid != &info.uid.to_string()
            || profile != &info.profile
            || crate::object::validate_object_name(profile).is_err()
            || name != &Self::device(&session)
            || current != if here { "*YES" } else { "*NO" }
            || !matches!(
                (status.as_str(), command.as_deref()),
                ("WAIT", None) | ("ACTIVE", Some(_))
            )
            || command
                .as_ref()
                .is_some_and(|s| s != "OTHER" && crate::cmd::command_metadata(s).is_none())
        {
            return Err(bad());
        }
        Ok(Self {
            number,
            profile: profile.clone(),
            name: name.clone(),
            uid: info.uid,
            status: status.clone(),
            command: command.clone(),
            age_seconds: age.parse().map_err(|_| bad())?,
            session,
            current: here,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(command: &str, args: &str) -> InteractiveQuery {
        InteractiveQuery::parse(command, &crate::cl::tokenize(args).unwrap())
            .unwrap()
            .unwrap()
    }

    fn response() -> Response {
        let id = SessionId::try_from("123456789abcdef0123456789abcdef0".to_owned()).unwrap();
        let job = InteractiveJob {
            name: InteractiveJob::device(&id),
            session: id.clone(),
            number: 19,
            profile: "USER".into(),
            uid: 10,
            current: true,
            status: "ACTIVE".into(),
            command: Some("WRKACTJOB".into()),
            age_seconds: 2,
        };
        Response {
            tables: vec![query("WRKACTJOB", "TYPE(*INTERACT)").table(&[job]).unwrap()],
            session: Some(SessionInfo {
                job_id: id.as_str().into(),
                profile: "USER".into(),
                uid: 10,
                current_library: "QGPL".into(),
                library_list: vec![],
            }),
            ..Response::status("CPF0000", "")
        }
    }

    #[test]
    fn interactive_selectors_keep_both_labels_and_the_live_session() {
        let listed = query("WRKACTJOB", "TYPE(*INTERACT) JOB(000019/USER/QPADEVDEF0)");
        let row = listed.jobs(&response()).unwrap().remove(0);
        let exact = InteractiveQuery::parse("WRKJOB", &row.reference())
            .unwrap()
            .unwrap();
        assert_eq!(exact.jobs(&response()).unwrap()[0].number, 19);
        for args in [
            "TYPE(*INTERACT) JOB(19/OTHER/QPADEVDEF0)",
            "TYPE(*INTERACT) JOB(18)",
            "TYPE(*INTERACT) USER(OTHER)",
        ] {
            assert!(query("WRKACTJOB", args).jobs(&response()).is_err());
        }
        for (column, value) in [
            (0, "19"),
            (1, "OTHER"),
            (2, "UNKNOWN"),
            (3, "11"),
            (4, "WAIT"),
            (5, "CALL ABC"),
            (6, "-1"),
            (7, "0000000000000000000000000000def0"),
            (8, "*NO"),
        ] {
            let mut bad = response();
            bad.tables[0].rows[0][column] = Some(value.into());
            assert!(exact.jobs(&bad).is_err(), "{column}");
        }
        let mut duplicate = response();
        let row = duplicate.tables[0].rows[0].clone();
        duplicate.tables[0].rows.push(row);
        assert!(listed.jobs(&duplicate).is_err());
    }

    #[test]
    fn interactive_scope_never_becomes_a_batch_mutation() {
        for verb in ["HLDJOB", "ENDJOB", "RLSJOB", "CHGJOB", "RCVJOB"] {
            assert!(
                InteractiveQuery::parse(verb, &["TYPE(*INTERACT)".into()])
                    .unwrap()
                    .is_none()
            );
        }
        for (verb, raw) in [
            ("WRKJOB", "JOB(1)"),
            ("DSPJOBLOG", "JOB(1) TYPE(*BATCH)"),
            ("WRKACTJOB", "SBS(QBATCHSBS)"),
        ] {
            assert!(
                InteractiveQuery::parse(verb, &crate::cl::tokenize(raw).unwrap())
                    .unwrap()
                    .is_none()
            );
        }
        for raw in [
            "1",
            "JOB(1) SESSION(fake)",
            "TYPE(*ALL)",
            "JOB(*) TYPE(*BATCH)",
            "JOB(1) TYPE(*INTERACT) SESSION(fake)",
            "JOB(*) JOB(1)",
        ] {
            assert!(InteractiveQuery::parse("WRKJOB", &crate::cl::tokenize(raw).unwrap()).is_err());
        }
    }
}
