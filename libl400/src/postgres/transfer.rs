//! Typed SQL saves. Source rows, grants and member counters come from one
//! repeatable-read snapshot. A restore builds entirely new tables and views
//! in one transaction. Old IDs never name the restored generation.
use super::*;
use crate::data::transfer::{
    FileImage, FileSet, Grant, MAX_DATA, MAX_FILES, MAX_GRANTS, MAX_MEMBERS, MAX_ROWS,
    PrepareRestore, RestoreTransaction,
};

fn settings(tx: &mut admin::Transaction<'_>) -> Result<()> {
    tx.batch_execute(
        "SET LOCAL search_path=pg_catalog; SET LOCAL DateStyle='ISO, YMD';
                      SET LOCAL lock_timeout='2s'; SET LOCAL statement_timeout='15s'",
    )
}

fn read_image(
    tx: &mut admin::Transaction<'_>,
    row: Row,
    remaining_rows: &mut usize,
    remaining_bytes: &mut usize,
) -> Result<FileImage> {
    let file = FileDefinition::from_row(&row)?;
    if tx
        .query_opt(
            "SELECT 1 FROM l400_catalog.list_objects WHERE object_id=$1",
            &[&file.id],
        )?
        .is_some()
    {
        return Err(invalid(
            "A file secured by a list requires coordinated database backup",
        ));
    }
    let grants = tx
        .query(
            "SELECT kind, subject_id, subject_name, authority FROM l400_catalog.authorities
         WHERE object_id=$1 ORDER BY kind COLLATE \"C\", subject_id LIMIT $2",
            &[&file.id, &(1 + MAX_GRANTS as i64)],
        )?
        .iter()
        .map(|r| {
            Ok(Grant {
                kind: r.get(0),
                subject: u32::try_from(r.get::<_, i64>(1))
                    .map_err(|_| invalid("Invalid subject"))?,
                label: r.get(2),
                level: r.get(3),
            })
        })
        .collect::<Result<_>>()?;
    let members = tx
        .query(
            "SELECT name,next_rrn FROM l400_catalog.members WHERE object_id=$1 LIMIT $2",
            &[&file.id, &(1 + MAX_MEMBERS as i64)],
        )?
        .iter()
        .map(|r| (r.get(0), r.get(1)))
        .collect();
    let mut rows = vec![];
    if file.base_id.is_none() {
        let table = table(file.id);
        let size = tx.query_one(
            &format!(
                "SELECT count(*),coalesce(sum(octet_length(to_jsonb(p)::text)),0)::bigint
             FROM (SELECT * FROM {table} LIMIT $1) p"
            ),
            &[&(1 + *remaining_rows as i64)],
        )?;
        let count =
            usize::try_from(size.get::<_, i64>(0)).map_err(|_| invalid("Invalid row count"))?;
        let bytes =
            usize::try_from(size.get::<_, i64>(1)).map_err(|_| invalid("Oversized file"))?;
        *remaining_rows = remaining_rows
            .checked_sub(count)
            .ok_or_else(|| invalid("Too many records"))?;
        *remaining_bytes = remaining_bytes
            .checked_sub(bytes)
            .ok_or_else(|| invalid("Too much data"))?;
        rows = tx
            .query(
                &format!(
                    "SELECT to_jsonb(p)::text FROM {table} p ORDER BY _member COLLATE \"C\",_rrn"
                ),
                &[],
            )?
            .iter()
            .map(|r| r.get::<_, String>(0))
            .collect();
        if rows.len() != count || rows.iter().map(String::len).sum::<usize>() != bytes {
            return Err(invalid("Record inventory changed"));
        }
    }
    Ok(FileImage {
        original: file.id,
        name: file.name,
        owner: u32::try_from(file.owner_uid).map_err(|_| invalid("Invalid file owner"))?,
        text: row.get("text"),
        fields: file.fields,
        keys: file.keys,
        unique: row.get("unique_keys"),
        descending: file.descending,
        dds: file.dds_source,
        base: file.base_id,
        grants,
        members,
        rows,
    })
}

pub(super) fn populate(
    tx: &mut admin::Transaction<'_>,
    file: &FileImage,
    id: i64,
    actor: &str,
) -> Result<()> {
    create_pf_storage(
        tx,
        id,
        &file.fields,
        &file.keys,
        &file.descending,
        file.unique,
    )?;
    for (member, next) in &file.members {
        tx.execute(
            "INSERT INTO l400_catalog.members(object_id,name,next_rrn) VALUES ($1,$2,$3)",
            &[&id, member, next],
        )?;
    }
    let physical = table(id);
    // Restore member/RRN before installing the assignment trigger. Never
    // interpolate a saved value. Require an exact re-read after conversion.
    for rows in file.rows.chunks(256) {
        let count = tx.execute(
            &format!(
            "INSERT INTO {physical} SELECT (jsonb_populate_record(NULL::{physical}, input::jsonb)).*
             FROM unnest($1::text[]) AS r(input)"
        ),
            &[&rows],
        )?;
        if count != rows.len() as u64 {
            return Err(invalid("Incomplete record restore"));
        }
    }
    let count = tx.execute(
        &format!(
            "INSERT INTO l400_catalog.journal(object_id,member,rrn,operation,actor,after_image)
         SELECT $1,_member,_rrn,'INSERT',$2,to_jsonb(p) FROM {physical} p
         ORDER BY _member COLLATE \"C\",_rrn"
        ),
        &[&id, &actor],
    )?;
    if count != file.rows.len() as u64 {
        return Err(invalid("Incomplete restored journal"));
    }
    Ok(())
}

