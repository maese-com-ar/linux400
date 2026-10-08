//! File descriptions and dependent access paths from the authorized catalog.
use super::*;

fn result(columns: &[&str], rows: Vec<Vec<Option<String>>>) -> ResultTable {
    ResultTable {
        columns: columns.iter().map(|s| s.to_string()).collect(),
        rows,
    }
}
fn row(values: impl IntoIterator<Item = String>) -> Vec<Option<String>> {
    values.into_iter().map(Some).collect()
}
fn output(tables: Vec<ResultTable>) -> Result<CommandOutput> {
    if tables
        .iter()
        .flat_map(|t| &t.rows)
        .flat_map(|r| r.iter().flatten())
        .map(String::len)
        .sum::<usize>()
        > 512 * 1024
    {
        return Err(invalid("File description exceeds result byte limit"));
    }
    Ok(CommandOutput {
        message: tables
            .iter()
            .map(ResultTable::display)
            .collect::<Vec<_>>()
            .join("\n\n"),
        tables,
    })
}

impl Job {
    pub(super) fn describe_file(
        &mut self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        let requested = fields.get("TYPE").map(String::as_str).unwrap_or("*ALL");
        let types: Vec<&str> = if requested == "*ALL" {
            vec!["*ATR", "*ACCPTH", "*RCDFMT", "*MBR"]
        } else {
            requested.split_whitespace().collect()
        };
        if types.is_empty()
            || types
                .iter()
                .any(|t| !matches!(*t, "*ATR" | "*ACCPTH" | "*RCDFMT" | "*MBRLIST" | "*MBR"))
            || types
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != types.len()
        {
            return Err(invalid(
                "TYPE supports *ALL or distinct *ATR, *ACCPTH, *RCDFMT, *MBRLIST, *MBR values",
            ));
        }
        self.check_file(file)?;
        let (catalog, base, members) = {
            let mut admin = self.database.admin()?;
            let groups = admin.principals.get(&self.uid).cloned().unwrap_or_default();
            let catalog = admin.client.query_one(
                "SELECT * FROM l400_catalog.objects WHERE id=$1",
                &[&file.id],
            )?;
            authority::require(&mut admin.client, file, self.uid, &groups, 1)?;
            let base = if let Some(id) = file.base_id {
                let base = FileDefinition::from_row(
                    &admin
                        .client
                        .query_one("SELECT * FROM l400_catalog.objects WHERE id=$1", &[&id])?,
                )?;
                authority::require(&mut admin.client, &base, self.uid, &groups, 1)?;
                base
            } else {
                file.clone()
            };
            let members = if types.iter().any(|t| matches!(*t, "*MBR" | "*MBRLIST")) {
                let rows = admin.client.query("SELECT name FROM l400_catalog.members WHERE object_id=$1 ORDER BY name LIMIT 1001", &[&file.physical_id()])?;
                if rows.len() > 1000 {
                    return Err(invalid("Member list exceeds 1000 rows"));
                }
                rows.into_iter()
                    .map(|r| r.get::<_, String>(0))
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            (catalog, base, members)
        };
        let dds = file
            .dds_source
            .as_deref()
            .or(base.dds_source.as_deref())
            .map(crate::dds::parse)
            .transpose()
            .map_err(|e| invalid(e.to_string()))?;
        let format = dds.as_ref().map(|d| d.format.clone()).unwrap_or_default();
        let unique: bool = catalog.get("unique_keys");
        let mut tables = Vec::new();
        for kind in types {
            tables.push(match kind {
                "*ATR" => result(&["LIBRARY", "FILE", "ATTRIBUTE", "OBJECT_ID", "OWNER_UID", "TEXT", "FIELDS", "KEYS", "ACCESS", "UNIQUE", "BASE_LIBRARY", "BASE_FILE"], vec![row([
                    file.library.clone(), file.name.clone(), catalog.get("attribute"), file.id.to_string(), file.owner_uid.to_string(), catalog.get("text"), file.fields.len().to_string(), file.keys.len().to_string(),
                    if file.keys.is_empty() { "*ARRIVAL" } else { "*KEYED" }.into(), if unique { "*YES" } else { "*NO" }.into(),
                    if file.base_id.is_some() { base.library.clone() } else { String::new() }, if file.base_id.is_some() { base.name.clone() } else { String::new() },
                ])]),
                "*ACCPTH" => result(&["KEY_SEQUENCE", "FIELD", "ORDER", "NULLS"], file.keys.iter().enumerate().map(|(i,k)| row([
                    (i+1).to_string(), k.clone(), if file.descending.contains(k) { "DESC" } else { "ASC" }.into(), if file.descending.contains(k) { "FIRST" } else { "LAST" }.into(),
                ])).collect()),
                "*RCDFMT" => result(&["FORMAT", "FIELDS", "TEXT"], vec![row([format.clone(), file.fields.len().to_string(), dds.as_ref().and_then(|d| d.text.clone()).unwrap_or_default()])]),
                "*MBRLIST" => result(&["MEMBER", "DEFAULT"], members.iter().map(|m| row([m.clone(), if m == FIRST_MEMBER { "*YES" } else { "*NO" }.into()])).collect()),
                "*MBR" => {
                    // Count on the restricted job connection, so pending writes and
                    // isolation match native/SQL reads. Do not use administrative data.
                    let rows = self.client().query(&format!("SELECT _member,count(*)::text,max(_rrn)::text FROM {} WHERE _member=ANY($1) GROUP BY _member", table(file.physical_id())), &[&members])?;
                    let counts: BTreeMap<String, (String,String)> = rows.into_iter().map(|r| (r.get(0), (r.get(1), r.get(2)))).collect();
                    result(&["MEMBER", "DEFAULT", "RECORDS", "MAX_RRN"], members.iter().map(|m| {
                        let (count, max) = counts.get(m).cloned().unwrap_or(("0".into(),"0".into()));
                        row([m.clone(), if m == FIRST_MEMBER { "*YES" } else { "*NO" }.into(), count, max])
                    }).collect())
                }
                _ => unreachable!(),
            });
        }
        output(tables)
    }

    pub(super) fn database_relations(
        &self,
        file: &FileDefinition,
        fields: &BTreeMap<String, String>,
    ) -> Result<CommandOutput> {
        self.check_file(file)?;
        let member = match fields.get("MBR").map(String::as_str).unwrap_or("*NONE") {
            "*NONE" => None,
            value => {
                let member = name(value)?;
                self.check_member(file, &member)?;
                Some(member)
            }
        };
        if fields.get("RCDFMT").is_some_and(|v| v != "*NONE") {
            return Err(invalid(
                "Shared record-format relations are not implemented; RCDFMT supports *NONE",
            ));
        }
        let mut admin = self.database.admin()?;
        let groups = admin.principals.get(&self.uid).cloned().unwrap_or_default();
        authority::require(&mut admin.client, file, self.uid, &groups, 1)?;
        if let Some(base) = file.base_id {
            let base = FileDefinition::from_row(
                &admin
                    .client
                    .query_one("SELECT * FROM l400_catalog.objects WHERE id=$1", &[&base])?,
            )?;
            authority::require(&mut admin.client, &base, self.uid, &groups, 1)?;
        }
        let rows = admin.client.query("SELECT * FROM l400_catalog.objects WHERE base_id=$1 AND (scope='' OR scope=$2) ORDER BY library,name LIMIT 1001", &[&file.id, &self.job_id])?;
        if rows.len() > 1000 {
            return Err(invalid("Dependency list exceeds 1000 rows"));
        }
        let mut relations = Vec::new();
        for related in rows {
            let dependent = FileDefinition::from_row(&related)?;
            match authority::require(&mut admin.client, &dependent, self.uid, &groups, 1) {
                Ok(()) => {}
                Err(Error::Invalid(_)) => continue,
                Err(error) => return Err(error),
            }
            relations.push(row([
                file.library.clone(),
                file.name.clone(),
                member.clone().unwrap_or_default(),
                dependent.library,
                dependent.name,
                member.clone().unwrap_or_default(),
                "*DATA".into(),
            ]));
        }
        output(vec![result(
            &[
                "LIBRARY",
                "FILE",
                "MEMBER",
                "DEPENDENT_LIBRARY",
                "DEPENDENT_FILE",
                "DEPENDENT_MEMBER",
                "RELATION",
            ],
            relations,
        )])
    }
}
