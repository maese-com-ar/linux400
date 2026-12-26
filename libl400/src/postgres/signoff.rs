//! Retire only the private SQL catalog of a live interactive job after its
//! authenticated connection has closed. Neither restart nor Drop calls this.
use super::*;

impl Job {
    pub(super) fn retire_private_files(&mut self, id: &str, uid: u32) -> Result<()> {
        if self.job_id != id
            || self.uid != uid
            || self.authority.close_origin().is_none()
            || !self.resource_health.usable()
        {
            return Err(invalid("Invalid or unconfirmed private database job"));
        }
        self.require_autocommit()?;
        self.close()?;

        // The driver stopping does not prove that the server ended its backend.
        // Observe the original job role, independently of the user principal.
        let mut admin = self.database.admin_for(Some(&self.authority), None)?;
        if self.role != format!("l400_{}_j_{id}", admin.database_id()) {
            return Err(invalid("Database job role changed"));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        loop {
            if admin
                .query_opt(
                    "SELECT 1 FROM pg_stat_activity WHERE usesysid::bigint=$1 LIMIT 1",
                    &[&self.role_oid],
                )?
                .is_none()
            {
                break;
            }
            if std::time::Instant::now() >= deadline {
                return Err(invalid("Private SQL role still has an active backend"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let groups = admin.principals().get(&uid).cloned().unwrap_or_default();
        let mut tx = admin.transaction()?;
        tx.batch_execute("SET LOCAL search_path=pg_catalog; SET LOCAL lock_timeout='2s'; SET LOCAL statement_timeout='5s'")?;
        let role = identifier(&self.role);
        tx.batch_execute(&format!("ALTER ROLE {role} NOLOGIN"))?;
        if tx.query_opt(
            "SELECT 1 FROM pg_roles r WHERE oid::bigint=$1 AND rolname=$2
             AND NOT (rolcanlogin OR rolsuper OR rolcreatedb OR rolcreaterole OR rolreplication OR rolbypassrls)
             AND NOT EXISTS(SELECT 1 FROM pg_auth_members WHERE roleid=r.oid)
             AND NOT EXISTS(SELECT 1 FROM pg_stat_activity WHERE usesysid=r.oid)",
            &[&self.role_oid, &self.role],
        )?.is_none() {
            return Err(invalid("Original private SQL role could not be verified"));
        }
        let schema = self.sql_schema("QTEMP")?;
        let rows = tx.query(
            "SELECT id,library,name,owner_uid,sql_schema,base_id,scope
             FROM l400_catalog.objects WHERE scope=$1 OR sql_schema=$2
             ORDER BY base_id IS NULL,id LIMIT 1001 FOR UPDATE",
            &[&id, &schema],
        )?;
        if rows.len() > 1000 {
            return Err(invalid("Private catalog requires offline review"));
        }
        // Check every identity before issuing any DROP. LF access paths can
        // belong to permanent bases. Never drop those bases or their rows.
        for row in &rows {
            let number = row.get::<_, i64>("id");
            if row.get::<_, &str>("scope") != id
                || row.get::<_, &str>("library") != "QTEMP"
                || row.get::<_, &str>("sql_schema") != schema
                || row.get::<_, i64>("owner_uid") != i64::from(uid)
                || number <= 0
            {
                return Err(invalid("Foreign object in private catalog"));
            }
            let file = row.get::<_, String>("name");
            if name(&file)? != file {
                return Err(invalid("Invalid private object name"));
            }
            self.verify_file_in(
                &mut tx,
                &groups,
                "QTEMP".into(),
                file,
                Some(&number.to_string()),
            )?;
        }
        for row in &rows {
            let number = row.get::<_, i64>("id");
            let file = identifier(&row.get::<_, String>("name").to_ascii_lowercase());
            let view = format!("{}.{file}", identifier(&schema));
            tx.execute(
                "INSERT INTO l400_catalog.object_audit(object_id,actor_uid,job_id,operation,before_object)
                 SELECT id,$2,$3,'SIGNOFF',to_jsonb(o) FROM l400_catalog.objects o WHERE id=$1 AND scope=$3",
                &[&number, &i64::from(uid), &id],
            )?;
            tx.batch_execute(&format!("DROP VIEW {view} RESTRICT"))?;
            if row.get::<_, Option<i64>>("base_id").is_some() {
                tx.batch_execute(&format!("DROP INDEX l400_data.lf_{number} RESTRICT"))?;
            } else {
                tx.batch_execute(&format!("DROP TABLE {} RESTRICT", table(number)))?;
            }
            if tx.execute(
                "DELETE FROM l400_catalog.objects WHERE id=$1 AND scope=$2",
                &[&number, &id],
            )? != 1
            {
                return Err(invalid("Private object identity changed"));
            }
        }
        if let Some(row) = tx.query_opt(
            "SELECT nspowner=current_user::regrole AND has_schema_privilege($2::text,oid,'USAGE')
             FROM pg_namespace WHERE nspname=$1",
            &[&schema, &self.role],
        )? {
            if !row.get::<_, bool>(0) {
                return Err(invalid("Unexpected private schema owner or grantee"));
            }
            tx.batch_execute(&format!("DROP SCHEMA {} RESTRICT", identifier(&schema)))?;
        }
        // RESTRICT and the catalog's foreign keys keep unreviewed dependents,
        // journal receivers and shared grants intact on every failure.
        tx.batch_execute(&format!("DROP ROLE {role}"))?;
        tx.commit()
    }
}
