//! Logical consistency checks; no repair or persistent writes.
use super::*;
use crate::service::integrity::{Report, ensure};

impl Job {
    pub(crate) fn check_integrity(
        &mut self,
        library: &str,
        file: &str,
        expected: Option<&str>,
    ) -> Result<Report> {
        self.require_autocommit()?;
        let library = name(library)?;
        let file = name(file)?;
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
        let report = self.verify_file_in(&mut tx, &groups, library, file, expected)?;
        tx.rollback()?;
        Ok(report)
    }

    pub(super) fn verify_file_in(
        &self,
        tx: &mut admin::Transaction<'_>,
        groups: &[u32],
        library: String,
        file: String,
        expected: Option<&str>,
    ) -> Result<Report> {
        tx.batch_execute("SET LOCAL search_path=pg_catalog; SET LOCAL DateStyle='ISO, YMD'")?;
        let row = tx
            .query_opt(
                "SELECT * FROM l400_catalog.objects WHERE scope=$1 AND library=$2 AND name=$3",
                &[&self.scope(&library), &library, &file],
            )?
            .ok_or_else(|| invalid("Object not found"))?;
        // Authorize before decoding potentially damaged catalog metadata.
        let mut definition = FileDefinition {
            id: row.get("id"),
            library: library.clone(),
            name: file.clone(),
            owner_uid: row.get("owner_uid"),
            fields: vec![],
            keys: vec![],
            descending: vec![],
            base_id: row.get("base_id"),
            dds_source: row.get("dds_source"),
        };
        authority::require(tx, &definition, self.uid, groups, 1)?;
        ensure(
            expected.is_none_or(|id| id == definition.id.to_string()),
            "Object identity changed; refresh the catalog",
        )?;
        definition.fields = serde_json::from_str(row.get("fields_json"))?;
        definition.keys = serde_json::from_str(row.get("keys_json"))?;
        definition.descending = serde_json::from_str(row.get("descending_json"))?;
        let mut report = Report::default();
        let is_pf = definition.base_id.is_none();
        let unique: bool = row.get("unique_keys");
        if let Some(source) = &definition.dds_source {
            let dds = crate::dds::parse(source).map_err(|e| invalid(e.to_string()))?;
            ensure(
                dds.base.is_none() == is_pf
                    && dds.keys == definition.keys
                    && dds.descending == definition.descending
                    && (!is_pf || (dds.fields == definition.fields && dds.unique == unique)),
                "DDS source differs from compiled definition",
            )?;
        }
        let schema: String = row.get("sql_schema");
        ensure(
            schema == self.sql_schema(&library)?
                && row.get::<_, String>("attribute") == if is_pf { "PF" } else { "LF" }
                && u32::try_from(definition.owner_uid).is_ok(),
            "Catalog type, schema or owner differs from object contract",
        )?;
        let fields = &definition.fields;
        let keys = &definition.keys;
        let names = fields
            .iter()
            .map(|f| f.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        ensure(
            !fields.is_empty()
                && fields.len() <= 256
                && fields.len() == names.len()
                && !names.contains("RRN"),
            "Invalid field metadata",
        )?;
        for field in fields {
            ensure(name(&field.name)? == field.name, "Invalid field name")?;
            field.kind.sql()?;
        }
        ensure(
            keys.iter().all(|k| names.contains(k.as_str()))
                && keys.iter().collect::<std::collections::BTreeSet<_>>().len() == keys.len()
                && definition.descending.iter().all(|k| keys.contains(k))
                && definition
                    .descending
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == definition.descending.len()
                && (!unique || !keys.is_empty())
                && (is_pf || !keys.is_empty()),
            "Invalid key metadata",
        )?;
        if let Some(base) = definition.base_id {
            let base_row = tx
                .query_opt("SELECT * FROM l400_catalog.objects WHERE id=$1", &[&base])?
                .ok_or_else(|| invalid("Integrity: LF base missing"))?;
            let base_definition = FileDefinition::from_row(&base_row)?;
            authority::require(tx, &base_definition, self.uid, groups, 1)?;
            ensure(
                base_definition.base_id.is_none()
                    && base_definition.fields == *fields
                    && (library == "QTEMP" || base_row.get::<_, String>("scope").is_empty()),
                "LF base or field metadata differs",
            )?;
        }
        report.pass("CATALOG", "Identity, owner, fields, keys and dependency");
        let physical = table(definition.physical_id());
        let view = format!(
            "{}.{}",
            identifier(&schema),
            identifier(&file.to_ascii_lowercase())
        );
        ensure(tx.query_one("SELECT EXISTS(SELECT 1 FROM pg_class WHERE oid=to_regclass($1) AND relkind='r' AND relpersistence='p')", &[&physical])?.get(0), "Physical table missing or wrong relation type")?;
        let columns=tx.query("SELECT attname::text,format_type(atttypid,atttypmod),attnotnull,quote_ident(attname) FROM pg_attribute WHERE attrelid=to_regclass($1) AND attnum>0 AND NOT attisdropped ORDER BY attnum", &[&physical])?;
        let mut expected_columns = vec![
            ("_member".into(), "text".into(), true),
            ("_rrn".into(), "bigint".into(), true),
        ];
        for field in fields {
            expected_columns.push((
                field.name.to_ascii_lowercase(),
                match field.kind {
                    FieldType::Char(n) => format!("character varying({n})"),
                    FieldType::Decimal { precision, scale } => {
                        format!("numeric({precision},{scale})")
                    }
                    FieldType::Int64 => "bigint".into(),
                    FieldType::Date => "date".into(),
                    FieldType::Time => "time(0) without time zone".into(),
                    FieldType::Timestamp => "timestamp(6) without time zone".into(),
                },
                !field.nullable,
            ));
        }
        let actual_columns = columns
            .iter()
            .map(|r| {
                (
                    r.get::<_, String>(0),
                    r.get::<_, String>(1),
                    r.get::<_, bool>(2),
                )
            })
            .collect::<Vec<_>>();
        ensure(
            actual_columns == expected_columns,
            "Physical columns differ from catalog fields",
        )?;
        report.pass("COLUMNS", "Types, precision, scale and nullability");
        let constraints=tx.query("SELECT pg_get_constraintdef(oid) FROM pg_constraint WHERE conrelid=to_regclass($1) AND contype='c' AND convalidated", &[&physical])?.into_iter().map(|r|r.get::<_,String>(0)).collect::<Vec<_>>();
        for (index, field) in fields.iter().enumerate() {
            let quoted: String = columns[index + 2].get(3);
            if let Some(constraint) = field.kind.temporal_constraint(&quoted) {
                ensure(
                    constraints.contains(&constraint),
                    "Temporal range constraint missing or unvalidated",
                )?;
            }
            if matches!(field.kind, FieldType::Decimal { .. }) {
                let quoted: String = columns[index + 2].get(3);
                ensure(
                    constraints.contains(&format!("CHECK (({quoted} <> 'NaN'::numeric))")),
                    "Decimal NaN constraint missing or unvalidated",
                )?;
            }
        }
        ensure(tx.query_one("SELECT EXISTS(SELECT 1 FROM pg_attrdef d JOIN pg_attribute a ON a.attrelid=d.adrelid AND a.attnum=d.adnum WHERE d.adrelid=to_regclass($1) AND a.attname='_member' AND pg_get_expr(d.adbin,d.adrelid)=$2)", &[&physical,&"'PF_MEMBER'::text"])?.get(0),"Default member differs")?;
        report.pass("CONSTRAINTS", "Default member and decimal NaN rejection");
        let index_rows=tx.query("SELECT c.relname::text,i.indisprimary,i.indisunique,i.indisvalid AND i.indisready AND i.indislive AND i.indpred IS NULL AND i.indexprs IS NULL AND am.amname='btree',ARRAY(SELECT a.attname::text FROM unnest(i.indkey::smallint[]) WITH ORDINALITY k(n,pos) JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=k.n ORDER BY k.pos),i.indoption::smallint[] FROM pg_index i JOIN pg_class c ON c.oid=i.indexrelid JOIN pg_am am ON am.oid=c.relam WHERE i.indrelid=to_regclass($1)", &[&physical])?;
        let key_columns = keys
            .iter()
            .map(|k| k.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let mut keyed = vec!["_member".to_string()];
        keyed.extend(key_columns);
        if !unique {
            keyed.push("_rrn".into());
        }
        let primary = vec!["_member".to_string(), "_rrn".to_string()];
        ensure(
            index_rows.iter().any(|r| {
                r.get::<_, bool>(1)
                    && r.get::<_, bool>(2)
                    && r.get::<_, bool>(3)
                    && r.get::<_, Vec<String>>(4) == primary
                    && r.get::<_, Vec<i16>>(5) == vec![0, 0]
            }),
            "RRN primary index missing or invalid",
        )?;
        let mut options = vec![0_i16];
        options.extend(keys.iter().map(|k| {
            if definition.descending.contains(k) {
                3
            } else {
                0
            }
        }));
        if unique && !definition.descending.is_empty() {
            ensure(
                index_rows.iter().any(|r| {
                    r.get::<_, bool>(3)
                        && r.get::<_, bool>(2)
                        && r.get::<_, Vec<String>>(4) == keyed
                        && r.get::<_, Vec<i16>>(5) == vec![0; keyed.len()]
                }),
                "Unique key constraint missing or invalid",
            )?;
            keyed.push("_rrn".into());
        }
        let access_unique = unique && definition.descending.is_empty();
        if !access_unique {
            options.push(0);
        }
        if !keys.is_empty() {
            ensure(
                index_rows.iter().any(|r| {
                    r.get::<_, bool>(3)
                        && r.get::<_, Vec<String>>(4) == keyed
                        && r.get::<_, bool>(2) == access_unique
                        && r.get::<_, Vec<i16>>(5) == options
                        && (is_pf || r.get::<_, String>(0) == format!("lf_{}", definition.id))
                }),
                "Key access path missing or invalid",
            )?;
        }
        report.pass("INDEXES", "RRN and declared key access paths");
        let view_row=tx.query_opt("SELECT reloptions,pg_get_viewdef(oid,false) FROM pg_class WHERE oid=to_regclass($1) AND relkind='v'", &[&view])?.ok_or_else(||invalid("Integrity: SQL view missing or wrong relation type"))?;
        let options: Vec<String> = view_row
            .get::<_, Option<Vec<String>>>(0)
            .unwrap_or_default();
        ensure(
            options.contains(&"security_invoker=true".into())
                && (!is_pf || options.contains(&"check_option=local".into())),
            "SQL view security options differ",
        )?;
        let mut selected = vec!["_rrn AS rrn".to_string()];
        selected.extend(columns.iter().skip(2).map(|r| r.get::<_, String>(3)));
        let expected_view = format!(
            "SELECT {} FROM {physical} WHERE (_member = 'PF_MEMBER'::text);",
            selected.join(", ")
        );
        let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure(
            normalize(&view_row.get::<_, String>(1)) == expected_view,
            "SQL view definition differs from file contract",
        )?;
        report.pass("VIEW", "Projection, first member and invoker security");
        ensure(tx.query_one("SELECT has_table_privilege($1::text,$2::text,'SELECT') AND has_table_privilege($1::text,$3::text,'SELECT') AND has_schema_privilege($1::text,$4::text,'USAGE')", &[&self.role,&physical,&view,&schema])?.get(0),"SQL read privileges differ from authenticated USE authority")?;
        report.pass(
            "AUTHORIZATION",
            "Requesting job can read the table and view",
        );
        let base = definition.physical_id();
        let triggers=tx.query("SELECT tgname::text,tgenabled::text,tgtype,tgargs,tgnargs,tgqual IS NULL,tgfoid::regproc::text FROM pg_trigger WHERE tgrelid=to_regclass($1) AND NOT tgisinternal", &[&physical])?;
        ensure(triggers.len() == 2, "Unexpected or missing record triggers")?;
        for (trigger, mask) in [("assign_rrn", 23_i16), ("capture_record", 29_i16)] {
            ensure(
                triggers.iter().any(|r| {
                    r.get::<_, String>(0) == trigger
                        && matches!(r.get::<_, String>(1).as_str(), "O" | "A")
                        && r.get::<_, i16>(2) == mask
                        && r.get::<_, Vec<u8>>(3) == format!("{base}\0").as_bytes()
                        && r.get::<_, i16>(4) == 1
                        && r.get::<_, bool>(5)
                        && r.get::<_, String>(6) == format!("l400_catalog.{trigger}")
                }),
                "Record trigger definition or activation differs",
            )?;
        }
        report.pass("TRIGGERS", "Record identity and journal bindings enabled");
        let member_rows = tx.query(
            "SELECT name,next_rrn FROM l400_catalog.members WHERE object_id=$1",
            &[&base],
        )?;
        ensure(
            member_rows
                .iter()
                .any(|r| r.get::<_, String>(0) == FIRST_MEMBER)
                && member_rows
                    .iter()
                    .all(|r| name(&r.get::<_, String>(0)).is_ok() && r.get::<_, i64>(1) > 0),
            "Member metadata missing or invalid",
        )?;
        ensure(!tx.query_one(&format!("SELECT EXISTS(SELECT 1 FROM {physical} p LEFT JOIN l400_catalog.members m ON m.object_id=$1 AND m.name=p._member WHERE m.name IS NULL OR p._rrn<1 OR p._rrn>=m.next_rrn)"), &[&base])?.get::<_,bool>(0),"Records refer to missing members or invalid RRN counters")?;
        if !is_pf {
            ensure(
                tx.query_one(
                    "SELECT count(*)=0 FROM l400_catalog.members WHERE object_id=$1",
                    &[&definition.id],
                )?
                .get(0),
                "LF has independent member metadata",
            )?;
        }
        report.pass(
            "MEMBERS",
            "Member references and next RRN exceed stored records",
        );
        Ok(report)
    }
}
