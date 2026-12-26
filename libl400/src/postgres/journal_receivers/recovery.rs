//! Rebuild a private PF at a sealed observation or a verified commit-time cut.
//! A sequence is only an ordering key for successive images of the same row.
use super::*;
use crate::data::transfer::{FileImage, MAX_MEMBERS};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Request {
    receiver: String,
    id: i64,
    target: String,
    cutoff: Option<String>,
}

pub(super) fn parse(fields: &BTreeMap<String, String>) -> Result<Request> {
    if required(fields, "CONFIRM")? != "*YES" {
        return Err(invalid("Recovery requires CONFIRM(*YES)"));
    }
    required(fields, "RCVID")?;
    let cutoff = fields.get("ATUTC").cloned();
    if let Some(value) = &cutoff {
        const MASK: &[u8] = b"0000-00-00T00:00:00.000000Z";
        if value.len() != MASK.len()
            || !value.bytes().zip(MASK).all(|(byte, expected)| {
                if *expected == b'0' {
                    byte.is_ascii_digit()
                } else {
                    byte == *expected
                }
            })
        {
            return Err(invalid("ATUTC requires YYYY-MM-DDTHH:MM:SS.ffffffZ"));
        }
    }
    Ok(Request {
        receiver: name(required(fields, "RCV")?)?,
        id: journal::positive(fields, "RCVID", 0)?,
        target: crate::data::commands::recovery_target(fields)?,
        cutoff,
    })
}

fn seal(
    tx: &mut admin::Transaction<'_>,
    file: &FileDefinition,
    id: i64,
    receiver: &str,
) -> Result<i64> {
    // Cross-check the creation record, source identity and current snapshot
    // statistics before asking the driver to materialize any row images.
    let row = tx.query_opt(
        "SELECT r.entry_count,r.logical_bytes,r.first_sequence,r.last_sequence
         FROM l400_catalog.journal_receivers r
         JOIN l400_catalog.journal_receiver_events c
           ON c.receiver_id=r.id AND c.object_id=r.object_id AND c.name=r.name
          AND c.operation='CREATE' AND c.entry_count=r.entry_count
          AND c.logical_bytes=r.logical_bytes AND c.actor_uid=r.created_uid AND c.actor_job=r.created_job
          AND c.first_sequence IS NOT DISTINCT FROM r.first_sequence
          AND c.last_sequence IS NOT DISTINCT FROM r.last_sequence
         WHERE r.id=$1 AND r.name=$2 AND r.object_id=$3 AND r.captured_library=$4 AND r.captured_file=$5
           AND NOT EXISTS (SELECT FROM l400_catalog.journal_receiver_events d
                            WHERE d.receiver_id=r.id AND d.operation='DELETE')",
        &[&id, &receiver, &file.id, &file.library, &file.name],
    )?.ok_or_else(|| invalid("Reviewed receiver no longer matches the source PF"))?;
    let actual = tx.query_one(
        "SELECT count(*),COALESCE(sum(COALESCE(octet_length(before_image::text),0)::bigint+
                  COALESCE(octet_length(after_image::text),0)+octet_length(member)+
                  octet_length(actor)+octet_length(operation)+64),0)::bigint,min(sequence),max(sequence)
         FROM (SELECT * FROM l400_catalog.journal_receiver_entries WHERE receiver_id=$1 LIMIT 4097) e",
        &[&id],
    )?;
    let count: i64 = actual.get(0);
    if count > MAX_EVENTS
        || actual.get::<_, i64>(1) > MAX_BYTES
        || (0..4).any(|i| row.get::<_, Option<i64>>(i) != actual.get::<_, Option<i64>>(i))
    {
        return Err(invalid(
            "Sealed receiver inventory differs from its manifest",
        ));
    }
    Ok(count)
}

/// Group by commit time, never by allocation sequence. The first time
/// containing an event outside this receiver limits the entire prefix.
struct Timeline {
    groups: BTreeMap<String, Vec<i64>>,
    missing: Option<String>,
}

