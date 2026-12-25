//! Joint proposals over existing scheduler17/session/pool/catalog documents.
//! No I/O, store, runtime, authorization, process proof or recovery. The caller
//! retains exclusive ownership and all installed authority/commit obligations.
use super::*;
use crate::scheduler::registry::decisions;
use crate::scheduler::{JobContext, JobResult, ProcessIdentity, SessionId};
struct Checked {
    state: Snapshot,
    sessions: sessions::Record,
    pools: pools::State,
}
fn checked(input: &Input) -> io::Result<Checked> {
    for bytes in [&input.scheduler, &input.sessions, &input.pools] {
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(invalid("Operational cohort document capacity exceeded"));
        }
        unique::document(bytes.as_bytes())?;
    }
    let state: Snapshot = serde_json::from_str(&input.scheduler).map_err(invalid)?;
    state.validate()?;
    if state.version != crate::scheduler::registry::VERSION {
        return Err(invalid(
            "Operational proposal requires explicit schema17; no implicit conversion",
        ));
    }
    let sessions: sessions::Record = serde_json::from_str(&input.sessions).map_err(invalid)?;
    if sessions.device != input.directory.device || sessions.inode != input.directory.inode {
        return Err(invalid("Session sidecar scheduler directory mismatch"));
    }
    sessions.validate(&state)?;
    let pools = pools::persistent::decode(input.pools.as_bytes())?;
    pools::coordination::validate(&pools, &state, &input.directory.domain)?;
    let catalog = input.catalog.as_deref().ok_or_else(|| {
        invalid("Exact catalog payloads required for joint operational proposals")
    })?;
    catalog::canonical(catalog, &state)?;
    Ok(Checked {
        state,
        sessions,
        pools,
    })
}
/// Full declared scope only; does not establish fresh authority or quiescence.
pub fn validate(input: &Input) -> io::Result<()> {
    checked(input).map(|_| ())
}
/// Accept a state proposal only for its exact logical preimage. Sidecars and
/// definitions are rechecked, never adopted/refreshed or silently discarded.
pub fn transition<T>(input: &Input, change: &decisions::Change<T>) -> io::Result<Input> {
    let before = checked(input)?;
    if !change.is_based_on(&before.state)? {
        return Err(invalid(
            "State proposal is stale or based on another logical snapshot",
        ));
    }
    let mut next = input.clone();
    next.scheduler = String::from_utf8(change.encoded().to_vec()).map_err(invalid)?;
    validate(&next)?;
    Ok(next)
}
/// Session IDs and DB-context flags are captured data, not authentication.
/// No new session is created. Exact existing association is idempotent only.
pub fn bind_session(
    input: &Input,
    number: u64,
    id: SessionId,
    context: &JobContext,
    database_context: Option<bool>,
) -> io::Result<Input> {
    let before = checked(input)?;
    let mut next = input.clone();
    if let Some((_, bytes)) =
        before
            .sessions
            .prepare_binding(&before.state, number, id, context, database_context)?
    {
        next.sessions = String::from_utf8(bytes).map_err(invalid)?;
    }
    validate(&next)?;
    Ok(next)
}
/// Metadata-only attachment to an existing route. Never a physical pool join.
pub fn attach_claim(input: &Input, number: u64) -> io::Result<(Input, pools::Membership)> {
    let before = checked(input)?;
    let job = before
        .state
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Job missing"))?;
    let binding = job
        .binding
        .as_ref()
        .ok_or_else(|| invalid("Job lacks pinned queue identity"))?;
    pools::coordination::review_binding(&before.state, binding)?;
    let (pool_state, member) = pools::coordination::prepare_change(&before.pools, |s| {
        pools::coordination::attach(s, number, job)
    })?;
    let mut next = input.clone();
    next.pools = String::from_utf8(pools::persistent::encode(&pool_state)?).map_err(invalid)?;
    validate(&next)?;
    Ok((next, member))
}
/// Prepare both pre-execution associations together, without publishing either.
/// Failure returns no partial proposal; previous accepted phases are not undone.
/// Starting/context/session flags remain data, not proof of authentication or
/// physical enforcement. The real caller keeps those admission obligations.
pub fn prepare_worker(
    input: &Input,
    number: u64,
    id: SessionId,
    context: &JobContext,
    database_context: Option<bool>,
) -> io::Result<(Input, pools::Membership)> {
    let before = checked(input)?;
    let job = before
        .state
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Job missing"))?;
    let binding = job
        .binding
        .as_ref()
        .ok_or_else(|| invalid("Job lacks pinned queue identity"))?;
    pools::coordination::review_binding(&before.state, binding)?;
    let (pool_state, member) = pools::coordination::prepare_change(&before.pools, |s| {
        pools::coordination::attach(s, number, job)
    })?;
    let session =
        before
            .sessions
            .prepare_binding(&before.state, number, id, context, database_context)?;
    let mut next = input.clone();
    next.pools = String::from_utf8(pools::persistent::encode(&pool_state)?).map_err(invalid)?;
    if let Some((_, bytes)) = session {
        next.sessions = String::from_utf8(bytes).map_err(invalid)?;
    }
    validate(&next)?;
    Ok((next, member))
}
/// Receipt comparison, not proof of reaping or empty process groups. Installed
/// executor retains those obligations; unknown/interrupted records cannot settle.
pub fn settle(
    input: &Input,
    number: u64,
    process: Option<&ProcessIdentity>,
    result: &JobResult,
) -> io::Result<Input> {
    let before = checked(input)?;
    let job = before
        .state
        .jobs
        .get(&number)
        .ok_or_else(|| invalid("Pool terminal job missing"))?;
    let (pool_state, ()) = pools::coordination::prepare_change(&before.pools, |s| {
        pools::coordination::release_terminal(s, number, job, process, result)
    })?;
    let mut next = input.clone();
    next.pools = String::from_utf8(pools::persistent::encode(&pool_state)?).map_err(invalid)?;
    validate(&next)?;
    Ok(next)
}
#[cfg(test)]
mod tests;
