//! One authenticated spool snapshot to one keyed PF record. Never interprets
//! the text as SQL, a filesystem name or an executable writer destination.
use super::*;
use crate::service::{PROTOCOL_VERSION, Request, command_catalog, own_services};

fn parse(raw: &str) -> io::Result<(String, String)> {
    let tokens = crate::cl::tokenize(raw).map_err(invalid)?;
    if tokens.len() != 2
        || tokens
            .iter()
            .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("CPYSPLF requires SPLF(number) TOFILE(LIB/PF)"));
    }
    let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let number = fields
        .get("SPLF")
        .ok_or_else(|| invalid("SPLF is required"))?;
    if !number
        .parse::<u64>()
        .is_ok_and(|n| n > 0 && n.to_string() == *number)
    {
        return Err(invalid("A canonical positive spool number is required"));
    }
    let (lib, file) = fields
        .get("TOFILE")
        .and_then(|target| target.split_once('/'))
        .ok_or_else(|| invalid("Explicit TOFILE(LIB/PF) required"))?;
    let lib = crate::data::name(lib).map_err(invalid)?;
    let file = crate::data::name(file).map_err(invalid)?;
    Ok((number.clone(), format!("{lib}/{file}")))
}

fn cell<'a>(table: &'a ResultTable, row: usize, column: &str) -> Option<&'a str> {
    let col = table.columns.iter().position(|c| c == column)?;
    table.rows.get(row)?.get(col)?.as_deref()
}

fn check_target(target: &str, attrs: &[ResultTable], fields: &[ResultTable]) -> io::Result<()> {
    let bad = || {
        invalid(
            "Expected a unique PF keyed by SPLF, with CHAR fields SPLF(20), SHA256(64), PAYLOAD(65536)",
        )
    };
    let (library, file) = target.split_once('/').ok_or_else(bad)?;
    let ([a], [f]) = (attrs, fields) else {
        return Err(bad());
    };
    if a.rows.len() != 1
        || f.rows.len() != 3
        || [
            ("LIBRARY", library),
            ("FILE", file),
            ("ATTRIBUTE", "PF"),
            ("UNIQUE", "*YES"),
            ("KEYS", "1"),
        ]
        .into_iter()
        .any(|(column, expected)| cell(a, 0, column) != Some(expected))
    {
        return Err(bad());
    }
    for (row, (name, length, key)) in [
        ("SPLF", "20", "1"),
        ("SHA256", "64", ""),
        ("PAYLOAD", "65536", ""),
    ]
    .into_iter()
    .enumerate()
    {
        if cell(f, row, "FIELD") != Some(name)
            || cell(f, row, "LENGTH") != Some(length)
            || cell(f, row, "TYPE") != Some("CHAR")
            || cell(f, row, "KEY") != Some(key)
        {
            return Err(bad());
        }
    }
    Ok(())
}

fn values(number: &str, report: &[ResultTable]) -> io::Result<String> {
    let [table] = report else {
        return Err(denied());
    };
    let text = cell(table, 0, "CONTENT").ok_or_else(denied)?;
    let digest = cell(table, 0, "SHA256").ok_or_else(denied)?;
    if table.rows.len() != 1
        || cell(table, 0, "NUMBER") != Some(number)
        || text.is_empty()
        || text.len() > 65536
        || spool::digest(text.as_bytes()) != digest
    {
        return Err(denied());
    }
    let record = serde_json::json!({"SPLF":number,"SHA256":digest,"PAYLOAD":text});
    Ok(format!(
        "VALUES({})",
        crate::cl::quote_value(&record.to_string())
    ))
}

pub(in crate::service) fn copy(
    resources: &mut own_services::Job,
    session: &mut Session,
    raw: &str,
    catalog: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    let (number, target) = parse(raw)?;
    if session.database.is_none() {
        return Err(invalid("CPYSPLF requires the configured database"));
    }
    if resources.bound() || session.resource_job.is_some() {
        resources.check_parked_job(session)?;
    }
    // Guard catalog identity through both metadata reads and the final write.
    // The shared data jobs and spool manager use nonblocking catalog reads.
    let _read = catalog
        .try_read()
        .map_err(|_| invalid("Catalog busy; copy not started"))?;
    for command in ["CPYSPLF", "DSPSPLF", "DSPFD", "DSPFFD", "WRTPFM"] {
        command_catalog::authorize_compiled(session, command)?;
    }
    let report = session.messages.as_ref().ok_or_else(denied)?.execute(
        session,
        "DSPSPLF",
        &format!("SPLF({number})"),
        catalog,
        guard,
    )?;
    if !report.succeeded() {
        return Err(denied());
    }
    let values = values(&number, &report.tables)?;
    // DSPSPLF has released the spool lock. Native record insertion uses the
    // caller's existing connection, authority, transaction and member rules.
    let mut data = |name: &str, arguments: Vec<String>| -> io::Result<Response> {
        let request = Request {
            version: PROTOCOL_VERSION,
            command: name.into(),
            arguments,
            structured: true,
        };
        own_services::data_route(resources, session, &request, catalog, guard)
            .ok_or_else(|| invalid("Shared PF job unavailable"))?
    };
    let file = format!("FILE({target})");
    let attrs = data("DSPFD", vec![file.clone(), "TYPE(*ATR)".into()])?;
    if !attrs.succeeded() {
        return Ok(attrs);
    }
    let fields = data("DSPFFD", vec![file.clone()])?;
    if !fields.succeeded() {
        return Ok(fields);
    }
    check_target(&target, &attrs.tables, &fields.tables)?;
    let mut copied = data("WRTPFM", vec![file, values])?;
    if copied.succeeded() {
        copied.message = format!(
            "SPLF {number} copied to {target} in the caller's unit of work. {}",
            copied.message
        );
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_file_and_durable_number_are_accepted() {
        assert_eq!(
            parse("TOFILE(lib/copy) SPLF(17)").unwrap(),
            ("17".into(), "LIB/COPY".into())
        );
        for bad in [
            "SPLF(1) TOFILE(T)",
            "SPLF(1) TOFILE(*LIBL/T)",
            "SPLF(0) TOFILE(A/B)",
            "SPLF(01) TOFILE(A/B)",
            "SPLF(1) TOFILE(A/B) MBR(X)",
            "SPLF(1) TOFILE(A/../C)",
            "SPLF(1) TOFILE('A/B) KEY(X')",
            "SPLF(1) TOFILE('A/FOO;')",
            "SPLF(1) SPLF(2)",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn untrusted_text_is_one_literal_and_must_match_the_snapshot_hash() {
        let text = "O'Brien) FILE(X/Y) '\\\"\n\u{c}\tà    ";
        let mut tables = [ResultTable {
            columns: ["NUMBER", "CONTENT", "SHA256", "STATE"]
                .map(String::from)
                .to_vec(),
            rows: vec![vec![
                Some("1".into()),
                Some(text.into()),
                Some(spool::digest(text.as_bytes())),
                Some("Ready".into()),
            ]],
        }];
        let raw = values("1", &tables).unwrap();
        let args = crate::cl::parse_fields(&raw).unwrap();
        assert_eq!(args.len(), 1);
        let output: crate::data::Values = serde_json::from_str(&args["VALUES"]).unwrap();
        assert_eq!(output["PAYLOAD"].as_deref(), Some(text));
        assert!(values("2", &tables).is_err());
        tables[0].rows[0][2] = None;
        assert!(values("1", &tables).is_err());
    }
}