fn timeline(tx: &mut admin::Transaction<'_>, source: i64, receiver: i64) -> Result<Timeline> {
    let tracking: bool = tx
        .query_one("SELECT current_setting('track_commit_timestamp')='on'", &[])?
        .get(0);
    if !tracking {
        return Err(invalid(
            "Commit timestamps unavailable. Omit ATUTC to recover the sealed snapshot",
        ));
    }
    // xid8 is epoch-qualified, pg_xact_commit_timestamp takes the short
    // form. Reject old or future XIDs, a logical reload with a different
    // inserting transaction, missing commit history and reversed clocks.
    // An xmin from a subtransaction shares its top-level commit timestamp.
    let entries = tx.query(
        r#"WITH live AS MATERIALIZED (
            SELECT sequence,recorded_at,transaction_id,xmin AS writer
            FROM l400_catalog.journal WHERE object_id=$1 LIMIT 4097
         ), times AS MATERIALIZED (
            SELECT *,pg_xact_commit_timestamp(transaction_id::xid) AS committed FROM live
         )
         SELECT j.sequence,e.receiver_id IS NOT NULL AND j.committed<=r.created_at,
                (pg_snapshot_xmax(pg_current_snapshot())::text::numeric - j.transaction_id::text::numeric
                  BETWEEN 1 AND 2147483647)
                AND j.committed=pg_xact_commit_timestamp(j.writer)
                AND j.committed BETWEEN j.recorded_at AND statement_timestamp(),
                to_char(j.committed AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
         FROM times j JOIN l400_catalog.journal_receivers r ON r.id=$2 AND r.object_id=$1
         LEFT JOIN l400_catalog.journal_receiver_entries e
           ON e.receiver_id=r.id AND j.sequence=e.sequence AND e.transaction_id=j.transaction_id"#,
        &[&source, &receiver],
    )?;
    if entries.len() > MAX_EVENTS as usize {
        return Err(invalid(
            "Recovery timeline exceeds 4096 live journal entries",
        ));
    }
    let mut groups = BTreeMap::<String, Vec<i64>>::new();
    let mut missing = None;
    for row in entries {
        if row.get::<_, Option<bool>>(2) != Some(true) {
            return Err(invalid(
                "Original commit timestamps are unavailable or inconsistent",
            ));
        }
        let at: String = row.get(3);
        if row.get::<_, bool>(1) {
            groups.entry(at).or_default().push(row.get(0));
        } else if missing.as_ref().is_none_or(|prior| &at < prior) {
            missing = Some(at);
        }
    }
    Ok(Timeline { groups, missing })
}

