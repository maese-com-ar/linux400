//! WRKJOB may append a single read-only lifecycle table. These observations
//! never confer ownership, certify cleanup or authorize recovery.
use super::{BTreeSet, Response, io};
use crate::service::ResultTable;

fn known(fact: &str, value: &str) -> bool {
    match fact {
        "LIFECYCLE_DECISION" => value == "RetainOnly",
        "OWNED_PRIMARY_WAIT" => matches!(
            value,
            "UNAVAILABLE" | "CHANGED_DURING_SAMPLE" | "NOT_RECORDED" | "OBSERVED_AT_OWNED_WAIT"
        ),
        "LAST_RESOURCE_FINISH_BOUNDARY" => matches!(
            value,
            "UNAVAILABLE"
                | "NOT_RECORDED"
                | "NO_ACTIVE_RESOURCE_OBSERVED"
                | "TEARDOWN_FAILURE_OBSERVED"
                | "TEARDOWN_RETAINED"
                | "TEARDOWN_RETURNED_SUCCESS"
        ),
        "SQL_FINISH_BOUNDARY" => matches!(
            value,
            "UNAVAILABLE" | "NOT_RECORDED" | "SETTLEMENT_UNCERTIFIED" | "NO_SQL_AT_FINISH_BOUNDARY"
        ),
        "SERVICE_WORK" => matches!(
            value,
            "UNAVAILABLE" | "IDLE_AT_SAMPLE" | "ACTIVE_OR_UNCERTAIN"
        ),
        "SESSION_AND_QTEMP_CLOSE" | "PROCESS_GROUP_CLOSURE" => value == "NOT_CERTIFIED",
        "CALLER_DELIVERY" => value == "NotRecorded",
        "EXTERNAL_EFFECTS" => value == "NotAttested",
        "SQL_LOCAL_CLOSE_AT_BOUNDARY" => matches!(
            value,
            "NOT_RECORDED" | "RETURNED_SUCCESS" | "RETURNED_ERROR"
        ),
        "SQL_CANCEL_AT_BOUNDARY" => matches!(
            value,
            "NOT_RECORDED"
                | "TIMED_OUT_UNKNOWN"
                | "FAILED_UNKNOWN"
                | "SENT_LOCALLY"
                | "NOT_ATTEMPTED"
        ),
        "SQL_DRIVER_AT_BOUNDARY" => matches!(
            value,
            "NOT_RECORDED"
                | "RETAINED_UNCOLLECTED"
                | "COLLECTED_AFTER_ABORT"
                | "COLLECTED_ERROR"
                | "COLLECTED_CLEAN"
        ),
        "SQL_JOIN_HANDLE_AT_BOUNDARY" => matches!(
            value,
            "NOT_RECORDED" | "NO_PENDING_JOIN_OBSERVED" | "RETAINED"
        ),
        "SQL_BACKEND_EXIT" => value == "NOT_OBSERVED",
        "SQL_TRANSACTION_OUTCOME" => value == "UNKNOWN",
        _ => false,
    }
}

pub(super) fn jobs(response: &Response) -> io::Result<&ResultTable> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid WRKJOB lifecycle detail",
        )
    };
    match response.tables.as_slice() {
        [jobs] => Ok(jobs),
        [jobs, facts]
            if jobs.rows.len() == 1
                && facts.columns == ["FACT", "OBSERVATION"]
                && facts.rows.len() == 15 =>
        {
            let mut seen = BTreeSet::new();
            for row in &facts.rows {
                let [Some(name), Some(value)] = row.as_slice() else {
                    return Err(invalid());
                };
                if !seen.insert(name) || !known(name, value) {
                    return Err(invalid());
                }
            }
            Ok(jobs)
        }
        _ => Err(invalid()),
    }
}
