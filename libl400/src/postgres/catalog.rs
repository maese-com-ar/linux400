use super::*;
use crate::service::catalog::CatalogRow;

impl Job {
    pub(crate) fn catalog_rows(&self, library: &str, filter: &str) -> Result<Vec<CatalogRow>> {
        crate::object::validate_object_name(library).map_err(|e| invalid(e.to_string()))?;
        let library = library.to_uppercase();
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        let prefix = filter.strip_suffix('*');
        let selection = prefix.unwrap_or(filter);
        let generic = prefix.is_some();
        let rows = admin.query("SELECT o.*,extract(epoch FROM created_at)::bigint::text AS created,extract(epoch FROM changed_at)::bigint::text AS changed,COALESCE((SELECT authority FROM l400_catalog.authorities WHERE object_id=o.id AND kind='PUBLIC'),0)::smallint AS public_authority FROM l400_catalog.objects o WHERE scope=$1 AND library=$2 AND ($3='' OR name=$3 OR ($4 AND starts_with(name,$3))) ORDER BY name LIMIT 1001", &[&self.scope(&library),&library,&selection,&generic])?;
        if rows.len() > 1000 {
            return Err(invalid(
                "Catalog result exceeds 1000 objects; narrow the selection",
            ));
        }
        let mut output = Vec::new();
        for row in rows {
            let file = FileDefinition::from_row(&row)?;
            if !authority::permits(&mut admin, &file, self.uid, &groups, 1)? {
                continue;
            }
            let size: i64 = admin
                .query_one(
                    "SELECT pg_total_relation_size($1::text::regclass)",
                    &[&table(file.physical_id())],
                )?
                .get(0);
            let public = match row.get::<_, i16>("public_authority") {
                0 => "*EXCLUDE",
                1 => "*USE",
                2 => "*CHANGE",
                _ => "*ALL",
            };
            let uid = u32::try_from(file.owner_uid).map_err(|_| invalid("Invalid owner UID"))?;
            let owner = crate::identity::user_name(uid)?
                .map(|s| s.to_uppercase())
                .unwrap_or_else(|| format!("UID{uid}"));
            output.push(vec![
                Some(library.clone()),
                Some(file.name),
                Some("*FILE".into()),
                Some(row.get("attribute")),
                Some(row.get("text")),
                Some(owner),
                Some(public.into()),
                Some(size.to_string()),
                row.get("created"),
                row.get("changed"),
                Some("postgresql".into()),
                Some(file.id.to_string()),
            ]);
        }
        Ok(output)
    }

    pub(crate) fn change_catalog(
        &mut self,
        library: &str,
        file: &str,
        expected_id: i64,
        command: &str,
        value: &str,
    ) -> Result<()> {
        self.require_autocommit()?;
        let library = name(library)?;
        let file = name(file)?;
        let new_name = if command == "RNMOBJ" {
            let new_name = name(value)?;
            let path =
                crate::object::resolve_library_path(&crate::object::resolve_l400_root(), &library)
                    .map_err(|e| invalid(e.to_string()))?;
            if !crate::object::database_file_target_available(&path.join(&new_name))
                .map_err(|e| invalid(e.to_string()))?
            {
                return Err(invalid("Target name occupied by a filesystem object"));
            }
            Some(new_name)
        } else {
            None
        };
        if command == "CHGOBJD" && (value.chars().count() > 256 || value.contains('\0')) {
            return Err(invalid(
                "Object text is limited to 256 characters without NUL",
            ));
        }
        let mut admin = self.admin()?;
        let groups = admin
            .principals()
            .get(&self.uid)
            .cloned()
            .unwrap_or_default();
        let mut tx = admin.transaction()?;
        let row = tx
            .query_opt(
                "SELECT * FROM l400_catalog.objects WHERE scope=$1 AND library=$2 AND name=$3",
                &[&self.scope(&library), &library, &file],
            )?
            .ok_or_else(|| invalid("Object not found"))?;
        let definition = FileDefinition::from_row(&row)?;
        if definition.id != expected_id {
            return Err(invalid("Object identity changed; refresh the catalog"));
        }
        authority::require(&mut tx, &definition, self.uid, &groups, 3)?;
        let id = definition.id;
        let schema: String = row.get("sql_schema");
        let view = format!(
            "{}.{}",
            identifier(&schema),
            identifier(&file.to_ascii_lowercase())
        );
        let audit_id: i64 = tx.query_one("INSERT INTO l400_catalog.object_audit(object_id,actor_uid,job_id,operation,before_object) SELECT id,$2,$3,$4,to_jsonb(o) FROM l400_catalog.objects o WHERE id=$1 RETURNING sequence", &[&id,&i64::from(self.uid),&self.job_id,&command])?.get(0);
        match command {
            "CHGOBJD" => {
                tx.execute("UPDATE l400_catalog.objects SET text=$2,changed_at=clock_timestamp() WHERE id=$1", &[&id,&value])?;
            }
            "RNMOBJ" => {
                let new_name = new_name.ok_or_else(|| invalid("Missing new name"))?;
                tx.batch_execute(&format!(
                    "ALTER VIEW {view} RENAME TO {}",
                    identifier(&new_name.to_ascii_lowercase())
                ))?;
                tx.execute("UPDATE l400_catalog.objects SET name=$2,changed_at=clock_timestamp() WHERE id=$1", &[&id,&new_name])?;
            }
            "DLTOBJ" => {
                if tx
                    .query_opt(
                        "SELECT id FROM l400_catalog.journal_receivers WHERE object_id=$1 LIMIT 1",
                        &[&id],
                    )?
                    .is_some()
                {
                    return Err(invalid(
                        "File has retained journal receivers; remove reviewed receivers first",
                    ));
                }
                if tx
                    .query_opt(
                        "SELECT id FROM l400_catalog.objects WHERE base_id=$1 LIMIT 1",
                        &[&id],
                    )?
                    .is_some()
                {
                    return Err(invalid(
                        "File has dependent logical files; remove them first",
                    ));
                }
                tx.batch_execute(&format!("DROP VIEW {view}"))?;
                if definition.base_id.is_some() {
                    tx.batch_execute(&format!("DROP INDEX l400_data.lf_{id}"))?;
                } else {
                    tx.batch_execute(&format!("DROP TABLE {}", table(id)))?;
                }
                tx.execute("DELETE FROM l400_catalog.objects WHERE id=$1", &[&id])?;
            }
            _ => return Err(invalid("Unsupported object operation")),
        }
        if command != "DLTOBJ" {
            tx.execute("UPDATE l400_catalog.object_audit SET after_object=(SELECT to_jsonb(o) FROM l400_catalog.objects o WHERE id=$1) WHERE sequence=$2", &[&id,&audit_id])?;
        }
        tx.commit()?;
        Ok(())
    }
}
