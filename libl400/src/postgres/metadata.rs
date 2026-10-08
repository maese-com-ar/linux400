use super::*;

impl Job {
    pub(super) fn field_information(&self, file: &FileDefinition) -> Result<ResultTable> {
        self.check_file(file)?;
        let own = file
            .dds_source
            .as_deref()
            .map(crate::dds::parse)
            .transpose()
            .map_err(|e| invalid(e.to_string()))?;
        let inherited = if let Some(id) = file.base_id {
            let row = self.database.admin()?.client.query_one(
                "SELECT library,name FROM l400_catalog.objects WHERE id=$1",
                &[&id],
            )?;
            let base = self.lookup(row.get("library"), row.get("name"))?;
            base.dds_source
                .as_deref()
                .map(crate::dds::parse)
                .transpose()
                .map_err(|e| invalid(e.to_string()))?
        } else {
            None
        };
        let format = own
            .as_ref()
            .or(inherited.as_ref())
            .map(|d| d.format.as_str())
            .unwrap_or("");
        let text = inherited.as_ref().or(own.as_ref());
        let rows = file
            .fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let (kind, length, scale) = match &field.kind {
                    FieldType::Char(n) => ("CHAR", *n, 0),
                    FieldType::Decimal { precision, scale } => {
                        ("DEC", u32::from(*precision), u32::from(*scale))
                    }
                    FieldType::Int64 => ("INT", 19, 0),
                    FieldType::Date => ("DATE", 10, 0),
                    FieldType::Time => ("TIME", 8, 0),
                    FieldType::Timestamp => ("TIMESTAMP", 26, 6),
                };
                [
                    format.to_string(),
                    (index + 1).to_string(),
                    field.name.clone(),
                    kind.to_string(),
                    length.to_string(),
                    scale.to_string(),
                    if field.nullable { "*YES" } else { "*NO" }.to_string(),
                    file.keys
                        .iter()
                        .position(|k| k == &field.name)
                        .map(|i| (i + 1).to_string())
                        .unwrap_or_default(),
                    text.and_then(|d| d.field_text.get(&field.name))
                        .cloned()
                        .unwrap_or_default(),
                    if !file.keys.contains(&field.name) {
                        ""
                    } else if file.descending.contains(&field.name) {
                        "DESC"
                    } else {
                        "ASC"
                    }
                    .to_string(),
                ]
                .into_iter()
                .map(Some)
                .collect()
            })
            .collect();
        Ok(ResultTable {
            columns: [
                "FORMAT", "ORDINAL", "FIELD", "TYPE", "LENGTH", "DECIMALS", "NULL", "KEY", "TEXT",
                "ORDER",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            rows,
        })
    }
}
