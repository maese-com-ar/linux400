//! Vertical presentation of pool metadata, without issuing any command.
use l400::service::Response;
const COLUMNS: &[&[&str]] = &[
    &["REVIEW", "POOL_REVISION", "PHYSICAL_BACKEND"],
    &[
        "POOL",
        "GEN",
        "PARENT",
        "CPU_US",
        "MEM_BYTES",
        "HIGH_BYTES",
        "TASK_CAP",
        "CPU_WEIGHT",
        "IO_WEIGHT",
        "UNALLOC_CPU_US",
        "UNALLOC_MEM_BYTES",
        "UNALLOC_TASKS",
        "MEMBER_JOBS",
    ],
    &["JOBQ", "OBJID", "SBS", "SBSID", "POOL", "ROUTE_STATE"],
    &["JOB", "JOB_STATE", "POOL", "JOINT_STATE"],
];
pub(super) fn project(response: &Response) -> Result<Vec<String>, String> {
    let invalid = || "Invalid logical pool result; no review accepted".to_string();
    if !response.succeeded() {
        return Ok(vec![format!("{} {}", response.code, response.message)]);
    }
    if response.tables.len() != COLUMNS.len() || response.tables[0].rows.len() != 1 {
        return Err(invalid());
    }
    for (table, columns) in response.tables.iter().zip(COLUMNS) {
        if table
            .columns
            .iter()
            .map(String::as_str)
            .ne(columns.iter().copied())
            || table.rows.iter().any(|r| r.len() != columns.len())
        {
            return Err(invalid());
        }
    }
    let token = response.tables[0].rows[0][0]
        .as_deref()
        .ok_or_else(invalid)?;
    if token.len() != 64
        || !token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid());
    }
    let mut lines = vec![
        "Logical pools: configuration and associations only".into(),
        "Physical join/enforcement unavailable; configured dispatch is blocked.".into(),
        "Changes require the latest REVIEW and CONFIRM(*YES).".into(),
        "*RECONCILE releases only a matching no-process LaunchError.".into(),
    ];
    for (table, title) in response.tables.iter().zip([
        "Review",
        "Pools / configured caps and unallocated caps",
        "Queue routes",
        "Joint scheduler / membership inspection",
    ]) {
        lines.push(String::new());
        lines.push(title.into());
        if table.rows.is_empty() {
            lines.push("  <none>".into());
        }
        for row in &table.rows {
            for (column, value) in table.columns.iter().zip(row) {
                let value = value.as_deref().unwrap_or("<none>");
                // One field at a time, preserving complete tokens on 80 columns.
                if !value.is_ascii() || value.bytes().any(|b| b.is_ascii_control()) {
                    return Err(invalid());
                }
                let line = format!("  {column}: {value}");
                if line.len() <= 78 {
                    lines.push(line);
                } else {
                    lines.push(format!("  {column}:"));
                    lines.extend(
                        value
                            .as_bytes()
                            .chunks(74)
                            .map(|c| format!("    {}", std::str::from_utf8(c).unwrap())),
                    );
                }
            }
            lines.push(String::new());
        }
    }
    Ok(lines)
}
#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::screens) fn fixture() -> Response {
        use l400::service::ResultTable;
        let mut response = Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: "fixture only".into(),
            session: None,
            tables: vec![],
        };
        response.tables = COLUMNS
            .iter()
            .map(|c| ResultTable {
                columns: c.iter().map(|s| (*s).into()).collect(),
                rows: vec![],
            })
            .collect();
        response.tables[0].rows.push(vec![
            Some("a".repeat(64)),
            Some("3".into()),
            Some("UNAVAILABLE_DISPATCH_BLOCKED_WHEN_CONFIGURED".into()),
        ]);
        response.tables[1]
            .rows
            .push((0..COLUMNS[1].len()).map(|_| Some("1".into())).collect());
        response.tables[2].rows.push(
            (0..COLUMNS[2].len())
                .map(|_| Some("ROUTED".into()))
                .collect(),
        );
        response.tables[3].rows.push(vec![
            Some("900".into()),
            Some("Interrupted".into()),
            Some("BATCH:3".into()),
            Some("RETAIN_EXECUTOR_OR_UNCERTAINTY".into()),
        ]);
        response
    }
    #[test]
    fn projects_all_fields_and_complete_token_with_bounded_lines() {
        let lines = project(&fixture()).unwrap();
        assert!(lines.iter().all(|l| l.len() <= 78));
        assert!(lines.contains(&format!("  REVIEW: {}", "a".repeat(64))));
        assert!(
            lines
                .iter()
                .any(|l| l.contains("RETAIN_EXECUTOR_OR_UNCERTAINTY"))
        );
        assert!(lines.iter().any(|l| l.contains("UNALLOC_MEM_BYTES")));
    }
    #[test]
    fn rejects_bad_shape_token_and_control_characters() {
        let mut r = fixture();
        r.tables[2].rows[0].pop();
        assert!(project(&r).is_err());
        let mut r = fixture();
        r.tables[0].rows[0][0] = Some("invalid".into());
        assert!(project(&r).is_err());
        let mut r = fixture();
        r.tables[1].rows[0][0] = Some("X\nY".into());
        assert!(project(&r).is_err());
    }
}
