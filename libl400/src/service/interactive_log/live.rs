//! Only the server thread holding a connection may register or change its
//! liveness. Retained log headers and borrowed program channels do not count.
use super::{Manager, Session, invalid};
use crate::{
    scheduler::SessionId,
    service::{InteractiveJob, InteractiveQuery, MAX_CLIENTS, Response, command_catalog},
};
use std::{
    collections::BTreeMap,
    io,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

struct Observation {
    id: SessionId,
    uid: u32,
    profile: String,
    since: Instant,
    command: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Directory(Mutex<BTreeMap<u64, Observation>>);

impl Directory {
    fn lock(&self) -> io::Result<MutexGuard<'_, BTreeMap<u64, Observation>>> {
        self.0
            .lock()
            .map_err(|_| invalid("Interactive job directory unavailable"))
    }
}

pub(in crate::service) struct Connection {
    owner: Arc<Manager>,
    number: u64,
}

impl Connection {
    fn set(&self, command: Option<&'static str>) -> io::Result<()> {
        let mut rows = self.owner.live.lock()?;
        rows.get_mut(&self.number)
            .ok_or_else(|| invalid("Job connection closed"))?
            .command = command;
        Ok(())
    }

    pub(in crate::service) fn begin(&self, command: &str) -> io::Result<()> {
        // Never publish a free-form verb, program name or request arguments.
        let label = (command.len() <= 32)
            .then(|| crate::cmd::command_metadata(command))
            .flatten()
            .map_or("OTHER", |metadata| metadata.name);
        self.set(Some(label))
    }

    pub(in crate::service) fn waiting(&self) -> io::Result<()> {
        self.set(None)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Ok(mut rows) = self.owner.live.lock() {
            rows.remove(&self.number);
        }
    }
}

impl Manager {
    pub(in crate::service) fn connect(
        self: &Arc<Self>,
        session: &Session,
    ) -> io::Result<Connection> {
        let id = SessionId::try_from(session.job_id.clone())?;
        let mut rows = self.live.lock()?;
        if rows.len() >= MAX_CLIENTS || rows.values().any(|row| row.id == id) {
            return Err(invalid("Duplicate or excess interactive session"));
        }
        // The display number is unique among concurrent connections, not a
        // durable scheduler key. Short collisions must not replace a peer.
        let seed = u64::from_str_radix(&id.as_str()[..12], 16).map_err(invalid)?;
        let number = (0..=rows.len() as u64)
            .map(|n| (seed + n) % 999999 + 1)
            .find(|n| !rows.contains_key(n))
            .ok_or_else(|| invalid("Interactive job capacity"))?;
        rows.insert(
            number,
            Observation {
                id,
                uid: session.peer.uid,
                profile: session.context.identity.profile.clone(),
                since: Instant::now(),
                command: None,
            },
        );
        Ok(Connection {
            owner: self.clone(),
            number,
        })
    }

    pub(in crate::service) fn jobs(
        &self,
        session: &Session,
        query: &InteractiveQuery,
    ) -> io::Result<Response> {
        let rows = self.live.lock()?;
        let own = |row: &Observation| {
            row.uid == session.peer.uid && row.profile == session.context.identity.profile
        };
        if !rows
            .values()
            .any(|row| own(row) && row.id.as_str() == session.job_id)
        {
            return Err(invalid("This interactive connection has closed"));
        }
        let observed: Vec<_> = rows
            .iter()
            .filter(|(_, row)| own(row))
            .map(|(&number, row)| InteractiveJob {
                number,
                profile: row.profile.clone(),
                uid: row.uid,
                name: InteractiveJob::device(&row.id),
                status: if row.command.is_some() {
                    "ACTIVE"
                } else {
                    "WAIT"
                }
                .into(),
                command: row.command.map(str::to_owned),
                age_seconds: row.since.elapsed().as_secs(),
                session: row.id.clone(),
                current: row.id.as_str() == session.job_id,
            })
            .filter(|job| query.matches(job))
            .collect();
        drop(rows);
        if let InteractiveQuery::One { log, .. } = query {
            let [job] = observed.as_slice() else {
                return Err(invalid(
                    "Interactive job unavailable or session changed. Refresh WRKACTJOB.",
                ));
            };
            if let Some((from, max)) = log {
                command_catalog::authorize_compiled(session, "L400DSPSESSIONLOG")?;
                let result = self.query_limited(
                    session,
                    &format!("SESSION('{}') FROM({from})", job.session.as_str()),
                    Some(*max),
                )?;
                if !self
                    .live
                    .lock()?
                    .get(&job.number)
                    .is_some_and(|row| row.id == job.session && own(row))
                {
                    return Err(invalid("Interactive job closed during history review"));
                }
                return Ok(result);
            }
        }
        Ok(Response {
            tables: vec![query.table(&observed)?],
            ..Response::status(
                "CPF0000",
                format!(
                    "{} interactive job(s) for the current UID and profile",
                    observed.len()
                ),
            )
        })
    }
}
