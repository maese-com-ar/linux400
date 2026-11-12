//! Bounded committed metadata inspection; sequence is not a commit watermark.
use super::*;

const MAX_ENTRIES: i64 = 128;

pub(super) fn positive(fields: &BTreeMap<String, String>, key: &str, default: i64) -> Result<i64> {
    let Some(source) = fields.get(key) else {
        return Ok(default);
    };
    if source.is_empty() || !source.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid(format!("{key} requires a positive integer")));
    }
    source
        .parse::<i64>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid(format!("{key} requires a positive signed-64-bit integer")))
}

fn bounds(fields: &BTreeMap<String, String>) -> Result<(i64, i64)> {
    let from = positive(fields, "FROMSEQ", 1)?;
    let max = positive(fields, "MAXENT", MAX_ENTRIES)?;
    if max > MAX_ENTRIES {
        return Err(invalid("MAXENT requires 1..128"));
    }
    Ok((from, max))
}

pub(super) fn authorize(
    tx: &mut admin::Transaction<'_>,
    file: &FileDefinition,
    uid: u32,
    groups: &[u32],
) -> Result<FileDefinition> {
    if file.library == "QTEMP" || file.base_id.is_some() {
        return Err(invalid(
            "Journal operations require a permanent PostgreSQL PF",
        ));
    }
    let row = tx.query_opt(
        "SELECT * FROM l400_catalog.objects WHERE scope='' AND library=$1 AND name=$2 AND objtype='*FILE'",
        &[&file.library, &file.name],
    )?.ok_or_else(|| invalid("Journal file binding no longer exists"))?;
    let current = FileDefinition::from_row(&row)?;
    authority::require(tx, &current, uid, groups, 3)?;
    if current.id != file.id || current.base_id.is_some() {
        return Err(invalid(
            "Journal file identity changed; refresh the catalog",
        ));
    }
    Ok(current)
}

impl Job {
    pub(super) fn journal_entries(
        &self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        let (from, max) = bounds(fields)?;
        let receiver = fields
            .contains_key("RCVID")
            .then(|| positive(fields, "RCVID", 0))
            .transpose()?;
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        let mut tx = admin
            .build_transaction()
            .isolation_level(::postgres::IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()?;
        tx.batch_execute("SET LOCAL search_path=pg_catalog; SET LOCAL statement_timeout=30000; SET LOCAL lock_timeout=2000")?;
        let current = authorize(&mut tx, file, self.uid, &groups)?;
        if let Some(id) = receiver
            && tx
                .query_opt(
                    "SELECT 1 FROM l400_catalog.journal_receivers WHERE id=$1 AND object_id=$2",
                    &[&id, &current.id],
                )?
                .is_none()
        {
            return Err(invalid("Receiver not found for this PF"));
        }
        // CASE bounds variable-length fields before receiving them from PostgreSQL.
        // Never select record images through this administrative connection.
        let source = if receiver.is_some() {
            "journal_receiver_entries"
        } else {
            "journal"
        };
        let selector = if receiver.is_some() {
            " AND receiver_id=$4"
        } else {
            ""
        };
        let query = format!("SELECT sequence,object_id,rrn,
             CASE WHEN octet_length(member) BETWEEN 1 AND 63 THEN member END AS member,
             CASE WHEN octet_length(actor) BETWEEN 1 AND 63 THEN actor END AS actor,
             CASE WHEN operation IN ('INSERT','UPDATE','DELETE') THEN operation END AS operation,
             transaction_id::text AS transaction_id,
             to_char(recorded_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS recorded_utc
             FROM l400_catalog.{source} WHERE object_id=$1 AND sequence >= $2{selector} ORDER BY sequence LIMIT $3");
        let limit = max + 1;
        let mut parameters: Vec<&(dyn ToSql + Sync)> = vec![&current.id, &from, &limit];
        if let Some(ref id) = receiver {
            parameters.push(id);
        }
        let entries = tx.query(&query, &parameters)?;
        // The full bounded query result, including the extra pagination row,
        // goes through one pure validator before any page is returned.
        let observed = entries
            .iter()
            .map(|row| -> Result<crate::journal::ObservedEntry> {
                Ok(crate::journal::ObservedEntry {
                    sequence: row.try_get("sequence")?,
                    object_id: row.try_get("object_id")?,
                    rrn: row.try_get("rrn")?,
                    member: row.try_get("member")?,
                    operation: row.try_get("operation")?,
                    actor: row.try_get("actor")?,
                    transaction: row.try_get("transaction_id")?,
                    recorded_utc: row.try_get("recorded_utc")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let page = crate::journal::Page::from_observed(
            crate::journal::Binding {
                object_id: current.id,
                library: current.library,
                file: current.name,
            },
            crate::journal::Bounds::new(from, max as usize)?,
            observed,
        )?;
        tx.commit()?; // same read-only administrative snapshot, never the job TX
        page.output().map_err(Error::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspection_bounds_are_strict_and_finite() {
        assert_eq!(bounds(&BTreeMap::new()).unwrap(), (1, 128));
        let mut fields = BTreeMap::from([
            ("FROMSEQ".into(), i64::MAX.to_string()),
            ("MAXENT".into(), "1".into()),
        ]);
        assert_eq!(bounds(&fields).unwrap(), (i64::MAX, 1));
        for key in ["FROMSEQ", "MAXENT"] {
            let original = fields[key].clone();
            for source in [
                "",
                "0",
                "-1",
                "+1",
                " 1",
                "1.0",
                "1e1",
                "9223372036854775808",
                "١",
            ] {
                fields.insert(key.into(), source.into());
                assert!(bounds(&fields).is_err(), "{key}={source}");
            }
            fields.insert(key.into(), original);
        }
        fields.insert("MAXENT".into(), "129".into());
        assert!(bounds(&fields).is_err());
    }
}