impl Job {
    pub(super) fn save_library(&self, library: &str) -> Result<Option<FileSet>> {
        self.save_selection(library, None)
    }

    pub(super) fn save_files(&self, library: &str, selected: Option<&str>) -> Result<FileSet> {
        self.save_selection(library, selected)?
            .ok_or_else(|| invalid("Expected a nonempty file selection"))
    }

    fn save_selection(&self, library: &str, selected: Option<&str>) -> Result<Option<FileSet>> {
        self.require_autocommit()?;
        self.sql_schema(library)?;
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
        settings(&mut tx)?;
        let rows = tx.query(
            "SELECT * FROM l400_catalog.objects WHERE scope='' AND library=$1
             AND ($2::text IS NULL OR name=$2) ORDER BY base_id IS NOT NULL,id LIMIT $3",
            &[&library, &selected, &(1 + MAX_FILES as i64)],
        )?;
        if rows.is_empty() {
            tx.rollback()?;
            return Ok(None);
        }
        if rows.len() > MAX_FILES {
            return Err(invalid("Expected a bounded nonempty selection"));
        }
        let mut files = vec![];
        let (mut count, mut bytes) = (MAX_ROWS, MAX_DATA);
        for row in rows {
            let file = FileDefinition::from_row(&row)?;
            authority::require(&mut tx, &file, self.uid, &groups, 3)?;
            self.verify_file_in(
                &mut tx,
                &groups,
                library.to_owned(),
                file.name,
                Some(&file.id.to_string()),
            )?;
            files.push(read_image(&mut tx, row, &mut count, &mut bytes)?);
        }
        let result = FileSet {
            library: library.to_owned(),
            selected: selected.map(String::from),
            files,
        };
        result.validate()?;
        tx.rollback()?;
        Ok(Some(result))
    }

