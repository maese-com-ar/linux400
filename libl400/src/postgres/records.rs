//! Job-local record cursors. The restricted job connection performs all I/O.
use super::*;

#[derive(Clone)]
enum Position {
    Start,
    Bound(Vec<Option<String>>, bool),
    Relative(i64, bool),
    At(Vec<Option<String>>, i64),
    End,
    Exhausted,
}

#[derive(Clone)]
pub(super) struct Cursor {
    file: FileDefinition,
    member: String,
    update: bool,
    position: Position,
    current: Option<CurrentRecord>,
}

#[derive(Clone)]
struct CurrentRecord {
    rrn: i64,
    transaction: String,
    xmin: String,
    ctid: String,
}

fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| Error::parameter(format!("{key} is required")))
}

fn output(status: &str, data: Option<ResultTable>) -> CommandOutput {
    let mut tables = vec![ResultTable {
        columns: vec!["STATUS".into()],
        rows: vec![vec![Some(status.into())]],
    }];
    tables.extend(data);
    CommandOutput {
        message: format!("Record status {status}"),
        tables,
    }
}

fn open_output(
    file: &FileDefinition,
    member: &str,
    update: bool,
    description: Option<ResultTable>,
) -> CommandOutput {
    let mut out = output("00", None);
    if let Some(schema) = description {
        out.tables.push(ResultTable {
            columns: ["OBJECT_ID", "LIBRARY", "FILE", "MEMBER", "MODE"]
                .into_iter()
                .map(String::from)
                .collect(),
            rows: vec![vec![
                Some(file.id.to_string()),
                Some(file.library.clone()),
                Some(file.name.clone()),
                Some(member.into()),
                Some(if update { "*UPDATE" } else { "*INPUT" }.into()),
            ]],
        });
        out.tables.push(schema);
    }
    out
}

fn key_fields(file: &FileDefinition) -> Result<Vec<&Field>> {
    file.keys
        .iter()
        .map(|key| {
            file.fields
                .iter()
                .find(|field| &field.name == key)
                .ok_or_else(|| invalid("Key refers to an absent field"))
        })
        .collect()
}

fn keys(fields: &BTreeMap<String, String>, file: &FileDefinition) -> Result<Vec<Option<String>>> {
    let keys: Vec<Option<String>> = serde_json::from_str(required(fields, "KEYS")?)
        .map_err(|e| Error::parameter(e.to_string()))?;
    if keys.len() > file.keys.len() {
        return Err(Error::parameter("Key exceeds file key field count"));
    }
    Ok(keys)
}

// Relative numbers are member-local positive signed 64-bit identifiers.
fn relative(fields: &BTreeMap<String, String>) -> Result<Option<i64>> {
    let Some(raw) = fields.get("RRN") else {
        return Ok(None);
    };
    if fields.contains_key("KEYS") {
        return Err(Error::parameter("Specify either KEYS or RRN"));
    }
    let rrn = raw
        .parse::<i64>()
        .map_err(|_| Error::parameter("Invalid RRN"))?;
    if rrn <= 0 {
        return Err(Error::parameter("RRN must be positive"));
    }
    Ok(Some(rrn))
}

// A lexicographic bound with per-field direction. Equality treats NULL as
// equal to NULL; RRN breaks ties between duplicate composite keys.
fn comparison(
    columns: &[String],
    values: &[String],
    inclusive: bool,
    directions: &[bool],
) -> String {
    let mut alternatives = Vec::new();
    let mut equal = Vec::new();
    for ((column, value), descending) in columns.iter().zip(values).zip(directions) {
        let greater = if *descending {
            format!("({column}<{value} OR ({column} IS NOT NULL AND {value} IS NULL))")
        } else {
            format!("({column}>{value} OR ({column} IS NULL AND {value} IS NOT NULL))")
        };
        let mut clause = equal.clone();
        clause.push(greater);
        alternatives.push(format!("({})", clause.join(" AND ")));
        equal.push(format!("{column} IS NOT DISTINCT FROM {value}"));
    }
    if inclusive {
        alternatives.push(format!("({})", equal.join(" AND ")));
    }
    if alternatives.is_empty() {
        "FALSE".into()
    } else {
        format!("({})", alternatives.join(" OR "))
    }
}

