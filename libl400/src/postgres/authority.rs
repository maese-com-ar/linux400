//! File authorities and their effective PostgreSQL role privileges. PostgreSQL
//! PUBLIC is never used: explicit exclusions must override public/group access.
mod lists;
use super::admin::Sql as GenericClient;
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Entry {
    kind: String,
    id: i64,
    label: String,
    level: i16,
}

fn label(level: i16) -> &'static str {
    match level {
        0 => "*EXCLUDE",
        1 => "*USE",
        2 => "*CHANGE",
        _ => "*ALL",
    }
}
fn entries(client: &mut impl GenericClient, id: i64) -> Result<Vec<Entry>> {
    Ok(client.query("SELECT kind,subject_id,subject_name,authority FROM l400_catalog.authorities WHERE object_id=$1
        UNION ALL SELECT 'AUTLE',m.uid,m.profile,m.authority FROM l400_catalog.list_objects b
        JOIN l400_catalog.list_users m ON m.list_id=b.list_id WHERE b.object_id=$1 ORDER BY kind,subject_id", &[&id])?.into_iter().map(|row| Entry {
        kind: row.get(0), id: row.get(1), label: row.get(2), level: row.get(3),
    }).collect())
}
fn effective(owner: i64, uid: u32, groups: &[u32], entries: &[Entry]) -> i16 {
    use crate::auth::L400Authority as A;
    let authority = |level| match level {
        0 => A::Exclude,
        1 => A::Use,
        2 => A::Change,
        _ => A::All,
    };
    let value = crate::auth::effective_authority(
        owner == i64::from(uid),
        entries
            .iter()
            .find(|e| e.kind == "USER" && e.id == i64::from(uid))
            .or_else(|| {
                entries
                    .iter()
                    .find(|e| e.kind == "AUTLE" && e.id == i64::from(uid))
            })
            .map(|e| authority(e.level)),
        entries
            .iter()
            .filter(|e| e.kind == "GROUP" && groups.iter().any(|gid| i64::from(*gid) == e.id))
            .map(|e| authority(e.level)),
        entries
            .iter()
            .find(|e| e.kind == "PUBLIC")
            .map(|e| authority(e.level)),
    );
    match value {
        A::Exclude => 0,
        A::Use => 1,
        A::Change => 2,
        A::All => 3,
    }
}

// A denied grant is a decision, not a failed catalog lookup. Listings may
// skip only a definite denial and must propagate errors from the provider.
pub(super) fn permits(
    client: &mut impl GenericClient,
    file: &FileDefinition,
    uid: u32,
    groups: &[u32],
    required: i16,
) -> Result<bool> {
    Ok(effective(file.owner_uid, uid, groups, &entries(client, file.id)?) >= required)
}

pub(super) fn require(
    client: &mut impl GenericClient,
    file: &FileDefinition,
    uid: u32,
    groups: &[u32],
    required: i16,
) -> Result<()> {
    if !permits(client, file, uid, groups, required)? {
        return Err(denied());
    }
    Ok(())
}

pub(super) fn denied() -> Error {
    // The catalog check completed, but the protected operation was not sent.
    Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
        "42501",
        "Authority insufficient for file",
    ))
}
fn project(client: &mut impl GenericClient, row: &Row, principal: &str, level: i16) -> Result<()> {
    let schema: String = row.get("sql_schema");
    let name: String = row.get("name");
    let view = format!(
        "{}.{}",
        identifier(&schema),
        identifier(&name.to_ascii_lowercase())
    );
    let principal = identifier(principal);
    let physical = table(row.get("id"));
    let is_pf = row.get::<_, Option<i64>>("base_id").is_none();
    client.batch_execute(&format!("REVOKE ALL ON {view} FROM {principal}"))?;
    if is_pf {
        client.batch_execute(&format!("REVOKE ALL ON {physical} FROM {principal}"))?;
    }
    if level > 0 {
        let privileges = if level >= 2 && is_pf {
            "SELECT,INSERT,UPDATE,DELETE"
        } else {
            "SELECT"
        };
        client.batch_execute(&format!(
            "GRANT USAGE ON SCHEMA {} TO {principal}; GRANT {privileges} ON {view} TO {principal}",
            identifier(&schema)
        ))?;
        if is_pf {
            client.batch_execute(&format!("GRANT {privileges} ON {physical} TO {principal}"))?;
        }
    }
    Ok(())
}
fn terminate_principal(
    client: &mut impl GenericClient,
    database_id: i64,
    principal: &str,
) -> Result<()> {
    let prefix = format!("l400_{database_id}_j_");
    let rows = client.query(
        "SELECT pg_terminate_backend(a.pid,5000)
         FROM pg_stat_activity a
         JOIN pg_roles r ON r.oid=a.usesysid
         JOIN pg_auth_members m ON m.member=r.oid
         JOIN pg_roles p ON p.oid=m.roleid
         WHERE a.datid=$1::bigint::oid AND p.rolname=$2 AND starts_with(r.rolname,$3)",
        &[&database_id, &principal, &prefix],
    )?;
    if rows.iter().any(|row| !row.get::<_, bool>(0)) {
        return Err(invalid(
            "Could not close active database access; authority change cancelled",
        ));
    }
    Ok(())
}