    pub(super) fn restore_files(
        &self,
        snapshot: &FileSet,
        check: &dyn Fn() -> std::io::Result<()>,
        prepare: Option<&PrepareRestore<'_>>,
    ) -> Result<()> {
        self.require_autocommit()?;
        if prepare.is_some() && snapshot.selected.is_some() {
            return Err(invalid("Complete library required for coordinated restore"));
        }
        if prepare.is_some() && snapshot.files.is_empty() {
            let library = &snapshot.library;
            if crate::data::name(library)? != *library
                || matches!(library.as_str(), "QSYS" | "QTEMP" | "QUSRSYS")
            {
                return Err(invalid("Invalid data library"));
            }
        } else {
            snapshot.validate()?;
        }
        let lib = &snapshot.library;
        let schema = self.sql_schema(lib)?;
        let mut admin = self.admin()?;
        let principals = admin.principals().clone();
        let database_id = admin.database_id();
        let groups = principals
            .get(&self.uid)
            .ok_or_else(|| invalid("Missing principal"))?;
        let mut tx = admin
            .build_transaction()
            .isolation_level(::postgres::IsolationLevel::Serializable)
            .start()?;
        settings(&mut tx)?;
        // A renamed original is still a live object. This is recovery, not a
        // copy operation. Do not merge a library into an incomplete generation.
        let originals: Vec<i64> = snapshot.files.iter().map(|f| f.original).collect();
        if tx
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM l400_catalog.objects WHERE id = ANY($1) OR
                (scope='' AND library=$2 AND ($3::text IS NULL OR name=$3)))",
                &[&originals, lib, &snapshot.selected],
            )?
            .get::<_, bool>(0)
        {
            return Err(invalid("Restore target or original still exists"));
        }
        tx.batch_execute(&format!(
            "CREATE SCHEMA IF NOT EXISTS {}; GRANT USAGE ON SCHEMA {} TO {}",
            identifier(&schema),
            identifier(&schema),
            identifier(&self.principal)
        ))?;
        let mut restored = BTreeMap::new();
        let (mut count, mut bytes) = (MAX_ROWS, MAX_DATA);
        for file in &snapshot.files {
            check()?;
            let base: Option<&FileDefinition> = file
                .base
                .map(|id| {
                    restored
                        .get(&id)
                        .ok_or_else(|| invalid("Missing restored PF"))
                })
                .transpose()?;
            let base_id = base.map(|pf| pf.id);
            let kind = if base.is_some() { "LF" } else { "PF" };
            let row = tx.query_one(
                "INSERT INTO l400_catalog.objects(
                    library,name,attribute,owner_uid,sql_schema,fields_json,keys_json,unique_keys,
                    base_id,text,dds_source,descending_json)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING *",
                &[
                    lib,
                    &file.name,
                    &kind,
                    &i64::from(file.owner),
                    &schema,
                    &serde_json::to_string(&file.fields)?,
                    &serde_json::to_string(&file.keys)?,
                    &file.unique,
                    &base_id,
                    &file.text,
                    &file.dds,
                    &serde_json::to_string(&file.descending)?,
                ],
            )?;
            let definition = FileDefinition::from_row(&row)?;
            let id = definition.id;
            if originals.contains(&id) {
                return Err(invalid("Cannot reuse original file identities"));
            }
            if let Some(base) = base {
                install_lf_interface(
                    &mut tx,
                    id,
                    base,
                    &schema,
                    &file.name,
                    &file.keys,
                    &file.descending,
                )?;
            } else {
                populate(&mut tx, file, id, &self.role)?;
                install_pf_interface(
                    &mut tx,
                    id,
                    &schema,
                    &file.name,
                    &file.fields,
                    &self.principal,
                )?;
            }
            for grant in &file.grants {
                tx.execute(
                    "INSERT INTO l400_catalog.authorities(object_id,kind,subject_id,subject_name,authority)
                     VALUES ($1,$2,$3,$4,$5)",
                    &[&id,&grant.kind,&i64::from(grant.subject),&grant.label,&grant.level])?;
                tx.execute(
                    "INSERT INTO l400_catalog.authority_audit
                      (object_id,library,name,actor_uid,job_id,kind,subject_id,after_authority)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
                    &[
                        &id,
                        lib,
                        &file.name,
                        &i64::from(self.uid),
                        &self.job_id,
                        &grant.kind,
                        &i64::from(grant.subject),
                        &grant.level,
                    ],
                )?;
            }
            authority::require(&mut tx, &definition, self.uid, groups, 3)?;
            authority::project_restored(&mut tx, &row, &principals, database_id)?;
            self.verify_file_in(
                &mut tx,
                groups,
                lib.clone(),
                file.name.clone(),
                Some(&id.to_string()),
            )?;
            let mut reproduced = read_image(&mut tx, row, &mut count, &mut bytes)?;
            if reproduced.base != base_id {
                return Err(invalid("LF did not bind to the expected PF"));
            }
            reproduced.original = file.original;
            reproduced.base = file.base;
            if &reproduced != file {
                return Err(invalid("Restored file differs from the saved image"));
            }
            let operation = if snapshot.selected.is_some() {
                "RSTOBJ"
            } else {
                "RSTLIB"
            };
            tx.execute(
                "INSERT INTO l400_catalog.object_audit(object_id,actor_uid,job_id,operation,before_object,after_object)
                 SELECT id,$2,$3,$4,jsonb_build_object('id',$5::bigint,'library',library,'name',name),to_jsonb(o)
                 FROM l400_catalog.objects o WHERE id=$1",
                &[&id,&i64::from(self.uid),&self.job_id,&operation,&file.original])?;
            restored.insert(file.original, definition);
        }
        check()?;
        if let Some(prepare) = prepare {
            tx.batch_execute("SET LOCAL synchronous_commit = on")?;
            let row = tx.query_one(
                "SELECT system_identifier,pg_current_xact_id()::text FROM pg_control_system()",
                &[],
            )?;
            let transaction = RestoreTransaction {
                cluster: row.get(0),
                database: database_id,
                xid: row
                    .get::<_, String>(1)
                    .parse()
                    .map_err(|_| invalid("Invalid XID"))?,
            };
            prepare(&transaction)?;
        }
        tx.commit()
    }
}

impl Database {
    pub(super) fn library_restore_committed(&self, stamp: &RestoreTransaction) -> Result<bool> {
        let mut admin = self.admin_for(None, None)?;
        if admin.database_id() != stamp.database {
            return Err(invalid("Library recovery database differs"));
        }
        let mut tx = admin.transaction()?;
        settings(&mut tx)?;
        let row = tx.query_one(
            "SELECT system_identifier,pg_xact_status($1::text::xid8) FROM pg_control_system()",
            &[&stamp.xid.to_string()],
        )?;
        if row.get::<_, i64>(0) != stamp.cluster {
            return Err(invalid("Library recovery cluster differs"));
        }
        let result = match row.get::<_, Option<String>>(1).as_deref() {
            Some("committed") => true,
            Some("aborted") => false,
            _ => return Err(invalid("Unresolved library recovery transaction")),
        };
        tx.rollback()?;
        Ok(result)
    }
}