impl Job {
    fn cursor_transaction(&mut self) -> Result<String> {
        if self.transaction_state()?.is_none() {
            return Err(Error::parameter(
                "Update cursor requires commitment control",
            ));
        }
        Ok(self
            .client()
            .query_one("SELECT pg_current_xact_id()::text", &[])?
            .get(0))
    }

    fn validate_keys(&mut self, file: &FileDefinition, keys: &[Option<String>]) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        for (field, value) in key_fields(file)?.into_iter().zip(keys) {
            field
                .kind
                .validate_text(value)
                .map_err(Error::before_command)?;
        }
        let expressions = key_fields(file)?
            .into_iter()
            .zip(keys)
            .enumerate()
            .map(|(i, (field, _))| Ok(format!("${}::text::{}", i + 1, field.kind.sql()?)))
            .collect::<Result<Vec<_>>>()?;
        let params: Vec<&(dyn ToSql + Sync)> = keys.iter().map(|v| v as _).collect();
        self.client()
            .query_one(&format!("SELECT {}", expressions.join(",")), &params)?;
        Ok(())
    }

    // Non-consuming and non-locking: both observations share one SQL snapshot.
    fn cursor_position_flags(&mut self, cursor: &Cursor) -> Result<(bool, bool)> {
        let (sql, parameters) = position_query(cursor)?;
        let params = parameters
            .iter()
            .map(|p| p as &(dyn ToSql + Sync))
            .collect::<Vec<_>>();
        let row = self.client().query_one(&sql, &params)?;
        Ok((row.get(0), row.get(1)))
    }

    fn cursor_read(
        &mut self,
        cursor: &mut Cursor,
        equal: Option<&[Option<String>]>,
        search: bool,
        reverse: bool,
        rrn: Option<i64>,
    ) -> Result<Option<ResultTable>> {
        cursor.current = None;
        let transaction = if cursor.update {
            Some(self.cursor_transaction()?)
        } else {
            None
        };
        if matches!(cursor.position, Position::Exhausted)
            || matches!(cursor.position, Position::Start) && reverse
            || matches!(cursor.position, Position::End) && !reverse
        {
            cursor.position = Position::Exhausted;
            return Ok(None);
        }
        let fields = key_fields(&cursor.file)?;
        let mut columns: Vec<String> = fields
            .iter()
            .map(|f| format!("r.{}", identifier(&f.name.to_ascii_lowercase())))
            .collect();
        let mut types = fields
            .iter()
            .map(|f| f.kind.sql())
            .collect::<Result<Vec<_>>>()?;
        let mut directions: Vec<bool> = cursor
            .file
            .keys
            .iter()
            .map(|key| cursor.file.descending.contains(key) ^ reverse)
            .collect();
        let mut parameters = vec![Some(cursor.member.clone())];
        let mut predicates = vec!["_member=$1".to_string()];
        let bound = match &cursor.position {
            Position::Bound(values, greater) => Some((values.clone(), *greater == reverse)),
            Position::Relative(rrn, greater) => {
                columns = vec!["_rrn".into()];
                types = vec!["bigint".into()];
                directions = vec![reverse];
                Some((vec![Some(rrn.to_string())], *greater == reverse))
            }
            Position::At(values, rrn) => {
                columns.push("_rrn".into());
                types.push("bigint".into());
                directions.push(reverse);
                let mut values = values.clone();
                values.push(Some(rrn.to_string()));
                Some((values, false))
            }
            _ => None,
        };
        if let Some((bound, inclusive)) = bound {
            let placeholders = bound
                .iter()
                .enumerate()
                .map(|(i, value)| {
                    parameters.push(value.clone());
                    format!("${}::text::{}", parameters.len(), types[i])
                })
                .collect::<Vec<_>>();
            if !bound.is_empty() {
                predicates.push(comparison(
                    &columns[..bound.len()],
                    &placeholders,
                    inclusive,
                    &directions,
                ));
            }
        }
        if let Some(rrn) = rrn {
            parameters.push(Some(rrn.to_string()));
            predicates.push(format!("_rrn=${}::text::bigint", parameters.len()));
        }
        let mut equal_predicates = Vec::new();
        if let Some(equal) = equal {
            for (i, value) in equal.iter().enumerate() {
                parameters.push(value.clone());
                equal_predicates.push(format!(
                    "{} IS NOT DISTINCT FROM ${}::text::{}",
                    columns[i],
                    parameters.len(),
                    types[i]
                ));
            }
        }
        let direction = if reverse {
            "DESC NULLS FIRST"
        } else {
            "ASC NULLS LAST"
        };
        let mut order = key_order(&cursor.file.keys, &cursor.file.descending, "r.", reverse);
        order.push(format!("_rrn {direction}"));
        let projection = cursor
            .file
            .fields
            .iter()
            .map(|f| {
                f.kind
                    .projection(&format!("r.{}", identifier(&f.name.to_ascii_lowercase())))
            })
            .collect::<Vec<_>>()
            .join(",");
        // READE tests the next sequential record; it must not skip a different
        // key to find a later match. Select its RRN before applying equality so
        // a mismatching candidate is not locked by the outer FOR UPDATE.
        if equal.is_some() && !search {
            let next = format!(
                "SELECT _rrn FROM {} AS r WHERE {} ORDER BY {} LIMIT 1",
                table(cursor.file.physical_id()),
                predicates.join(" AND "),
                order.join(",")
            );
            predicates = vec!["_member=$1".into(), format!("_rrn=({next})")];
        }
        predicates.extend(equal_predicates);
        let query = format!(
            "SELECT _rrn,{projection},xmin::text,ctid::text FROM {} AS r WHERE {} ORDER BY {} LIMIT 1 {}",
            table(cursor.file.physical_id()),
            predicates.join(" AND "),
            order.join(","),
            if cursor.update { "FOR UPDATE" } else { "" }
        );
        let params: Vec<&(dyn ToSql + Sync)> = parameters.iter().map(|v| v as _).collect();
        // query() applies the common byte limit before returning a single row.
        let mut rows = self.client().query(&query, &params)?;
        let Some(row) = rows.pop() else {
            cursor.position = Position::Exhausted;
            return Ok(None);
        };
        let rrn: i64 = row.get(0);
        let values: Vec<Option<String>> = (0..cursor.file.fields.len())
            .map(|i| row.get(i + 1))
            .collect();
        let keys = fields
            .iter()
            .map(|key| {
                let index = cursor
                    .file
                    .fields
                    .iter()
                    .position(|f| f.name == key.name)
                    .expect("validated key field");
                values[index].clone()
            })
            .collect();
        cursor.position = Position::At(keys, rrn);
        cursor.current = transaction.map(|transaction| CurrentRecord {
            rrn,
            transaction,
            xmin: row.get(cursor.file.fields.len() + 1),
            ctid: row.get(cursor.file.fields.len() + 2),
        });
        let mut columns = vec!["RRN".into()];
        columns.extend(cursor.file.fields.iter().map(|f| f.name.clone()));
        let mut record = vec![Some(rrn.to_string())];
        record.extend(values);
        Ok(Some(ResultTable {
            columns,
            rows: vec![record],
        }))
    }

    fn cursor_current(&mut self, cursor: &Cursor) -> Result<i64> {
        if !cursor.update {
            return Err(Error::parameter("Cursor is input only"));
        }
        let current = cursor
            .current
            .as_ref()
            .ok_or_else(|| Error::parameter("Read a locked record before update or delete"))?;
        if self.cursor_transaction()? != current.transaction {
            return Err(Error::parameter(
                "Record lock belongs to an ended transaction; read again",
            ));
        }
        // ROLLBACK TO SAVEPOINT can release the previous lock. Only
        // reacquire the exact observed version. A stale cursor must never
        // lock another writer's replacement row or dispatch an update.
        self.client()
            .query_opt(
                &format!(
                    "SELECT 1 FROM {} WHERE _member=$1 AND _rrn=$2 AND xmin::text=$3 AND ctid::text=$4 FOR UPDATE",
                    table(cursor.file.physical_id())
                ),
                &[&cursor.member, &current.rrn, &current.xmin, &current.ctid],
            )?
            .ok_or_else(|| Error::parameter("Record changed since read or was removed. Read again."))?;
        Ok(current.rrn)
    }
}

