//! Read-only queue inventory under the existing catalog lock. A queue may
//! exist before the first spool admission. Never open a queue to create it.
use super::*;
use std::{collections::BTreeSet, fs};

const MAX_QUEUES: usize = 256;

pub(super) fn scope(value: Option<&str>) -> io::Result<Option<Option<String>>> {
    match value {
        None | Some("*ALL") => Ok(Some(None)),
        Some(spec) if spec.ends_with("/*ALL") => {
            let library = spec.strip_suffix("/*ALL").unwrap();
            object::validate_object_name(library).map_err(invalid)?;
            if library.eq_ignore_ascii_case("QTEMP") {
                return Err(denied());
            }
            Ok(Some(Some(library.to_string())))
        }
        Some(_) => Ok(None),
    }
}

impl Manager {
    pub(super) fn visible_queues(
        &self,
        session: &Session,
        selected: Option<&str>,
    ) -> io::Result<Vec<QueueRef>> {
        let mut names = Vec::new();
        let mut ids = BTreeSet::new();
        let identity = &session.context.identity;
        let mut found = false;
        for entry in fs::read_dir(&self.root)? {
            if crate::cancellation::requested() {
                return Err(invalid("Queue inventory cancelled"));
            }
            let entry = entry?;
            let component = entry.file_name();
            let Some(library) = component.to_str() else {
                continue;
            };
            if object::validate_object_name(library).is_err()
                || library.eq_ignore_ascii_case("QTEMP")
                || selected.is_some_and(|s| s != library)
                || !entry.file_type()?.is_dir()
                || xattr::get(entry.path(), "user.l400.objtype")?.as_deref() != Some(b"*LIB")
                || !auth::check_authority_for_identity(&entry.path(), identity, L400Authority::Use)
                    .unwrap_or(false)
            {
                continue;
            }
            found = true;
            for item in fs::read_dir(entry.path())? {
                if crate::cancellation::requested() {
                    return Err(invalid("Queue inventory cancelled"));
                }
                let item = item?;
                let component = item.file_name();
                let Some(name) = component.to_str() else {
                    continue;
                };
                if object::validate_object_name(name).is_err()
                    || !item.file_type()?.is_file()
                    || xattr::get(item.path(), "user.l400.objtype")?.as_deref() != Some(b"*OUTQ")
                {
                    continue;
                }
                let Ok((queue, _)) = self.authorize(
                    session,
                    &format!("{library}/{name}"),
                    L400Authority::Use,
                    None,
                ) else {
                    continue;
                };
                if queue.library != library
                    || queue.name != name
                    || queue.object_id.is_empty()
                    || queue.object_id.len() > 128
                    || !queue.object_id.bytes().all(|b| b.is_ascii_graphic())
                    || !ids.insert(queue.object_id.clone())
                {
                    return Err(denied());
                }
                names.push(queue);
                if names.len() > MAX_QUEUES {
                    return Err(invalid(
                        "Too many visible queues. Select OUTQ(LIB/*ALL) or OUTQ(LIB/QUEUE).",
                    ));
                }
            }
        }
        if selected.is_some() && !found {
            return Err(denied());
        }
        names.sort_by_cached_key(QueueRef::spec);
        Ok(names)
    }

    pub(super) fn inventory(
        &self,
        session: &Session,
        queues: Vec<QueueRef>,
        store: Option<&spool::Store>,
    ) -> io::Result<Response> {
        let mut rows = Vec::with_capacity(queues.len());
        for q in queues {
            if crate::cancellation::requested() {
                return Err(invalid("Queue inventory cancelled"));
            }
            self.authorize(session, &q.spec(), L400Authority::Use, Some(&q))?;
            let (held, count) = self.queue_status(session, store, &q)?;
            rows.push(queue_row(&q, held, count));
        }
        Ok(queue_result(rows))
    }