/// The restored object did not exist before this transaction. Project all
/// connected principals, including explicit exclusions, before it appears.
pub(super) fn project_restored(
    tx: &mut admin::Transaction<'_>,
    row: &Row,
    principals: &HashMap<u32, Vec<u32>>,
    database_id: i64,
) -> Result<()> {
    let grants = entries(tx, row.get("id"))?;
    for (&uid, groups) in principals {
        let level = effective(row.get("owner_uid"), uid, groups, &grants);
        project(tx, row, &format!("l400_{database_id}_u_{uid}"), level)?;
    }
    Ok(())
}

pub(super) fn project_principal(
    client: &mut admin::Borrow<'_>,
    uid: u32,
    groups: &[u32],
    principal: &str,
    previous_groups: Option<&[u32]>,
    database_id: i64,
) -> Result<()> {
    let mut transaction = client.transaction()?;
    let bound = transaction.query(
        "SELECT DISTINCT profile FROM l400_catalog.list_users WHERE uid=$1",
        &[&i64::from(uid)],
    )?;
    if !bound.is_empty() {
        let account = crate::identity::user_name(uid)?
            .ok_or_else(|| invalid("Unknown database list UID"))?
            .to_ascii_uppercase();
        if bound.iter().any(|row| row.get::<_, String>(0) != account) {
            return Err(invalid("Database list profile changed for UID"));
        }
    }
    for row in transaction.query("SELECT * FROM l400_catalog.objects WHERE scope=''", &[])? {
        let level = effective(
            row.get("owner_uid"),
            uid,
            groups,
            &entries(&mut transaction, row.get("id"))?,
        );
        if let Some(previous) = previous_groups {
            let old = effective(
                row.get("owner_uid"),
                uid,
                previous,
                &entries(&mut transaction, row.get("id"))?,
            );
            if level < old {
                terminate_principal(&mut transaction, database_id, principal)?;
            }
        }
        project(&mut transaction, &row, principal, level)?;
    }
    transaction.commit()?;
    Ok(())
}

fn reproject(
    transaction: &mut admin::Transaction<'_>,
    row: &Row,
    principals: &HashMap<u32, Vec<u32>>,
    database_id: i64,
    before: &[Entry],
    after: &[Entry],
) -> Result<()> {
    let owner: i64 = row.get("owner_uid");
    for (&uid, groups) in principals {
        let old = effective(owner, uid, groups, before);
        let new = effective(owner, uid, groups, after);
        let principal = format!("l400_{database_id}_u_{uid}");
        if new < old {
            // Close open cursors and pending writes before publishing the change.
            terminate_principal(transaction, database_id, &principal)?;
        }
        if new != old {
            project(transaction, row, &principal, new)?;
        }
    }
    Ok(())
}