// UPDATE rechecks authority after cursor_current reacquires the row lock.
// A local rejection of the write cannot attest that the whole operation
// had no effect. Keep backend and transport failures intact.
fn after_row_lock(error: Error) -> Error {
    match error {
        Error::EmbeddedSql(_) => Error::EmbeddedSql(crate::embedded_sql::wire::Fault::unknown(
            "Cursor update refused after locking the row. Inspect transaction before retrying.",
        )),
        other => other,
    }
}

pub(super) fn execute(job: &mut Job, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(|e| Error::parameter(e.to_string()))?;
    let operation = required(&fields, "OP")?.to_ascii_uppercase();
    let allowed: &[&str] = match operation.as_str() {
        "OPEN" => &["OP", "ID", "FILE", "LIB", "MBR", "MODE", "DETAIL"],
        "CLOSE" | "READ" | "READP" | "DELETE" => &["OP", "ID"],
        "SETLL" => &["OP", "ID", "KEYS", "RRN", "DETAIL"],
        "SETGT" | "CHAIN" => &["OP", "ID", "KEYS", "RRN"],
        "READE" | "READPE" => &["OP", "ID", "KEYS"],
        "WRITE" | "UPDATE" => &["OP", "ID", "VALUES"],
        _ => return Err(Error::parameter("Unknown record operation")),
    };
    if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(Error::parameter("Unknown record parameter"));
    }
    let id = name(required(&fields, "ID")?).map_err(Error::before_command)?;
    if operation == "OPEN" {
        if job.cursors.contains_key(&id) {
            // Both refusals precede override consumption, catalog lookup,
            // dispatch and mutation. Preserve the caller's existing handles.
            return Err(Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
                "3C000",
                "Cursor already open",
            )));
        }
        if job.cursors.len() >= 64 {
            return Err(Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
                "54000",
                "Open cursor limit reached",
            )));
        }
        // Override resolution only reads the stack. OPEN publishes the
        // cursor after the entire target and member preflight succeeds.
        let (fields, end) = job
            .overridden_open(&fields)
            .map_err(Error::before_command)?;
        let (library, file) =
            commands::target(&fields, "FILE", "LIB", job, false).map_err(Error::before_command)?;
        let file = job.lookup(&library, &file).map_err(Error::before_command)?;
        let member = match fields.get("MBR").map(String::as_str).unwrap_or("*FIRST") {
            "*FIRST" => FIRST_MEMBER.to_string(),
            value => name(value).map_err(Error::before_command)?,
        };
        job.check_member(&file, &member)
            .map_err(Error::before_command)?;
        key_fields(&file)?;
        let update = match fields.get("MODE").map(String::as_str).unwrap_or("*INPUT") {
            "*INPUT" => false,
            "*UPDATE" => true,
            _ => return Err(Error::parameter("MODE requires *INPUT or *UPDATE")),
        };
        if update {
            job.check_authority(&file, 2)?;
        }
        // Optional metadata is bound to THIS resolved cursor, including any job
        // override. Existing callers keep their exact single STATUS response.
        let detail = match fields.get("DETAIL").map(String::as_str).unwrap_or("*NO") {
            "*NO" => false,
            "*YES" => true,
            _ => return Err(Error::parameter("DETAIL requires *YES or *NO")),
        };
        let description = detail.then(|| job.field_information(&file)).transpose()?;
        let opened = open_output(&file, &member, update, description);
        job.cursors.insert(
            id,
            Cursor {
                file,
                member,
                update,
                position: if end { Position::End } else { Position::Start },
                current: None,
            },
        );
        return Ok(opened);
    }
    let mut cursor = job.cursors.remove(&id).ok_or_else(|| {
        Error::EmbeddedSql(crate::embedded_sql::wire::Fault::local(
            "34000",
            "Cursor is not open in this job",
        ))
    })?;
    if operation == "CLOSE" {
        return Ok(output("00", None));
    }
    let result = (|| {
        // Recheck the original file generation before any cursor I/O.
        // A replacement cannot inherit this handle. CLOSE remains available.
        job.check_member(&cursor.file, &cursor.member)
            .map_err(Error::before_command)?;
        if cursor.update {
            job.check_authority(&cursor.file, 2)?;
        }
        match operation.as_str() {
            "SETLL" | "SETGT" => {
                let greater = operation == "SETGT";
                let detail = match fields.get("DETAIL").map(String::as_str).unwrap_or("*NO") {
                    "*NO" => false,
                    "*YES" => true,
                    _ => return Err(Error::parameter("DETAIL requires *YES or *NO")),
                };
                cursor.position = if let Some(rrn) = relative(&fields)? {
                    if !cursor.file.keys.is_empty() || cursor.file.base_id.is_some() {
                        return Err(Error::parameter(
                            "RRN positioning requires an arrival-sequence PF",
                        ));
                    }
                    Position::Relative(rrn, greater)
                } else {
                    match required(&fields, "KEYS")? {
                        "*START" => Position::Start,
                        "*END" => Position::End,
                        _ => {
                            let keys = keys(&fields, &cursor.file)?;
                            job.validate_keys(&cursor.file, &keys)?;
                            if keys.is_empty() {
                                Position::Start
                            } else {
                                Position::Bound(keys, greater)
                            }
                        }
                    }
                };
                cursor.current = None;
                if detail {
                    let (found, equal) = job.cursor_position_flags(&cursor)?;
                    Ok(position_output(found, equal))
                } else {
                    Ok(output("00", None))
                }
            }
            "READ" | "READP" | "CHAIN" | "READE" | "READPE" => {
                let rrn = relative(&fields)?;
                if rrn.is_some() && cursor.file.base_id.is_some() {
                    return Err(Error::parameter("CHAIN by RRN requires a PF"));
                }
                let keys = if matches!(operation.as_str(), "READ" | "READP") || rrn.is_some() {
                    None
                } else {
                    let keys = keys(&fields, &cursor.file)?;
                    if keys.is_empty() {
                        return Err(Error::parameter(
                            "Keyed read requires at least one key field",
                        ));
                    }
                    job.validate_keys(&cursor.file, &keys)?;
                    Some(keys)
                };
                if operation == "CHAIN" {
                    cursor.position = Position::Start;
                }
                let data = job.cursor_read(
                    &mut cursor,
                    keys.as_deref(),
                    operation == "CHAIN",
                    matches!(operation.as_str(), "READP" | "READPE"),
                    rrn,
                )?;
                Ok(output(
                    if data.is_some() {
                        "00"
                    } else if operation == "CHAIN" {
                        "23"
                    } else {
                        "10"
                    },
                    data,
                ))
            }
            "WRITE" | "UPDATE" => {
                if !cursor.update {
                    return Err(Error::parameter("Cursor is input only"));
                }
                let values: Values = serde_json::from_str(required(&fields, "VALUES")?)
                    .map_err(|e| Error::parameter(e.to_string()))?;
                let mut normalized = Values::new();
                for (key, value) in values {
                    if normalized
                        .insert(name(&key).map_err(Error::before_command)?, value)
                        .is_some()
                    {
                        return Err(Error::parameter("Duplicate record field"));
                    }
                }
                let rrn = if operation == "UPDATE" {
                    Some(job.cursor_current(&cursor)?)
                } else {
                    None
                };
                let write = job.write_record_checked(
                    &cursor.file,
                    &cursor.member,
                    &normalized,
                    rrn,
                    Error::before_command,
                );
                if rrn.is_some() {
                    write.map_err(after_row_lock)?;
                } else {
                    write?;
                }
                cursor.current = None;
                Ok(output("00", None))
            }
            "DELETE" => {
                if cursor.file.base_id.is_some() {
                    return Err(Error::parameter("Delete requires a PF"));
                }
                let rrn = job.cursor_current(&cursor)?;
                let count = job.client().execute(
                    &format!(
                        "DELETE FROM {} WHERE _member=$1 AND _rrn=$2",
                        table(cursor.file.id)
                    ),
                    &[&cursor.member, &rrn],
                )?;
                cursor.current = None;
                Ok(output(if count == 1 { "00" } else { "23" }, None))
            }
            _ => unreachable!(),
        }
    })();
    // Errors never grant permission to update a previously selected record.
    if result.is_err() {
        cursor.current = None;
    }
    job.cursors.insert(id, cursor);
    result
}

