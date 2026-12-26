//! Sealed snapshots, private recovery and explicit retention of PF journal events.
use super::*;
mod recovery;

const MAX_EVENTS: i64 = 4096;
const MAX_BYTES: i64 = 16 * 1024 * 1024;
const MAX_RECEIVERS: i64 = 32;

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Create(String),
    List {
        history: bool,
        from: i64,
        max: i64,
    },
    Points {
        receiver: String,
        id: i64,
        from: i64,
        max: i64,
    },
    Delete {
        name: String,
        id: i64,
    },
    Recover(recovery::Request),
}

fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}

fn parse(fields: &BTreeMap<String, String>) -> Result<Action> {
    let op = required(fields, "OP")?;
    let allowed: &[&str] = match op {
        "CREATE" => &["FILE", "LIB", "OP", "RCV"],
        "LIST" | "HISTORY" => &["FILE", "LIB", "OP", "FROMID", "MAXENT"],
        "POINTS" => &["FILE", "LIB", "OP", "RCV", "RCVID", "FROMID", "MAXENT"],
        "DELETE" => &["FILE", "LIB", "OP", "RCV", "RCVID", "CONFIRM"],
        "RECOVER" => &[
            "FILE", "LIB", "OP", "RCV", "RCVID", "CONFIRM", "TOFILE", "ATUTC",
        ],
        _ => {
            return Err(invalid(
                "OP requires CREATE, LIST, HISTORY, POINTS, RECOVER or DELETE",
            ));
        }
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported receiver parameter for this OP"));
    }
    match op {
        "CREATE" => Ok(Action::Create(name(required(fields, "RCV")?)?)),
        "RECOVER" => Ok(Action::Recover(recovery::parse(fields)?)),
        "DELETE" => {
            if required(fields, "CONFIRM")? != "*YES" {
                return Err(invalid("Receiver deletion requires CONFIRM(*YES)"));
            }
            required(fields, "RCVID")?;
            Ok(Action::Delete {
                name: name(required(fields, "RCV")?)?,
                id: journal::positive(fields, "RCVID", 0)?,
            })
        }
        _ => {
            let max = journal::positive(fields, "MAXENT", 128)?;
            if max > 128 {
                return Err(invalid("MAXENT requires 1..128"));
            }
            let from = journal::positive(fields, "FROMID", 1)?;
            if op == "POINTS" {
                required(fields, "RCVID")?;
                return Ok(Action::Points {
                    receiver: name(required(fields, "RCV")?)?,
                    id: journal::positive(fields, "RCVID", 0)?,
                    from,
                    max,
                });
            }
            Ok(Action::List {
                history: op == "HISTORY",
                from,
                max,
            })
        }
    }
}

fn output(tables: Vec<ResultTable>) -> Result<CommandOutput> {
    if serde_json::to_vec(&tables)?.len() > 512 * 1024 {
        return Err(invalid("Receiver metadata exceeds result limit"));
    }
    Ok(CommandOutput {
        message: tables
            .iter()
            .map(ResultTable::display)
            .collect::<Vec<_>>()
            .join("\n"),
        tables,
    })
}

fn table_rows(rows: &[Row], max: usize) -> Result<ResultTable> {
    Ok(ResultTable {
        columns: rows
            .first()
            .map(|row| {
                row.columns()
                    .iter()
                    .map(|col| col.name().to_ascii_uppercase())
                    .collect()
            })
            .unwrap_or_default(),
        rows: rows
            .iter()
            .take(max)
            .map(|row| {
                (0..row.len())
                    .map(|index| row.try_get::<_, Option<String>>(index).map_err(Error::from))
                    .collect()
            })
            .collect::<Result<_>>()?,
    })
}

const RECEIVER_COLUMNS: &str = "id::text AS rcvid,name AS rcv,object_id::text,
 captured_library,captured_file,entry_count::text AS entries,logical_bytes::text,
 first_sequence::text,last_sequence::text,created_uid::text,created_job,
 to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS captured_utc,
 'SEALED'::text AS state";

