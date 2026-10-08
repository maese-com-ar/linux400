//! Object copies publish catalog, data, privileges and audit in one snapshot.
use super::*;

pub(crate) struct CopyTarget<'a> {
    pub library: &'a str,
    pub name: &'a str,
    pub data: bool,
}
impl Job {
    pub(crate) fn copy_file(
        &mut self,
        library: &str,
        file: &str,
        expected_id: i64,
        target: CopyTarget<'_>,
    ) -> Result<()> {
        self.require_autocommit()?;
        let library = name(library)?;
        let file = name(file)?;
        let target_library = name(target.library)?;
        let target_name = name(target.name)?;
        let schema = self.sql_schema(&target_library)?;
        let scope = self.scope(&target_library);
        let grantee = self.grantee(&target_library);
        let mut admin = self.database.admin()?;
        let groups = admin.principals.get(&self.uid).cloned().unwrap_or_default();
        let mut tx = admin
            .client
            .build_transaction()
            .isolation_level(::postgres::IsolationLevel::RepeatableRead)
            .start()?;
        let row = tx
            .query_opt(
                "SELECT * FROM l400_catalog.objects WHERE scope=$1 AND library=$2 AND name=$3",
                &[&self.scope(&library), &library, &file],
            )?
            .ok_or_else(|| invalid("Source file not found"))?;
        let source = FileDefinition::from_row(&row)?;
        if source.id != expected_id {
            return Err(invalid("Source identity changed; refresh the catalog"));
        }
        authority::require(&mut tx, &source, self.uid, &groups, 1)?;
        if let Some(base) = source.base_id {
            let base_row =
                tx.query_one("SELECT * FROM l400_catalog.objects WHERE id=$1", &[&base])?;
            authority::require(
                &mut tx,
                &FileDefinition::from_row(&base_row)?,
                self.uid,
                &groups,
                1,
            )?;
            if target_library != "QTEMP" && !base_row.get::<_, String>("scope").is_empty() {
                return Err(invalid("Permanent LF cannot depend on QTEMP"));
            }
        }
        let id:i64=tx.query_one("INSERT INTO l400_catalog.objects(scope,library,name,attribute,owner_uid,sql_schema,fields_json,keys_json,unique_keys,base_id,text,dds_source,descending_json) SELECT $2,$3,$4,attribute,$5,$6,fields_json,keys_json,unique_keys,base_id,text,dds_source,descending_json FROM l400_catalog.objects WHERE id=$1 RETURNING id", &[&source.id,&scope,&target_library,&target_name,&i64::from(self.uid),&schema])?.get(0);
        tx.batch_execute(&format!(
            "CREATE SCHEMA IF NOT EXISTS {}; GRANT USAGE ON SCHEMA {} TO {}",
            identifier(&schema),
            identifier(&schema),
            identifier(grantee)
        ))?;
        let key_columns = source
            .keys
            .iter()
            .map(|key| identifier(&key.to_ascii_lowercase()))
            .collect::<Vec<_>>()
            .join(",");
        let ordered_keys = key_order(&source.keys, &source.descending, "", false).join(",");
        if let Some(base) = source.base_id {
            tx.batch_execute(&format!("CREATE INDEX lf_{id} ON {}(_member,{ordered_keys},_rrn);
                CREATE VIEW {}.{} WITH(security_invoker=true) AS SELECT _rrn AS rrn,{} FROM {} WHERE _member='PF_MEMBER'; GRANT SELECT ON {}.{} TO {}",table(base),identifier(&schema),identifier(&target_name.to_ascii_lowercase()),source.fields.iter().map(|field|identifier(&field.name.to_ascii_lowercase())).collect::<Vec<_>>().join(","),table(base),identifier(&schema),identifier(&target_name.to_ascii_lowercase()),identifier(grantee)))?;
        } else {
            let unique: bool = row.get("unique_keys");
            let unique_clause = if unique {
                format!(",UNIQUE(_member,{key_columns})")
            } else {
                String::new()
            };
            let physical = table(id);
            // Recreate this PF's keys, not the source's LF access paths.
            tx.batch_execute(&format!("CREATE TABLE {physical} (LIKE {} INCLUDING DEFAULTS INCLUDING CONSTRAINTS INCLUDING STORAGE INCLUDING COMPRESSION, PRIMARY KEY(_member,_rrn){unique_clause})",table(source.id)))?;
            if !source.keys.is_empty() && (!unique || !source.descending.is_empty()) {
                tx.batch_execute(&format!(
                    "CREATE INDEX pf_key_{id} ON {physical}(_member,{ordered_keys},_rrn)"
                ))?;
            }
            tx.execute("INSERT INTO l400_catalog.members(object_id,name,next_rrn) SELECT $2,name,CASE WHEN $3 THEN next_rrn ELSE 1 END FROM l400_catalog.members WHERE object_id=$1", &[&source.id,&id,&target.data])?;
            if target.data {
                // RRN is preserved before the target assignment trigger exists.
                tx.batch_execute(&format!(
                    "INSERT INTO {physical} SELECT * FROM {}",
                    table(source.id)
                ))?;
                tx.execute(&format!("INSERT INTO l400_catalog.journal(object_id,member,rrn,operation,actor,after_image) SELECT $1,_member,_rrn,'INSERT',$2,to_jsonb(p) FROM {physical} p"), &[&id,&self.role])?;
            }
            install_pf_interface(&mut tx, id, &schema, &target_name, &source.fields, grantee)?;
        }
        tx.execute("INSERT INTO l400_catalog.object_audit(object_id,actor_uid,job_id,operation,before_object,after_object) SELECT $1,$2,$3,'CPYOBJ',to_jsonb(s),to_jsonb(d) FROM l400_catalog.objects s CROSS JOIN l400_catalog.objects d WHERE s.id=$4 AND d.id=$1", &[&id,&i64::from(self.uid),&self.job_id,&source.id])?;
        tx.commit()?;
        Ok(())
    }
}