#[cfg(test)]
mod metadata_tests {
    use super::*;

    #[test]
    fn authority_recheck_after_cursor_lock_cannot_report_not_sent() {
        let Error::EmbeddedSql(fault) = after_row_lock(authority::denied()) else {
            panic!("missing post-lock failure");
        };
        assert_eq!(fault.state, None);
        assert_eq!(fault.effect, "Unknown");
        let driver_error = "port=bad".parse::<::postgres::Config>().unwrap_err();
        assert!(matches!(
            after_row_lock(driver_error.into()),
            Error::Database(_)
        ));
    }

    fn definition() -> FileDefinition {
        FileDefinition {
            id: 42,
            library: "APP".into(),
            name: "PF".into(),
            fields: vec![],
            keys: vec![],
            descending: vec![],
            base_id: None,
            owner_uid: 1,
            dds_source: None,
        }
    }
    #[test]
    fn legacy_open_keeps_its_single_status_table() {
        let old = output("00", None);
        let new = open_output(&definition(), "M1", false, None);
        assert_eq!(old.message, new.message);
        assert_eq!(
            serde_json::to_value(old.tables).unwrap(),
            serde_json::to_value(new.tables).unwrap()
        );
    }
    #[test]
    fn detailed_open_describes_the_actual_resolved_cursor_and_member() {
        let schema = ResultTable {
            columns: vec!["FIELD".into()],
            rows: vec![vec![Some("AMOUNT".into())]],
        };
        let out = open_output(&definition(), "OVERRIDE_MBR", true, Some(schema.clone()));
        assert_eq!(out.tables.len(), 3);
        assert_eq!(out.tables[0].rows[0][0].as_deref(), Some("00"));
        assert_eq!(
            out.tables[1].rows[0],
            vec![
                Some("42".into()),
                Some("APP".into()),
                Some("PF".into()),
                Some("OVERRIDE_MBR".into()),
                Some("*UPDATE".into())
            ]
        );
        assert_eq!(
            serde_json::to_value(&out.tables[2]).unwrap(),
            serde_json::to_value(&schema).unwrap()
        );
    }
}

