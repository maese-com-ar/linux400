//! Bounded wait observation. Session identity is historical, never a capability.
use super::Response;
use crate::scheduler::SessionId;
use std::io;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobWaitView {
    pub job: u64,
    pub session: Option<SessionId>,
    pub queue: Option<String>,
    pub message: Option<u64>,
    pub state: String,
    pub active: bool,
}
impl JobWaitView {
    pub fn decode(response: &Response, expected: u64) -> io::Result<Self> {
        let invalid = || io::Error::other("Invalid or mismatched job wait observation");
        if !response.succeeded() {
            return Err(io::Error::other(format!(
                "{} {}",
                response.code, response.message
            )));
        }
        if response.tables.len() != 1 {
            return Err(invalid());
        }
        let t = &response.tables[0];
        if t.columns != ["JOB", "SESSION_ID", "MSGQ", "MSGKEY", "STATE", "ACTIVE"]
            || t.rows.len() != 1
            || t.rows[0].len() != 6
        {
            return Err(invalid());
        }
        let r = &t.rows[0];
        let job = r[0]
            .as_deref()
            .ok_or_else(invalid)?
            .parse::<u64>()
            .map_err(|_| invalid())?;
        if job == 0 || job != expected {
            return Err(invalid());
        }
        let session = r[1].clone().map(SessionId::try_from).transpose()?;
        let queue = r[2].clone();
        if queue.as_deref().is_some_and(|q| {
            let p: Vec<_> = q.split('/').collect();
            p.len() != 2
                || p.iter()
                    .any(|v| crate::object::validate_object_name(v).is_err())
        }) {
            return Err(invalid());
        }
        let message = r[3]
            .as_deref()
            .map(str::parse::<u64>)
            .transpose()
            .map_err(|_| invalid())?;
        let state = r[4].clone().ok_or_else(invalid)?;
        let active = match r[5].as_deref() {
            Some("YES") => true,
            Some("NO") => false,
            _ => return Err(invalid()),
        };
        if !matches!(
            state.as_str(),
            "NO_WAIT"
                | "WAITING"
                | "ANSWER_AVAILABLE"
                | "ANSWERED"
                | "TIMEOUT"
                | "ABORTED"
                | "INTERRUPTED"
                | "HISTORY_REMOVED"
        ) || active != (state == "WAITING")
            || message == Some(0)
            || state == "NO_WAIT" && (queue.is_some() || message.is_some())
            || state != "NO_WAIT" && (session.is_none() || queue.is_none() || message.is_none())
        {
            return Err(invalid());
        }
        Ok(Self {
            job,
            session,
            queue,
            message,
            state,
            active,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removed_history_is_inactive_and_still_requires_bound_identity() {
        let mut r = response();
        r.tables[0].rows[0][4] = Some("HISTORY_REMOVED".into());
        assert!(JobWaitView::decode(&r, 7).is_err());
        r.tables[0].rows[0][5] = Some("NO".into());
        let view = JobWaitView::decode(&r, 7).unwrap();
        assert!(!view.active);
        assert_eq!(view.state, "HISTORY_REMOVED");
        for column in [1, 2, 3] {
            let mut missing = response();
            missing.tables[0].rows[0][4] = Some("HISTORY_REMOVED".into());
            missing.tables[0].rows[0][5] = Some("NO".into());
            missing.tables[0].rows[0][column] = None;
            assert!(JobWaitView::decode(&missing, 7).is_err());
        }
    }
    fn response() -> Response {
        super::super::messages::wait_table(
            7,
            Some("00000000000000000000000000000007"),
            Some("QSYS/FIXMSG"),
            Some(4),
            "WAITING",
            true,
        )
    }
    #[test]
    fn typed_identity_and_actual_wait_are_required() {
        let r = response();
        assert!(JobWaitView::decode(&r, 7).unwrap().active);
        assert!(JobWaitView::decode(&r, 8).is_err());
        for column in 0..6 {
            let mut bad = response();
            bad.tables[0].rows[0][column] = None;
            assert!(JobWaitView::decode(&bad, 7).is_err());
        }
    }
    #[test]
    fn schema_states_and_payload_extras_fail_closed() {
        let mut r = response();
        r.tables[0].rows[0][4] = Some("PENDING".into());
        assert!(JobWaitView::decode(&r, 7).is_err());
        r = response();
        r.tables[0].rows[0][5] = Some("NO".into());
        assert!(JobWaitView::decode(&r, 7).is_err());
        r = response();
        r.tables[0].columns.push("TEXT".into());
        assert!(JobWaitView::decode(&r, 7).is_err());
        r = response();
        r.tables[0].rows[0][2] = Some("../PRIVATE".into());
        assert!(JobWaitView::decode(&r, 7).is_err());
    }
}
