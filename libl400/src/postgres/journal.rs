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

fn metadata_text(row: &Row, column: &str, limit: usize) -> Result<String> {
    row.try_get::<_, Option<String>>(column)?
        .filter(|text| {
            !text.is_empty() && text.len() <= limit && !text.chars().any(char::is_control)
        })
        .ok_or_else(|| invalid(format!("Invalid journal metadata: {column}")))
}

pub(super) fn authorize(
    tx: &mut ::postgres::Transaction<'_>,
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
        let mut admin = self.database.admin()?;
        let groups = admin.principals.get(&self.uid).cloned().unwrap_or_default();
        let mut tx = admin
            .client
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
        let more = entries.len() > max as usize;
        let mut last = from - 1;
        let mut rows = Vec::new();
        for row in entries.iter().take(max as usize) {
            let sequence: i64 = row.try_get("sequence")?;
            let object: i64 = row.try_get("object_id")?;
            let rrn: i64 = row.try_get("rrn")?;
            if sequence <= last || object != current.id || rrn <= 0 {
                return Err(invalid("Invalid journal sequence, object or RRN"));
            }
            let member = metadata_text(row, "member", 63)?;
            if name(&member)? != member {
                return Err(invalid("Invalid journal member name"));
            }
            let transaction = metadata_text(row, "transaction_id", 20)?;
            if !transaction.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(invalid("Invalid journal transaction ID"));
            }
            rows.push(vec![
                Some(sequence.to_string()),
                Some(object.to_string()),
                Some(current.library.clone()),
                Some(current.name.clone()),
                Some(member),
                Some(rrn.to_string()),
                Some(metadata_text(row, "operation", 6)?),
                Some(metadata_text(row, "actor", 63)?),
                Some(transaction),
                Some(metadata_text(row, "recorded_utc", 40)?),
            ]);
            last = sequence;
        }
        tx.commit()?;
        let next = if more {
            Some(
                last.checked_add(1)
                    .ok_or_else(|| invalid("Journal sequence overflow"))?
                    .to_string(),
            )
        } else {
            None
        };
        let page = ResultTable {
            columns: [
                "FROMSEQ",
                "MAXENT",
                "COUNT",
                "HAS_MORE",
                "NEXT_FROMSEQ",
                "ORDER",
                "CONSISTENCY",
            ]
            .map(str::to_owned)
            .to_vec(),
            rows: vec![vec![
                Some(from.to_string()),
                Some(max.to_string()),
                Some(rows.len().to_string()),
                Some(if more { "YES" } else { "NO" }.into()),
                next,
                Some("ALLOCATION_SEQUENCE".into()),
                Some("COMMITTED_SNAPSHOT_NOT_WATERMARK".into()),
            ]],
        };
        let entries = ResultTable {
            columns: [
                "SEQUENCE",
                "OBJECT_ID",
                "CURRENT_LIBRARY",
                "CURRENT_FILE",
                "MEMBER",
                "RRN",
                "OPERATION",
                "SQL_ACTOR_ROLE",
                "TRANSACTION_ID",
                "RECORDED_UTC",
            ]
            .map(str::to_owned)
            .to_vec(),
            rows,
        };
        let tables = vec![entries, page];
        if serde_json::to_vec(&tables)?.len() > 512 * 1024 {
            return Err(invalid("Journal metadata exceeds result limit"));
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