fn position_output(found: bool, equal: bool) -> CommandOutput {
    output(
        "00",
        Some(ResultTable {
            columns: vec!["FOUND".into(), "EQUAL".into()],
            rows: vec![vec![
                Some(if found { "1" } else { "0" }.into()),
                Some(if equal { "1" } else { "0" }.into()),
            ]],
        }),
    )
}

// Pure typed query construction: observes a bound without changing a cursor.
fn position_query(cursor: &Cursor) -> Result<(String, Vec<Option<String>>)> {
    let mut parameters = vec![Some(cursor.member.clone())];
    let (lower, equal) = match &cursor.position {
        Position::Start => ("TRUE".into(), "FALSE".into()),
        Position::End => ("FALSE".into(), "FALSE".into()),
        Position::Bound(values, greater) => {
            let fields = key_fields(&cursor.file)?;
            let columns = fields
                .iter()
                .take(values.len())
                .map(|f| format!("r.{}", identifier(&f.name.to_ascii_lowercase())))
                .collect::<Vec<_>>();
            let mut placeholders = vec![];
            for (f, v) in fields.iter().zip(values) {
                parameters.push(v.clone());
                placeholders.push(format!("${}::text::{}", parameters.len(), f.kind.sql()?));
            }
            let directions = cursor
                .file
                .keys
                .iter()
                .take(values.len())
                .map(|k| cursor.file.descending.contains(k))
                .collect::<Vec<_>>();
            (
                comparison(&columns, &placeholders, !greater, &directions),
                columns
                    .iter()
                    .zip(&placeholders)
                    .map(|(c, p)| format!("{c} IS NOT DISTINCT FROM {p}"))
                    .collect::<Vec<_>>()
                    .join(" AND "),
            )
        }
        Position::Relative(rrn, greater) => {
            parameters.push(Some(rrn.to_string()));
            (
                format!("_rrn{}$2::text::bigint", if *greater { ">" } else { ">=" }),
                "_rrn=$2::text::bigint".into(),
            )
        }
        _ => return Err(invalid("Position observation requires an explicit bound")),
    };
    let table = table(cursor.file.physical_id());
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM {table} AS r WHERE _member=$1 AND ({lower})), EXISTS(SELECT 1 FROM {table} AS r WHERE _member=$1 AND ({equal}))"
    );
    Ok((sql, parameters))
}

