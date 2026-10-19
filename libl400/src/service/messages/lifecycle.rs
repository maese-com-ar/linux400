//! Conservative deletion of persistent queues with no durable or live references.
use super::*;
use std::{fs, os::unix::fs::MetadataExt};
impl Manager {
    /// Trusted service holds the exclusive catalog lock and checks KernelGuard/recovery.
    pub(in crate::service) fn delete_queue(
        &self,
        session: &Session,
        raw: &str,
    ) -> io::Result<Response> {
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields
            .keys()
            .any(|k| !["MSGQ", "OBJID", "CONFIRM"].contains(&k.as_str()))
        {
            return Err(invalid("Unsupported DLTMSGQ parameter"));
        }
        if required(&fields, "CONFIRM")? != "*YES" {
            return Err(invalid("CONFIRM(*YES) required for DLTMSGQ"));
        }
        let expected = required(&fields, "OBJID")?;
        let (path, id, _, identity) = Self::authorize(
            session,
            required(&fields, "MSGQ")?,
            Operation::Admin,
            Some(expected),
        )?;
        let library = path.parent().ok_or_else(denied)?;
        if library.file_name().and_then(|v| v.to_str()) == Some("QTEMP")
            || library.parent() != Some(session.context.root.as_path())
            || !fs::symlink_metadata(library)?.is_dir()
            || object::describe_object(library).map_err(invalid)?.objtype != "*LIB"
            || !crate::auth::check_authority_for_identity(library, &identity, L400Authority::Change)
                .map_err(invalid)?
        {
            return Err(denied());
        }
        let m = fs::symlink_metadata(&path)?;
        if !m.is_file() || m.nlink() != 1 {
            return Err(denied());
        }
        let mut store = self.store()?;
        let mut waits = self.waits()?;
        let deliveries = self
            .deliveries
            .lock()
            .map_err(|_| invalid("Message delivery state unavailable"))?;
        if store.has_queue_references(&id)?
            || waits.has_queue_references(&id)?
            || deliveries
                .iter()
                .any(|((queue, _), count)| queue == &id && *count > 0)
        {
            return Err(invalid(
                "Message queue has durable history, wait or delivery references; no deletion or implicit purge",
            ));
        }
        let mut context = session.context.clone();
        context.identity = identity;
        crate::context::with_context(&context, || {
            super::super::filesystem::move_or_delete(&context.root, &path, None)
        })?;
        Ok(table(
            &["QUEUE_ID", "STATE"],
            vec![vec![id, "DELETED".into()]],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth_granular::Grant;
    fn rights(
        root: &std::path::Path,
        path: &std::path::Path,
        session: &Session,
        authority: L400Authority,
    ) {
        if fs::symlink_metadata(path).unwrap().is_dir() {
            crate::auth::grant_object_authority(path, &session.context.identity.profile, authority)
                .unwrap();
        } else {
            super::super::super::authority::fixture_grant(
                root,
                path,
                session.peer.uid,
                &session.context.identity.profile,
                Grant::legacy(authority),
            )
            .unwrap();
        }
    }
    #[test]
    fn deletion_requires_both_current_authorities_exact_id_confirm_and_no_reference() {
        let (root, path, manager, sender, operator, _catalog) = super::super::tests::fixture();
        crate::context::with_context(&sender.context, || {
            let grant = |p: &std::path::Path, who: &Session, authority| {
                rights(root.path(), p, who, authority)
            };
            let queue = "synthetic-inquiry-queue";
            let fields = format!("MSGQ(QSYS/FIXTURE) OBJID({queue}) CONFIRM(*YES)");
            assert!(manager.delete_queue(&operator, &fields).is_err());
            grant(&path, &operator, L400Authority::All);
            assert!(manager.delete_queue(&operator, &fields).is_err()); // library USE is insufficient
            grant(&root.path().join("QSYS"), &operator, L400Authority::Change);
            for raw in [
                "MSGQ(QSYS/FIXTURE)",
                "MSGQ(QSYS/FIXTURE) OBJID(wrong) CONFIRM(*YES)",
                "MSGQ(QSYS/FIXTURE) OBJID(synthetic-inquiry-queue) CONFIRM(*NO)",
                "MSGQ(QSYS/FIXTURE) OBJID(synthetic-inquiry-queue) CONFIRM(*YES) FORCE(*YES)",
            ] {
                assert!(manager.delete_queue(&operator, raw).is_err());
                assert!(path.exists());
            }
            let state = root.path().join(".messages/state.json");
            let before = fs::read(&state).unwrap();
            let response = manager.delete_queue(&operator, &fields).unwrap();
            assert_eq!(
                response.tables[0].rows[0],
                [Some(queue.into()), Some("DELETED".into())]
            );
            assert!(!path.exists());
            assert_eq!(fs::read(&state).unwrap(), before);
            assert!(manager.delete_queue(&operator, &fields).is_err());
        });
    }
    #[test]
    fn live_and_retired_messages_block_without_mutation() {
        let (root, path, manager, sender, _operator, _catalog) = super::super::tests::fixture();
        crate::context::with_context(&sender.context, || {
            let queue = "synthetic-inquiry-queue";
            let args = format!("MSGQ(QSYS/FIXTURE) OBJID({queue}) CONFIRM(*YES)");
            for target in [&path, &root.path().join("QSYS")] {
                rights(root.path(), target, &sender, L400Authority::All);
            }
            let state = root.path().join(".messages/state.json");
            let actor = Actor {
                uid: sender.peer.uid,
                profile: sender.context.identity.profile.clone(),
                job: sender.job_id.clone(),
            };
            let n = manager
                .store()
                .unwrap()
                .send_typed(queue, actor.clone(), "send", "private", Kind::Informational)
                .unwrap()
                .number;
            assert!(manager.delete_queue(&sender, &args).is_err());
            manager
                .store()
                .unwrap()
                .acknowledge(queue, n, actor.clone(), "ack")
                .unwrap();
            assert!(manager.delete_queue(&sender, &args).is_err());
            manager
                .store()
                .unwrap()
                .retire(queue, n, actor, "remove")
                .unwrap();
            let bytes = fs::read(&state).unwrap();
            assert!(manager.store().unwrap().queue(queue).unwrap().is_empty());
            assert!(manager.delete_queue(&sender, &args).is_err());
            assert!(path.exists());
            assert_eq!(fs::read(&state).unwrap(), bytes);
        });
    }
    #[test]
    fn live_and_terminal_wait_reference_alone_prevents_queue_deletion() {
        let (root, path, manager, sender, _operator, _catalog) = super::super::tests::fixture();
        crate::context::with_context(&sender.context, || {
            for target in [&path, &root.path().join("QSYS")] {
                rights(root.path(), target, &sender, L400Authority::All);
            }
            let queue = "synthetic-inquiry-queue";
            assert!(manager.store().unwrap().queue(queue).unwrap().is_empty());
            let attempt = waits::Attempt {
                id: 0,
                job: 7,
                session: crate::scheduler::SessionId::try_from(sender.job_id.clone()).unwrap(),
                uid: sender.peer.uid,
                profile: sender.context.identity.profile.clone(),
                queue: "QSYS/FIXTURE".into(),
                queue_id: queue.into(),
                message: 7,
                state: waits::State::Waiting,
            };
            let id = manager.waits().unwrap().begin(attempt).unwrap();
            let args = format!("MSGQ(QSYS/FIXTURE) OBJID({queue}) CONFIRM(*YES)");
            assert!(
                manager
                    .delete_queue(&sender, &args)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("references")
            );
            manager
                .waits()
                .unwrap()
                .finish(id, waits::State::Timeout)
                .unwrap();
            let before = fs::read(root.path().join(".messages/waits.json")).unwrap();
            assert!(
                manager
                    .delete_queue(&sender, &args)
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("references")
            );
            assert!(path.exists());
            assert_eq!(
                fs::read(root.path().join(".messages/waits.json")).unwrap(),
                before
            );
        });
    }
}