impl Job {
    pub(super) fn check_authority(&self, file: &FileDefinition, required: i16) -> Result<()> {
        self.check_file(file)?;
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        require(&mut admin, file, self.uid, &groups, required)
    }
    pub(super) fn display_authorities(&self, file: &FileDefinition) -> Result<ResultTable> {
        self.check_authority(file, 1)?;
        let mut rows = vec![vec![
            Some("OWNER".into()),
            Some(file.owner_uid.to_string()),
            Some("*OWNER".into()),
            Some("*ALL".into()),
        ]];
        let mut admin = self.admin()?;
        if let Some(list)=admin.query_opt("SELECT a.id,a.name FROM l400_catalog.authorization_lists a JOIN l400_catalog.list_objects b ON a.id=b.list_id WHERE b.object_id=$1",&[&file.id])?{
            rows.push(vec![Some("AUTL".into()),Some(list.get::<_,i64>(0).to_string()),Some(list.get(1)),None]);
        }
        for entry in entries(&mut admin, file.id)? {
            rows.push(vec![
                Some(entry.kind),
                Some(entry.id.to_string()),
                Some(entry.label),
                Some(label(entry.level).into()),
            ]);
        }
        Ok(ResultTable {
            columns: ["TYPE", "ID", "PROFILE", "AUTHORITY"]
                .map(str::to_string)
                .to_vec(),
            rows,
        })
    }
    pub(super) fn check_user_authority(
        &self,
        file: &FileDefinition,
        user: &str,
        required: i16,
    ) -> Result<()> {
        self.check_authority(file, 1)?;
        if required == 0 {
            return Err(invalid("CHKOBJAUT requires a positive authority"));
        }
        let (uid, _) =
            crate::identity::named_account(user)?.ok_or_else(|| invalid("Unknown user profile"))?;
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&uid)
            .cloned()
            .map(Ok)
            .unwrap_or_else(|| crate::identity::account_group_ids(uid))?;
        require(&mut admin, file, uid, &groups, required)
    }
    pub(super) fn change_authority(
        &self,
        file: &FileDefinition,
        user: Option<&str>,
        group: Option<&str>,
        value: Option<i16>,
    ) -> Result<()> {
        self.require_autocommit()?;
        if file.library == "QTEMP" {
            return Err(invalid("QTEMP authorities are private to the job"));
        }
        let (kind, id, subject_name) = match (user, group) {
            (Some("*PUBLIC"), None) => ("PUBLIC", 0, "*PUBLIC".to_string()),
            (Some(user), None) => {
                let (uid, _) = crate::identity::named_account(user)?
                    .ok_or_else(|| invalid("Unknown user profile"))?;
                if i64::from(uid) == file.owner_uid {
                    return Err(invalid(
                        "Owner authority cannot be changed by GRTOBJAUT or RVKOBJAUT",
                    ));
                }
                (
                    "USER",
                    i64::from(uid),
                    crate::identity::user_name(uid)?
                        .ok_or_else(|| invalid("Account disappeared"))?
                        .to_uppercase(),
                )
            }
            (None, Some(group)) => (
                "GROUP",
                i64::from(
                    crate::identity::group_selector(group, value.is_none())?
                        .ok_or_else(|| invalid("Unknown group profile"))?,
                ),
                group.to_uppercase(),
            ),
            _ => return Err(invalid("Specify exactly one USER or GROUP")),
        };
        let mut admin = self.admin()?;
        let principals = admin.principals().clone();
        let database_id = admin.database_id();
        let groups = principals.get(&self.uid).cloned().unwrap_or_default();
        let mut transaction = admin.transaction()?;
        require(&mut transaction, file, self.uid, &groups, 3)?;
        let row = transaction.query_one(
            "SELECT * FROM l400_catalog.objects WHERE id=$1 AND scope=''",
            &[&file.id],
        )?;
        let before = entries(&mut transaction, file.id)?;
        let previous = before
            .iter()
            .find(|e| e.kind == kind && e.id == id)
            .map(|e| e.level);
        if let Some(value) = value {
            transaction.execute("INSERT INTO l400_catalog.authorities(object_id,kind,subject_id,subject_name,authority) VALUES($1,$2,$3,$4,$5) ON CONFLICT(object_id,kind,subject_id) DO UPDATE SET subject_name=EXCLUDED.subject_name,authority=EXCLUDED.authority", &[&file.id,&kind,&id,&subject_name,&value])?;
        } else {
            transaction.execute("DELETE FROM l400_catalog.authorities WHERE object_id=$1 AND kind=$2 AND subject_id=$3", &[&file.id,&kind,&id])?;
        }
        let after = entries(&mut transaction, file.id)?;
        reproject(
            &mut transaction,
            &row,
            &principals,
            database_id,
            &before,
            &after,
        )?;
        transaction.execute("INSERT INTO l400_catalog.authority_audit(object_id,library,name,actor_uid,job_id,kind,subject_id,before_authority,after_authority) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9)", &[&file.id,&file.library,&file.name,&i64::from(self.uid),&self.job_id,&kind,&id,&previous,&value])?;
        transaction.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(kind: &str, id: i64, level: i16) -> Entry {
        Entry {
            kind: kind.into(),
            id,
            level,
            label: String::new(),
        }
    }
    #[test]
    fn explicit_authority_precedes_groups_and_public() {
        let entries = [
            entry("PUBLIC", 0, 3),
            entry("GROUP", 7, 2),
            entry("USER", 10, 0),
        ];
        assert_eq!(effective(99, 10, &[7], &entries), 0);
        assert_eq!(effective(99, 11, &[7], &entries), 2);
        assert_eq!(effective(99, 12, &[], &entries), 3);
        assert_eq!(effective(99, 99, &[7], &entries), 3);
        assert_eq!(effective(99, 12, &[], &[]), 0);
    }
    #[test]
    fn private_grants_precede_database_lists_which_precede_groups() {
        let entries = [
            entry("PUBLIC", 0, 3),
            entry("GROUP", 7, 2),
            entry("AUTLE", 10, 0),
            entry("AUTLE", 11, 2),
            entry("AUTLE", 12, 1),
            entry("USER", 11, 0),
        ];
        assert_eq!(effective(99, 10, &[7], &entries), 0);
        assert_eq!(effective(99, 11, &[7], &entries), 0);
        assert_eq!(effective(99, 12, &[7], &entries), 1);
        assert_eq!(effective(10, 10, &[7], &entries), 3);
    }
    #[test]
    fn groups_accumulate_independent_of_order() {
        let entries = [
            entry("PUBLIC", 0, 3),
            entry("GROUP", 7, 0),
            entry("GROUP", 8, 1),
        ];
        assert_eq!(effective(99, 10, &[7, 8], &entries), 1);
        assert_eq!(effective(99, 10, &[8, 7], &entries), 1);
        assert_eq!(effective(99, 10, &[7], &entries), 0);
        let mut reversed = entries.to_vec();
        reversed.reverse();
        assert_eq!(effective(99, 10, &[8, 7], &reversed), 1);
    }
}