#[cfg(test)]
mod positioning_tests {
    use super::*;
    #[test]
    fn positioning_query_is_typed_member_scoped_and_never_a_locking_or_consuming_read() {
        let file = FileDefinition {
            id: 42,
            library: "APP".into(),
            name: "PF".into(),
            fields: vec![
                Field {
                    name: "DEPT".into(),
                    kind: FieldType::Char(1),
                    nullable: false,
                },
                Field {
                    name: "ID".into(),
                    kind: FieldType::Decimal {
                        precision: 5,
                        scale: 0,
                    },
                    nullable: false,
                },
            ],
            keys: vec!["DEPT".into(), "ID".into()],
            descending: vec!["ID".into()],
            base_id: None,
            owner_uid: 1,
            dds_source: None,
        };
        let c = Cursor {
            file,
            member: "M2".into(),
            update: true,
            position: Position::Bound(vec![Some("A".into()), Some("01".into())], false),
            current: None,
        };
        let (q, p) = position_query(&c).unwrap();
        assert_eq!(p, [Some("M2".into()), Some("A".into()), Some("01".into())]);
        assert_eq!(q.matches("SELECT EXISTS").count(), 1);
        assert_eq!(q.matches("EXISTS(").count(), 2);
        assert!(q.contains("_member=$1"));
        assert!(q.contains("r.\"id\"<$3::text::"));
        assert!(q.contains("IS NOT DISTINCT FROM"));
        assert!(
            !q.contains("FOR UPDATE") && !q.contains("ORDER BY") && !q.contains("pg_current_xact")
        );
        assert!(matches!(c.position, Position::Bound(_, false)));
        assert!(c.current.is_none());
    }
    #[test]
    fn position_reply_reports_flags_without_a_record_or_legacy_status_change() {
        let out = position_output(false, false);
        assert_eq!(out.tables.len(), 2);
        assert_eq!(out.tables[0].rows, vec![vec![Some("00".into())]]);
        assert_eq!(out.tables[1].columns, ["FOUND", "EQUAL"]);
        assert_eq!(
            out.tables[1].rows,
            vec![vec![Some("0".into()), Some("0".into())]]
        );
    }
}