fn included(
    tx: &mut admin::Transaction<'_>,
    source: i64,
    receiver: i64,
    cutoff: &str,
) -> Result<BTreeSet<i64>> {
    let valid: bool = tx
        .query_one(
            r#"SELECT $1::text::timestamptz<=created_at
           AND to_char($1::text::timestamptz AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')=$1
           FROM l400_catalog.journal_receivers WHERE id=$2"#,
            &[&cutoff, &receiver],
        )?
        .get(0);
    if !valid {
        return Err(invalid(
            "ATUTC requires a valid UTC instant at or before capture",
        ));
    }
    let times = timeline(tx, source, receiver)?;
    if times.missing.as_deref().is_some_and(|time| time <= cutoff) {
        return Err(invalid("Receiver omits a commit required by ATUTC"));
    }
    Ok(times
        .groups
        .into_iter()
        .take_while(|(at, _)| at.as_str() <= cutoff)
        .flat_map(|(_, entries)| entries)
        .collect())
}

pub(super) fn points(
    tx: &mut admin::Transaction<'_>,
    file: &FileDefinition,
    receiver: &str,
    id: i64,
    from: i64,
    max: i64,
) -> Result<Vec<ResultTable>> {
    let count = seal(tx, file, id, receiver)?;
    let times = timeline(tx, file.id, id)?;
    if times.groups.values().map(Vec::len).sum::<usize>() != count as usize {
        return Err(invalid("Incomplete commit timeline for this receiver"));
    }
    let mut rows = vec![];
    let mut total = 0;
    let mut next = None;
    for (index, (at, entries)) in times.groups.into_iter().enumerate() {
        if times.missing.as_ref().is_some_and(|missing| &at >= missing) {
            break;
        }
        let position = index as i64 + 1;
        total += entries.len();
        if position < from {
            continue;
        }
        if rows.len() == max as usize {
            next = Some(position.to_string());
            break;
        }
        rows.push(vec![
            Some(position.to_string()),
            Some(at),
            Some(entries.len().to_string()),
            Some(total.to_string()),
        ]);
    }
    Ok(vec![
        ResultTable {
            columns: ["ID", "ATUTC", "ENTRIES", "CUMULATIVE"]
                .map(str::to_owned)
                .to_vec(),
            rows,
        },
        ResultTable {
            columns: ["RCVID", "RCV", "NEXT_FROMID"].map(str::to_owned).to_vec(),
            rows: vec![vec![Some(id.to_string()), Some(receiver.to_owned()), next]],
        },
    ])
}

#[derive(Default)]
struct Projection {
    rows: BTreeMap<(String, i64), Option<String>>,
    members: BTreeMap<String, i64>,
    entries: usize,
}

impl Projection {
    fn apply(
        &mut self,
        member: &str,
        rrn: i64,
        op: &str,
        before: &Option<String>,
        after: Option<String>,
    ) -> Result<()> {
        let key = (member.to_owned(), rrn);
        let previous = self.rows.get(&key);
        let matches = match op {
            "INSERT" => previous.is_none() && before.is_none() && after.is_some(),
            "UPDATE" | "DELETE" => {
                previous == Some(before) && before.is_some() && (op == "UPDATE") == after.is_some()
            }
            _ => false,
        };
        if !matches || name(member)? != member || rrn <= 0 {
            return Err(invalid("Discontinuous journal before and after images"));
        }
        let next = rrn
            .checked_add(1)
            .ok_or_else(|| invalid("Record number exhausted"))?;
        self.members
            .entry(member.into())
            .and_modify(|n| *n = (*n).max(next))
            .or_insert(next);
        self.rows.insert(key, after);
        self.entries += 1;
        Ok(())
    }
}

fn replay(
    tx: &mut admin::Transaction<'_>,
    file: &FileDefinition,
    req: &Request,
    count: i64,
) -> Result<Projection> {
    let selected = req
        .cutoff
        .as_deref()
        .map(|cutoff| included(tx, file.id, req.id, cutoff))
        .transpose()?;
    let rows = tx.query(
        "SELECT e.sequence,e.member,e.rrn,e.operation,e.before_image::text,e.after_image::text
         FROM l400_catalog.journal_receiver_entries e
         JOIN l400_catalog.journal j USING(sequence,object_id,member,rrn,operation,actor,transaction_id,recorded_at)
         WHERE e.receiver_id=$1 AND e.object_id=$2
           AND e.before_image::text IS NOT DISTINCT FROM j.before_image::text
           AND e.after_image::text IS NOT DISTINCT FROM j.after_image::text
           AND (e.before_image IS NULL OR (e.before_image->>'_member'=e.member AND e.before_image->>'_rrn'=e.rrn::text))
           AND (e.after_image IS NULL OR (e.after_image->>'_member'=e.member AND e.after_image->>'_rrn'=e.rrn::text))
         ORDER BY e.sequence", &[&req.id, &file.id],
    )?;
    if rows.len() != count as usize {
        return Err(invalid("Receiver images differ from the source journal"));
    }
    let mut all = Projection::default();
    let mut cut = Projection::default();
    for row in rows {
        let sequence: i64 = row.get(0);
        let (member, rrn, op) = (row.get(1), row.get(2), row.get(3));
        let before: Option<String> = row.get(4);
        let after: Option<String> = row.get(5);
        if selected.as_ref().is_some_and(|ids| ids.contains(&sequence)) {
            cut.apply(member, rrn, op, &before, after.clone())?;
        }
        all.apply(member, rrn, op, &before, after)?;
    }
    match selected {
        None => Ok(all),
        Some(ids) if ids.len() == cut.entries => Ok(cut),
        Some(_) => Err(invalid("Incomplete commit-time projection")),
    }
}

pub(super) fn recover(
    job: &Job,
    tx: &mut admin::Transaction<'_>,
    file: &FileDefinition,
    req: Request,
) -> Result<Vec<ResultTable>> {
    tx.batch_execute("SET LOCAL DateStyle='ISO, YMD'; SET LOCAL TimeZone='UTC'")?;
    tx.query_opt(
        "SELECT id FROM l400_catalog.journal_receivers WHERE id=$1 AND object_id=$2 FOR SHARE",
        &[&req.id, &file.id],
    )?
    .ok_or_else(|| invalid("Missing journal receiver"))?;
    let count = seal(tx, file, req.id, &req.receiver)?;
    let mut projection = replay(tx, file, &req, count)?;
    projection.members.entry(FIRST_MEMBER.into()).or_insert(1);
    if projection.members.len() > MAX_MEMBERS {
        return Err(invalid("Too many members for journal recovery"));
    }
    let schema = job.sql_schema("QTEMP")?;
    let actor = job.grantee("QTEMP");
    let uid = i64::from(job.uid);
    // Only a fresh, job-owned catalog row. A collision rolls back the entire
    // operation. Do not propagate any grants, list bindings or foreign roles.
    let created = tx.query_one(
        "INSERT INTO l400_catalog.objects
             (scope,library,name,attribute,owner_uid,sql_schema,fields_json,keys_json,
              unique_keys,dds_source,descending_json)
         SELECT $1,'QTEMP',$2,'PF',$3,$4,fields_json,keys_json,unique_keys,dds_source,descending_json
         FROM l400_catalog.objects WHERE id=$5 AND base_id IS NULL RETURNING id,unique_keys",
        &[&job.job_id, &req.target, &uid, &schema, &file.id],
    )?;
    let id: i64 = created.get(0);
    let image = FileImage {
        original: file.id,
        name: req.target.clone(),
        owner: job.uid,
        text: String::new(),
        fields: file.fields.clone(),
        keys: file.keys.clone(),
        unique: created.get(1),
        descending: file.descending.clone(),
        dds: file.dds_source.clone(),
        base: None,
        grants: Vec::new(),
        members: projection.members,
        rows: projection.rows.into_values().flatten().collect(),
    };
    tx.batch_execute(&format!(
        "CREATE SCHEMA IF NOT EXISTS {}; GRANT USAGE ON SCHEMA {} TO {}",
        identifier(&schema),
        identifier(&schema),
        identifier(actor)
    ))?;
    transfer::populate(tx, &image, id, actor)?;
    // Verify the complete round trip, including types, exact numeric scale,
    // NULLs, holes and member ordering. No images leave the service.
    let result = tx.query(
        &format!(
            r#"SELECT to_jsonb(p)::text FROM {} p ORDER BY _member COLLATE "C",_rrn"#,
            table(id)
        ),
        &[],
    )?;
    if result
        .iter()
        .map(|row| row.get::<_, &str>(0))
        .ne(image.rows.iter().map(String::as_str))
    {
        return Err(invalid("Recovered record conversion was not lossless"));
    }
    install_pf_interface(tx, id, &schema, &image.name, &image.fields, actor)?;
    let instant = req.cutoff.as_deref().unwrap_or("*RECEIVER");
    if tx.execute(
        "INSERT INTO l400_catalog.object_audit
             (object_id,actor_uid,job_id,operation,before_object,after_object)
         SELECT $1,$2,$3,'JRNRECOVER',
                jsonb_build_object('source_id',$4::bigint,'receiver_id',$5::bigint,'cutoff',$6::text),to_jsonb(d)
         FROM l400_catalog.objects d WHERE d.id=$1",
        &[&id, &uid, &job.job_id, &file.id, &req.id, &instant],
    )? != 1 {
        return Err(invalid("Recovery audit missing"));
    }
    Ok(vec![ResultTable {
        columns: [
            "RCVID", "RCV", "TOFILE", "ATUTC", "ENTRIES", "RECORDS", "MEMBERS", "ID",
        ]
        .map(str::to_owned)
        .to_vec(),
        rows: vec![vec![
            Some(req.id.to_string()),
            Some(req.receiver),
            Some(format!("QTEMP/{}", image.name)),
            Some(instant.into()),
            Some(projection.entries.to_string()),
            Some(image.rows.len().to_string()),
            Some(image.members.len().to_string()),
            Some(id.to_string()),
        ]],
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_reviewed_receivers_private_targets_and_explicit_utc() {
        let parse = |source: &str| super::super::parse(&crate::cl::parse_fields(source).unwrap());
        let valid =
            "OP(RECOVER) FILE(QGPL/SRC) RCV(SNAP) RCVID(8) TOFILE(QTEMP/COPY) CONFIRM(*YES)";
        assert!(parse(valid).is_ok());
        assert!(parse(&format!("{valid} ATUTC(2026-05-13T10:12:09.100000Z)")).is_ok());
        for bad in [
            valid.replace("QTEMP/", ""),
            valid.replace("QTEMP", "QGPL"),
            valid.replace("COPY", "SUB/FILE"),
            valid.replace("*YES", "*NO"),
            valid.replace("RCVID(8)", ""),
            valid.replace("RCVID(8)", "RCVID(0)"),
            valid.replace("RCV(SNAP)", ""),
            format!("{valid} FROMID(2)"),
            format!("{valid} ATUTC(2026-05-13T10:12:09.100000)"),
            format!("{valid} ATUTC(2026-05-13T10:12:09.100000-03)"),
            format!("{valid} ATUTC(1)"),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn replay_checks_each_member_and_rrn_and_retains_deleted_holes() {
        let mut projection = Projection::default();
        let value = |v: &str| Some(v.to_owned());
        projection
            .apply("M", 1, "INSERT", &None, value("a"))
            .unwrap();
        projection
            .apply("OTHER", 1, "INSERT", &None, value("b"))
            .unwrap();
        projection
            .apply("M", 1, "UPDATE", &value("a"), value("c"))
            .unwrap();
        for (rrn, op, before, after) in [
            (2, "UPDATE", value("a"), value("b")),
            (1, "DELETE", value("b"), None),
            (1, "UPDATE", value("c"), None),
            (1, "INSERT", None, value("c")),
            (1, "DELETE", value("c"), value("d")),
            (0, "INSERT", None, value("c")),
            (i64::MAX, "INSERT", None, value("c")),
        ] {
            assert!(projection.apply("M", rrn, op, &before, after).is_err());
        }
        projection
            .apply("M", 1, "DELETE", &value("c"), None)
            .unwrap();
        assert!(
            projection
                .apply("M", 1, "INSERT", &None, value("d"))
                .is_err()
        );
        assert_eq!(projection.members["M"], 2);
        assert_eq!(projection.entries, 4);
        assert_eq!(
            projection.rows.into_values().flatten().collect::<Vec<_>>(),
            ["b"]
        );
    }
}
