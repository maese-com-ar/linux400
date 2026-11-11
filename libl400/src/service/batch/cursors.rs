//! Current original authorities, immutable context and bounded durable materialization.
use super::{
    Manager, PeerCredentials, Response, ResultTable, Session, definitions, invalid, locked,
    verify_binding,
};
use crate::{
    auth::L400Authority,
    scheduler::{
        QueueBinding, Scheduler,
        cursors::{Action, Cursor, Status},
    },
};
use std::{
    collections::BTreeMap,
    io,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};
pub(super) fn authorize(session: &Session, binding: &QueueBinding) -> io::Result<()> {
    verify_binding(session, binding)?;
    Manager::authority(session, &binding.queue, "*JOBQ", L400Authority::All)?;
    Manager::authority(session, &binding.subsystem, "*SBSD", L400Authority::All)
}
fn original_session(
    root: &std::path::Path,
    cursor: &Cursor,
    lifetime: crate::service::lifetime::Lease,
) -> io::Result<Session> {
    let a = &cursor.template.admission;
    let c = &a.context;
    let mut session = Session::create_with_lifetime(
        root,
        PeerCredentials {
            pid: std::process::id() as i32,
            uid: c.uid,
            gid: c.gid,
        },
        None,
        lifetime,
    )?;
    if session.context.identity.profile != c.profile
        || session.context.identity.group_ids != c.supplementary_gids
    {
        return Err(invalid("Cursor admitted NSS identity changed"));
    }
    session.context.current_library = c.current_library.clone();
    session.context.library_list = c.library_list.clone();
    session.batch_policy = a.policy.clone();
    session.batch_binding = cursor.binding.clone();
    authorize(
        &session,
        cursor
            .binding
            .as_ref()
            .ok_or_else(|| invalid("Cursor original binding missing"))?,
    )?;
    if let Some(policy) = &a.policy {
        let expected = definitions::admitted_context(&session, &policy.jobd.spec)?;
        if expected.current_library != c.current_library || expected.library_list != c.library_list
        {
            return Err(invalid("Cursor admitted JOBD context changed"));
        }
    }
    definitions::verify(&session)?;
    let tokens = crate::cl::tokenize(&a.command).map_err(invalid)?;
    if tokens
        .first()
        .is_none_or(|word| !word.eq_ignore_ascii_case("CALL"))
    {
        return Err(invalid("Cursor requires original CALL"));
    }
    let (program, library, _) = super::super::call::parameters(&tokens[1..])?;
    crate::context::with_context(&session.context, || {
        super::super::call::admit(root, &program, library.as_deref())
    })?;
    Ok(session)
}
impl Manager {
    /// Four cursors per turn, one insertion each. Rotation is only a fairness
    /// hint; persisted ledger/position alone define generation across restart.
    pub(super) fn materialize_cursors(
        &self,
        catalog: &RwLock<()>,
        guard: Option<&super::KernelGuard>,
        stop: &AtomicBool,
        lifetime: &crate::service::lifetime::Lease,
    ) -> io::Result<()> {
        lifetime.check_root(&self.root)?;
        if stop.load(Ordering::SeqCst) || crate::cancellation::requested() {
            return Ok(());
        }
        // Empty/full/held cursors need no catalog access. Drop this preflight
        // store lock before acquiring catalog, preserving catalog->store order.
        let has_capacity = {
            let store = locked(&self.store)?;
            let mut available = false;
            for id in store.snapshot()?.cursors.keys() {
                if store.cursor_has_capacity(*id)? {
                    available = true;
                    break;
                }
            }
            available
        };
        if !has_capacity {
            return Ok(());
        }
        let _read = match catalog.try_read() {
            Ok(read) => read,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(()),
            Err(_) => return Err(invalid("Cursor catalog lock poisoned")),
        };
        if let Some(guard) = guard {
            guard.check()?;
        }
        if super::super::filesystem::pending(&self.root)? {
            return Ok(());
        }
        let mut store = locked(&self.store)?;
        super::resources::verify_profile_pins(&self.root, store.snapshot()?)?;
        let ids: Vec<_> = store
            .snapshot()?
            .cursors
            .values()
            .filter(|c| c.status == Status::Active)
            .map(|c| c.id)
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        let start = self.cursor_turn.fetch_add(4, Ordering::Relaxed) as usize % ids.len();
        for offset in 0..ids.len().min(4) {
            if stop.load(Ordering::SeqCst) || crate::cancellation::requested() {
                break;
            }
            let id = ids[(start + offset) % ids.len()];
            if !store.cursor_has_capacity(id)? {
                continue;
            }
            let cursor = store.snapshot()?.cursors[&id].clone();
            if original_session(&self.root, &cursor, lifetime.clone()).is_err() {
                continue;
            }
            let binding = cursor
                .binding
                .as_ref()
                .ok_or_else(|| invalid("Cursor pool binding missing"))?;
            match super::pools::admission(
                self,
                &mut store,
                binding,
                &cursor.template.admission.context,
            ) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => continue,
                Err(error) => return Err(error),
            }
            // Expected authorization/budget/capacity refusal leaves position
            // intact. A failed persistence poisons healthy state and propagates
            // through snapshot; it must never be silently retried in memory.
            if store.materialize_cursor(id, 1).is_err() {
                store.snapshot()?;
            }
        }
        Ok(())
    }
}
pub(super) fn command(
    session: &Session,
    store: &mut Scheduler,
    cmd: &str,
    f: &BTreeMap<String, String>,
) -> io::Result<Response> {
    let required = |key: &str| {
        f.get(key)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let id = required("CURSOR")?.parse().map_err(invalid)?;
    let review = store.review_cursor(id)?;
    authorize(
        session,
        review
            .cursor
            .binding
            .as_ref()
            .ok_or_else(|| invalid("Cursor original binding missing"))?,
    )?;
    let changed = if cmd == "L400CTLCUR" {
        if required("CONFIRM")? != "*YES" || crate::cancellation::requested() {
            return Err(invalid("Cursor confirmation/cancellation prevents change"));
        }
        let action = match required("ACTION")?.as_str() {
            "*HOLD" => Action::Hold,
            "*RELEASE" => Action::Release,
            "*CANCEL" => Action::Cancel,
            _ => return Err(invalid("Invalid cursor ACTION")),
        };
        store.control_cursor(id, required("REVIEW")?, action)?
    } else {
        0
    };
    let review = store.review_cursor(id)?;
    let current = original_session(
        &session.context.root,
        &review.cursor,
        session.lifetime.clone(),
    )
    .is_ok();
    Ok(Response {
        tables: vec![ResultTable {
            columns: [
                "CURSOR",
                "REVIEW",
                "STATUS",
                "WINDOW",
                "NEXT_ORDINAL",
                "NEXT_LOCAL",
                "BLOCK",
                "CONTROLLABLE",
                "CHANGED",
                "ORIGINAL_AUTH_CURRENT",
                "CADENCE",
                "HISTORY_COUNT",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rows: vec![vec![
                Some(id.to_string()),
                Some(review.token.clone()),
                Some(format!("{:?}", review.cursor.status)),
                Some(review.cursor.template.window.to_string()),
                Some(review.cursor.next_ordinal.to_string()),
                review.cursor.next_local.clone(),
                review.cursor.block.map(|b| format!("{b:?}")),
                Some(review.controllable().to_string()),
                Some(changed.to_string()),
                Some(current.to_string()),
                Some(review.cursor.template.cadence.keyword().into()),
                Some(review.members.len().to_string()),
            ]],
        }],
        ..Response::status(
            "CPF0000",
            "Durable cursor; full history retained; current original authority required for generation",
        )
    })
}
#[cfg(test)]
mod tests;
