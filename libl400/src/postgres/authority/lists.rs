//! SQL list mutations use the existing administration connection. The
//! transaction publishes membership, permissions, projections and audit
//! together. Open SQL jobs lose access before a revocation can succeed.
use super::*;
use crate::service::catalog::autl::database::{Edit, Request};

type Tx<'a> = admin::Transaction<'a>;
const CAPACITY: i64 = 32;
const ABSENT: &str = "Database list not found. Check AUTL and DOMAIN.";
const ATTACHED: &str = "Detach each database file before deleting this list";
const STALE: &str = "Database list changed. Refresh with DSPAUTL DOMAIN(*DATABASE).";

fn display(tx: &mut Tx<'_>, name: &str, id: i64, rev: i64) -> Result<CommandOutput> {
    let mut rows = vec![vec![
        Some("AUTL".into()),
        Some(name.into()),
        Some(id.to_string()),
        None,
        Some(rev.to_string()),
    ]];
    for row in tx.query("SELECT profile,uid,authority FROM l400_catalog.list_users WHERE list_id=$1 ORDER BY profile",&[&id])? {
        rows.push(vec![Some("USER".into()),Some(row.get(0)),Some(row.get::<_,i64>(1).to_string()),Some(label(row.get(2)).into()),None]);
    }
    for row in tx.query("SELECT library,name,id FROM l400_catalog.objects o JOIN l400_catalog.list_objects b ON b.object_id=o.id WHERE b.list_id=$1 ORDER BY library,name",&[&id])? {
        rows.push(vec![Some("*FILE".into()),Some(format!("{}/{}",row.get::<_,String>(0),row.get::<_,String>(1))),Some(row.get::<_,i64>(2).to_string()),None,None]);
    }
    let table = ResultTable {
        columns: ["TYPE", "NAME", "ID", "AUTHORITY", "REVISION"]
            .map(str::to_string)
            .to_vec(),
        rows,
    };
    Ok(CommandOutput {
        message: table.display(),
        tables: vec![table],
    })
}

#[derive(Default)]
struct Event {
    target: Option<i64>,
    subject: Option<i64>,
    before: Option<i16>,
    after: Option<i16>,
}
impl Event {
    fn record(
        &self,
        tx: &mut Tx<'_>,
        job: &Job,
        req: &Request,
        id: i64,
        revision: i64,
    ) -> Result<()> {
        tx.execute("INSERT INTO l400_catalog.list_audit
            (list_id,name,revision,operation,actor_uid,actor_job,object_id,subject_uid,before_authority,after_authority)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            &[&id,&req.name(),&revision,&req.command(),&i64::from(job.uid),&job.job_id,&self.target,&self.subject,&self.before,&self.after])?;
        Ok(())
    }
}
fn edit_user(
    tx: &mut Tx<'_>,
    id: i64,
    profile: &str,
    uid: Option<u32>,
    level: Option<i16>,
    add: bool,
) -> Result<Event> {
    let existing = tx.query_opt(
        "SELECT uid,authority FROM l400_catalog.list_users WHERE list_id=$1 AND profile=$2",
        &[&id, &profile],
    )?;
    if existing.is_some() == add {
        return Err(invalid("Check existing database list membership"));
    }
    let bound = existing.as_ref().map(|row| row.get::<_, i64>(0));
    if bound.is_some() && uid.is_some() && bound != uid.map(i64::from) {
        return Err(invalid("Profile UID changed. Remove the old entry first."));
    }
    let subject = bound
        .or_else(|| uid.map(i64::from))
        .ok_or_else(|| invalid("Missing user identity"))?;
    if let Some(value) = level {
        if add {
            let count: i64 = tx
                .query_one(
                    "SELECT count(*) FROM l400_catalog.list_users WHERE list_id=$1",
                    &[&id],
                )?
                .get(0);
            if count >= CAPACITY {
                return Err(invalid("Database list is full"));
            }
            tx.execute("INSERT INTO l400_catalog.list_users(list_id,uid,profile,authority) VALUES($1,$2,$3,$4)",&[&id,&subject,&profile,&value])?;
        } else {
            tx.execute(
                "UPDATE l400_catalog.list_users SET authority=$3 WHERE list_id=$1 AND uid=$2",
                &[&id, &subject, &value],
            )?;
        }
    } else {
        tx.execute(
            "DELETE FROM l400_catalog.list_users WHERE list_id=$1 AND uid=$2",
            &[&id, &subject],
        )?;
    }
    Ok(Event {
        target: None,
        subject: Some(subject),
        before: existing.map(|row| row.get(1)),
        after: level,
    })
}