fn list(
    tx: &mut admin::Transaction<'_>,
    file: i64,
    history: bool,
    from: i64,
    max: i64,
) -> Result<Vec<ResultTable>> {
    let columns = if history {
        "id::text AS event_id,receiver_id::text AS rcvid,name AS rcv,operation,
        entry_count::text AS entries,logical_bytes::text,first_sequence::text,last_sequence::text,
        actor_uid::text,actor_job,to_char(recorded_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS recorded_utc"
    } else {
        RECEIVER_COLUMNS
    };
    let table = if history {
        "journal_receiver_events"
    } else {
        "journal_receivers"
    };
    // Table and column strings are compile-time constants, never caller SQL.
    let query = format!(
        "SELECT {columns} FROM l400_catalog.{table} WHERE object_id=$1 AND id >= $2 ORDER BY id LIMIT $3"
    );
    let rows = tx.query(&query, &[&file, &from, &(max + 1)])?;
    let more = rows.len() > max as usize;
    let mut entries = table_rows(&rows, max as usize)?;
    // Keep column names even for an empty page, without a second snapshot.
    if entries.columns.is_empty() {
        entries.columns = tx.column_names(&query)?;
    }
    let next = if more {
        let last: String = rows[max as usize - 1].try_get(0)?;
        Some(
            last.parse::<i64>()
                .ok()
                .and_then(|id| id.checked_add(1))
                .ok_or_else(|| invalid("Receiver sequence overflow"))?
                .to_string(),
        )
    } else {
        None
    };
    Ok(vec![
        entries,
        ResultTable {
            columns: ["FROMID", "MAXENT", "COUNT", "HAS_MORE", "NEXT_FROMID"]
                .map(str::to_owned)
                .to_vec(),
            rows: vec![vec![
                Some(from.to_string()),
                Some(max.to_string()),
                Some(rows.len().min(max as usize).to_string()),
                Some(if more { "YES" } else { "NO" }.into()),
                next,
            ]],
        },
    ])
}

impl Job {
    pub(super) fn journal_receivers(
        &self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        let action = parse(fields)?;
        let read_only = matches!(action, Action::List { .. } | Action::Points { .. });
        if !read_only {
            self.require_autocommit()?;
        }
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        let mut tx = admin
            .build_transaction()
            .isolation_level(::postgres::IsolationLevel::RepeatableRead)
            .read_only(read_only)
            .start()?;
        tx.batch_execute("SET LOCAL search_path=pg_catalog; SET LOCAL statement_timeout=30000; SET LOCAL lock_timeout=2000")?;
        let current = journal::authorize(&mut tx, file, self.uid, &groups)?;
        let tables = match action {
            Action::List { history, from, max } => list(&mut tx, current.id, history, from, max)?,
            Action::Points {
                receiver,
                id,
                from,
                max,
            } => recovery::points(&mut tx, &current, &receiver, id, from, max)?,
            Action::Recover(request) => recovery::recover(self, &mut tx, &current, request)?,
            Action::Create(receiver) => {
                let active: i64 = tx
                    .query_one(
                        "SELECT count(*) FROM l400_catalog.journal_receivers WHERE object_id=$1",
                        &[&current.id],
                    )?
                    .get(0);
                if active >= MAX_RECEIVERS {
                    return Err(invalid(
                        "Receiver capacity exhausted (32 per PF); no eviction",
                    ));
                }
                let count: i64 = tx.query_one("SELECT count(*) FROM (SELECT 1 FROM l400_catalog.journal WHERE object_id=$1 LIMIT 4097) bounded", &[&current.id])?.get(0);
                if count > MAX_EVENTS {
                    return Err(invalid(
                        "Receiver capture exceeds 4096 events; no truncation",
                    ));
                }
                let statistics = tx.query_one("SELECT
                    COALESCE(sum(COALESCE(octet_length(before_image::text),0)::bigint+COALESCE(octet_length(after_image::text),0)+octet_length(member)+octet_length(actor)+octet_length(operation)+64),0)::bigint,
                    min(sequence),max(sequence) FROM l400_catalog.journal WHERE object_id=$1", &[&current.id])?;
                let bytes: i64 = statistics.get(0);
                if bytes > MAX_BYTES {
                    return Err(invalid(
                        "Receiver capture exceeds 16 MiB logical bytes; no truncation",
                    ));
                }
                let first: Option<i64> = statistics.get(1);
                let last: Option<i64> = statistics.get(2);
                let id: i64 = tx.query_one("INSERT INTO l400_catalog.journal_receivers(object_id,name,captured_library,captured_file,entry_count,logical_bytes,first_sequence,last_sequence,created_uid,created_job)
                    VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) RETURNING id", &[&current.id,&receiver,&current.library,&current.name,&count,&bytes,&first,&last,&i64::from(self.uid),&self.job_id])?.get(0);
                let copied = tx.execute("INSERT INTO l400_catalog.journal_receiver_entries(receiver_id,sequence,object_id,member,rrn,operation,actor,transaction_id,recorded_at,before_image,after_image)
                    SELECT $1,sequence,object_id,member,rrn,operation,actor,transaction_id,recorded_at,before_image,after_image FROM l400_catalog.journal WHERE object_id=$2", &[&id,&current.id])?;
                if copied != count as u64 {
                    return Err(invalid("Receiver snapshot count changed"));
                }
                receiver_event(&mut tx, id, "CREATE", self.uid, &self.job_id)?;
                let rows = tx.query(
                    &format!(
                        "SELECT {RECEIVER_COLUMNS} FROM l400_catalog.journal_receivers WHERE id=$1"
                    ),
                    &[&id],
                )?;
                vec![table_rows(&rows, 1)?]
            }
            Action::Delete { name, id } => {
                let receiver = tx.query_opt("SELECT entry_count FROM l400_catalog.journal_receivers WHERE id=$1 AND object_id=$2 AND name=$3", &[&id,&current.id,&name])?
                    .ok_or_else(|| invalid("Reviewed receiver name/ID no longer exists for this PF"))?;
                let expected: i64 = receiver.get(0);
                let actual: i64 = tx.query_one("SELECT count(*) FROM l400_catalog.journal_receiver_entries WHERE receiver_id=$1", &[&id])?.get(0);
                if actual != expected {
                    return Err(invalid("Receiver entry count differs from sealed manifest"));
                }
                receiver_event(&mut tx, id, "DELETE", self.uid, &self.job_id)?;
                if tx.execute("DELETE FROM l400_catalog.journal_receivers WHERE id=$1 AND object_id=$2 AND name=$3", &[&id,&current.id,&name])? != 1 {
                    return Err(invalid("Receiver identity changed during retention"));
                }
                vec![ResultTable {
                    columns: ["RCVID", "RCV", "REMOVED_ENTRIES", "STATE"]
                        .map(str::to_owned)
                        .to_vec(),
                    rows: vec![vec![
                        Some(id.to_string()),
                        Some(name),
                        Some(actual.to_string()),
                        Some("DELETED".into()),
                    ]],
                }]
            }
        };
        let result = output(tables)?;
        tx.commit()?;
        Ok(result)
    }
}

fn receiver_event(
    tx: &mut admin::Transaction<'_>,
    id: i64,
    operation: &str,
    uid: u32,
    job: &str,
) -> Result<()> {
    if tx.execute("INSERT INTO l400_catalog.journal_receiver_events(object_id,receiver_id,name,operation,entry_count,logical_bytes,first_sequence,last_sequence,actor_uid,actor_job)
        SELECT object_id,id,name,$2,entry_count,logical_bytes,first_sequence,last_sequence,$3,$4 FROM l400_catalog.journal_receivers WHERE id=$1", &[&id,&operation,&i64::from(uid),&job])? != 1 {
        return Err(invalid("Receiver lifecycle manifest was not recorded"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fields(source: &str) -> BTreeMap<String, String> {
        crate::cl::parse_fields(source).unwrap()
    }
    #[test]
    fn receiver_retention_requires_exact_review_and_confirmation() {
        assert_eq!(
            parse(&fields("OP(DELETE) RCV(SNAP) RCVID(7) CONFIRM(*YES)")).unwrap(),
            Action::Delete {
                name: "SNAP".into(),
                id: 7
            }
        );
        for raw in [
            "OP(DELETE) RCV(SNAP) RCVID(7)",
            "OP(DELETE) RCV(SNAP) RCVID(7) CONFIRM(*NO)",
            "OP(DELETE) RCV(SNAP) CONFIRM(*YES)",
            "OP(DELETE) RCVID(7) CONFIRM(*YES)",
            "OP(DELETE) RCV(SNAP) RCVID(0) CONFIRM(*YES)",
            "OP(DELETE) RCV(SNAP) RCVID(7) CONFIRM(*YES) MAXENT(1)",
        ] {
            assert!(parse(&fields(raw)).is_err(), "{raw}");
        }
    }
    #[test]
    fn receiver_commands_reject_unsupported_policies_and_unbounded_pages() {
        assert_eq!(
            parse(&fields("OP(CREATE) RCV(snap)")).unwrap(),
            Action::Create("SNAP".into())
        );
        assert_eq!(
            parse(&fields("OP(HISTORY) FROMID(9) MAXENT(1)")).unwrap(),
            Action::List {
                history: true,
                from: 9,
                max: 1
            }
        );
        for raw in [
            "OP(ROTATE)",
            "OP(PURGE)",
            "OP(CREATE) RCV(SNAP) AGE(1)",
            "OP(CREATE)",
            "OP(LIST) RCV(SNAP)",
            "OP(LIST) MAXENT(129)",
            "OP(HISTORY) FROMID(0)",
            "OP(LIST) MAXENT(-1)",
        ] {
            assert!(parse(&fields(raw)).is_err(), "{raw}");
        }
    }
}