    pub(super) fn queue_status(
        &self,
        session: &Session,
        store: Option<&spool::Store>,
        queue: &QueueRef,
    ) -> io::Result<(bool, usize)> {
        let Some(store) = store else {
            return Ok((false, 0));
        };
        let Some(current) = store.queue(&queue.object_id)? else {
            return Ok((false, 0));
        };
        if current.identity != *queue {
            return Err(denied());
        }
        let identity = &session.context.identity;
        let admin = self
            .authorize(session, &queue.spec(), L400Authority::All, Some(queue))
            .is_ok();
        let count = store
            .files()?
            .iter()
            .filter(|f| {
                f.queue == queue.object_id
                    && f.state != State::Cancelled
                    && (admin
                        || f.source.uid == identity.uid && f.source.profile == identity.profile)
            })
            .count();
        Ok((current.held, count))
    }
}

pub(super) fn queue_row(q: &QueueRef, held: bool, count: usize) -> Vec<Option<String>> {
    vec![
        Some(q.spec()),
        Some(q.object_id.clone()),
        Some(if held { "YES" } else { "NO" }.into()),
        Some(count.to_string()),
    ]
}

pub(super) fn queue_result(rows: Vec<Vec<Option<String>>>) -> Response {
    let mut result = Response::status(
        "CPF0000",
        format!("{} authorized output queue(s)", rows.len()),
    );
    result.tables.push(ResultTable {
        columns: ["OUTQ", "QUEUE_ID", "HELD", "VISIBLE_FILES"]
            .map(String::from)
            .into(),
        rows,
    });
    result
}

#[cfg(test)]
mod tests {
    use super::super::tests::{admit, fixture, rights, run};
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn empty_queues_need_no_store_and_private_counts_require_current_authority() {
        let (root, m, owner, other, path) = fixture();
        let all = run(&m, &owner, "WRKOUTQ", "").unwrap();
        assert_eq!(all.tables[0].rows.len(), 1);
        assert_eq!(all.tables[0].rows[0][3].as_deref(), Some("0"));
        assert!(!root.path().join(".spool").exists());
        symlink(&path, root.path().join("QSYS/ALIAS")).unwrap();
        assert_eq!(
            run(&m, &other, "WRKOUTQ", "OUTQ(QSYS/*ALL)")
                .unwrap()
                .tables[0]
                .rows
                .len(),
            1
        );
        admit(&m, &owner);
        let count = |session: &Session| {
            run(&m, session, "WRKOUTQ", "OUTQ(*ALL)").unwrap().tables[0].rows[0][3].clone()
        };
        assert_eq!(count(&owner).as_deref(), Some("1"));
        assert_eq!(count(&other).as_deref(), Some("0"));
        rights(&path, &other, L400Authority::All);
        assert_eq!(count(&other).as_deref(), Some("1"));
        auth::set_object_authorities(&path, &[("*PUBLIC".into(), L400Authority::Exclude)].into())
            .unwrap();
        assert!(
            run(&m, &other, "WRKOUTQ", "").unwrap().tables[0]
                .rows
                .is_empty()
        );
    }

    #[test]
    fn controls_and_file_navigation_pin_the_selected_queue() {
        let (_root, m, owner, _other, path) = fixture();
        rights(&path, &owner, L400Authority::All);
        let q = "OUTQ(QSYS/FIXOUTQ)";
        let pin = format!("{q} OUTQID(synthetic-spool-queue)");
        for command in ["WRKOUTQ", "WRKSPLF", "DSPOUTQ", "HLDOUTQ", "RLSOUTQ"] {
            assert!(run(&m, &owner, command, &format!("{q} OUTQID(other)")).is_err());
            assert!(run(&m, &owner, command, "OUTQID(other)").is_err());
        }
        for invalid in [
            "OUTQ(*ALL) OUTQID(other)",
            "OUTQ(X/Y/*ALL)",
            "OUTQ(QTEMP/*ALL)",
            "OUTQ(MISSING/*ALL)",
        ] {
            assert!(run(&m, &owner, "WRKOUTQ", invalid).is_err());
        }
        admit(&m, &owner);
        assert_eq!(
            run(&m, &owner, "WRKSPLF", &pin).unwrap().tables[0]
                .rows
                .len(),
            1
        );
        for (command, value) in [("HLDOUTQ", "YES"), ("RLSOUTQ", "NO")] {
            run(&m, &owner, command, &pin).unwrap();
            assert_eq!(
                run(&m, &owner, "WRKOUTQ", "").unwrap().tables[0].rows[0][2].as_deref(),
                Some(value)
            );
        }
    }
}