fn edit_file(tx: &mut Tx<'_>, id: i64, file_id: i64, attach: bool) -> Result<Event> {
    if attach {
        let count: i64 = tx
            .query_one(
                "SELECT count(*) FROM l400_catalog.list_objects WHERE list_id=$1",
                &[&id],
            )?
            .get(0);
        if count >= CAPACITY {
            return Err(invalid("Too many files on this authorization list"));
        }
        if tx.execute("INSERT INTO l400_catalog.list_objects(object_id,list_id) VALUES($1,$2) ON CONFLICT DO NOTHING",&[&file_id,&id])?!=1{
            return Err(invalid("Detach the current database list first"))
        }
    } else if tx.execute(
        "DELETE FROM l400_catalog.list_objects WHERE object_id=$1 AND list_id=$2",
        &[&file_id, &id],
    )? != 1
    {
        return Err(invalid("The file does not use this database list"));
    }
    Ok(Event {
        target: Some(file_id),
        ..Default::default()
    })
}

impl Job {
    pub(in crate::postgres) fn authorization_list(&self, req: &Request) -> Result<CommandOutput> {
        self.require_autocommit()?;
        let mut admin = self.admin()?;
        let principals = admin.principals().clone();
        let database_id = admin.database_id();
        let mut tx = admin.transaction()?;
        tx.batch_execute("SET LOCAL lock_timeout='2s'; SET LOCAL statement_timeout='15s'")?;
        let name = req.name();
        if matches!(req.edit(), Edit::Create) {
            let row = tx
                .query_opt(
                    "INSERT INTO l400_catalog.authorization_lists(name,owner_uid)
                VALUES($1,$2) ON CONFLICT DO NOTHING RETURNING id",
                    &[&name, &i64::from(self.uid)],
                )?
                .ok_or_else(|| invalid("Database list already exists"))?;
            Event::default().record(&mut tx, self, req, row.get(0), 1)?;
            tx.commit()?;
            return Ok(format!("Database list {name} created").into());
        }
        let list=tx.query_opt("SELECT id,revision,owner_uid FROM l400_catalog.authorization_lists WHERE name=$1 FOR UPDATE",&[&name])?.ok_or_else(||invalid(ABSENT))?;
        let id: i64 = list.get(0);
        let rev: i64 = list.get(1);
        if list.get::<_, i64>(2) != i64::from(self.uid) {
            return Err(invalid("Database list owner required"));
        }
        if req.revision().is_some_and(|r| r != rev) {
            return Err(invalid(STALE));
        }
        if matches!(req.edit(), Edit::View) {
            let result = display(&mut tx, name, id, rev)?;
            tx.commit()?;
            return Ok(result);
        }
        let next = rev.checked_add(1).ok_or_else(|| invalid(STALE))?;
        if matches!(req.edit(), Edit::Delete) {
            if tx
                .query_opt(
                    "SELECT 1 FROM l400_catalog.list_objects WHERE list_id=$1 LIMIT 1",
                    &[&id],
                )?
                .is_some()
            {
                return Err(invalid(ATTACHED));
            }
            tx.execute(
                "DELETE FROM l400_catalog.authorization_lists WHERE id=$1",
                &[&id],
            )?;
            Event::default().record(&mut tx, self, req, id, next)?;
            tx.commit()?;
            return Ok(format!("Database list {name} deleted").into());
        }
        let rows = match req.edit() {
            Edit::File { library, file, .. } => {
                let row = tx
                    .query_opt(
                        "SELECT * FROM l400_catalog.objects
                    WHERE scope='' AND library=$1 AND name=$2 AND objtype='*FILE' FOR UPDATE",
                        &[library, file],
                    )?
                    .ok_or_else(|| invalid("Persistent database file required"))?;
                let definition = FileDefinition::from_row(&row)?;
                let groups = principals
                    .get(&self.uid)
                    .ok_or_else(|| invalid("Missing administrator groups"))?;
                require(&mut tx, &definition, self.uid, groups, 3)?;
                vec![row]
            }
            Edit::User { .. } => tx.query(
                "SELECT o.* FROM l400_catalog.objects o
                JOIN l400_catalog.list_objects b ON b.object_id=o.id WHERE b.list_id=$1
                ORDER BY o.id FOR UPDATE OF o",
                &[&id],
            )?,
            _ => return Err(invalid("Unexpected list operation")),
        };
        let previous = rows
            .iter()
            .map(|row| entries(&mut tx, row.get("id")))
            .collect::<Result<Vec<_>>>()?;
        let event = match req.edit() {
            Edit::File { attach, .. } => edit_file(&mut tx, id, rows[0].get("id"), *attach)?,
            Edit::User {
                profile,
                uid,
                level,
                add,
            } => edit_user(&mut tx, id, profile, *uid, *level, *add)?,
            _ => return Err(invalid("Unexpected list edit")),
        };
        for (row, before) in rows.iter().zip(&previous) {
            let after = entries(&mut tx, row.get("id"))?;
            reproject(&mut tx, row, &principals, database_id, before, &after)?;
        }
        tx.execute(
            "UPDATE l400_catalog.authorization_lists SET revision=$1 WHERE id=$2",
            &[&next, &id],
        )?;
        event.record(&mut tx, self, req, id, next)?;
        tx.commit()?;
        Ok(format!("Database list {name} revision {next} saved").into())
    }
}
