//! Bounded vertical projection of an authenticated read-only retention plan.
use l400::service::Response;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn project(
    response: &Response,
    request: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    let invalid = || "Invalid retention plan result; review was not accepted".to_string();
    let table = response.tables.first().ok_or_else(invalid)?;
    let timed = request.contains_key("BEFORE");
    let mut names = vec![
        "QUEUE_ID",
        "KEEP",
        "PLAN",
        "STATE",
        "REMOVE_COUNT",
        "NUMBERS",
        "PROTECTED",
        "ATTENDED",
        "RETIRED_AVAILABLE",
    ];
    if timed {
        names.extend(["BEFORE_ACK_MS", "UNKNOWN_TIME"]);
    }
    if !response.succeeded()
        || response.tables.len() != 1
        || table.rows.len() != 1
        || table.columns.len() != names.len()
        || table.rows[0].len() != names.len()
        || table
            .columns
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            != names.iter().copied().collect()
        || request.get("OP").map(String::as_str) != Some("*PLAN")
    {
        return Err(invalid());
    }
    let get = |name: &str| -> Result<&str, String> {
        let index = table
            .columns
            .iter()
            .position(|c| c == name)
            .ok_or_else(invalid)?;
        table.rows[0][index].as_deref().ok_or_else(invalid)
    };
    let numeric = |name: &str, maximum: u64| -> Result<u64, String> {
        let value = get(name)?;
        if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        let number = value.parse::<u64>().map_err(|_| invalid())?;
        if number > maximum || number.to_string() != value {
            return Err(invalid());
        }
        Ok(number)
    };
    let id = get("QUEUE_ID")?;
    let digest = get("PLAN")?;
    if request.get("OBJID").map(String::as_str) != Some(id)
        || id.is_empty()
        || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_graphic())
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || get("STATE")? != "PLANNED"
    {
        return Err(invalid());
    }
    let keep = numeric("KEEP", 64)?;
    if request.get("KEEP").and_then(|v| v.parse::<u64>().ok()) != Some(keep) {
        return Err(invalid());
    }
    let remove = numeric("REMOVE_COUNT", 64)?;
    let attended = numeric("ATTENDED", 64)?;
    let protected = numeric("PROTECTED", 64)?;
    let available = numeric("RETIRED_AVAILABLE", 4096)?;
    if remove > attended.saturating_sub(keep) || protected > attended {
        return Err(invalid());
    }
    let raw = get("NUMBERS")?;
    if raw.len() > 64 * 21 {
        return Err(invalid());
    }
    let mut numbers = vec![];
    for value in raw.split_ascii_whitespace() {
        let number = value.parse::<u64>().map_err(|_| invalid())?;
        if number == 0
            || number.to_string() != value
            || numbers.last().is_some_and(|last| *last >= number)
        {
            return Err(invalid());
        }
        numbers.push(number);
    }
    if numbers.len() != remove as usize {
        return Err(invalid());
    }
    let mut lines = vec![
        "CPF0000 Retention review: ENTIRE queue".into(),
        "State: PLANNED".into(),
        "Queue ID:".into(),
    ];
    for chunk in id.as_bytes().chunks(64) {
        lines.push(format!(
            "  {}",
            std::str::from_utf8(chunk).map_err(|_| invalid())?
        ));
    }
    lines.extend([
        format!("KEEP: {keep}"),
        format!("Remove count: {remove}"),
        format!("Attended: {attended}"),
        format!("Protected deliveries: {protected}"),
        format!("Retired available: {available}"),
    ]);
    if timed {
        let cutoff = numeric("BEFORE_ACK_MS", u64::MAX)?;
        let unknown = numeric("UNKNOWN_TIME", 64)?;
        if request.get("BEFORE").and_then(|v| v.parse::<u64>().ok()) != Some(cutoff)
            || unknown > attended
        {
            return Err(invalid());
        }
        lines.extend([
            format!("Before ACK ms (exclusive): {cutoff}"),
            format!("Unknown ACK times protected: {unknown}"),
        ]);
    }
    lines.extend([
        "Plan SHA256:".into(),
        digest.into(),
        "Numbers selected:".into(),
    ]);
    if numbers.is_empty() {
        lines.push("  (none)".into());
    }
    for number in numbers {
        lines.push(format!("  {number}"));
    }
    lines.push("Review only; message history is unchanged.".into());
    Ok(lines)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::screens) fn fixture() -> (Response, BTreeMap<String, String>) {
        let numbers = (1..=64)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        let request = [("OP", "*PLAN"), ("OBJID", "queue-id"), ("KEEP", "0")]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        let response = Response {
            version: l400::service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![l400::service::ResultTable {
                columns: [
                    "QUEUE_ID",
                    "KEEP",
                    "PLAN",
                    "STATE",
                    "REMOVE_COUNT",
                    "NUMBERS",
                    "PROTECTED",
                    "ATTENDED",
                    "RETIRED_AVAILABLE",
                ]
                .map(String::from)
                .to_vec(),
                rows: vec![
                    vec![
                        "queue-id".into(),
                        "0".into(),
                        "a".repeat(64),
                        "PLANNED".into(),
                        "64".into(),
                        numbers,
                        "0".into(),
                        "64".into(),
                        "0".into(),
                    ]
                    .into_iter()
                    .map(Some)
                    .collect(),
                ],
            }],
        };
        (response, request)
    }
    #[test]
    fn retention_plan_projection_preserves_full_hash_capacity_all_numbers_and_maximum_time() {
        let (mut response, mut request) = fixture();
        let lines = project(&response, &request).unwrap();
        assert!(
            lines.contains(&"a".repeat(64))
                && lines.contains(&"  1".into())
                && lines.contains(&"  64".into())
        );
        assert!(lines.contains(&"Retired available: 0".into()));
        assert!(lines.iter().all(|line| line.len() <= 70));
        request.insert("BEFORE".into(), u64::MAX.to_string());
        response.tables[0]
            .columns
            .extend(["BEFORE_ACK_MS".into(), "UNKNOWN_TIME".into()]);
        response.tables[0].rows[0].extend([Some(u64::MAX.to_string()), Some("0".into())]);
        assert!(
            project(&response, &request)
                .unwrap()
                .contains(&format!("Before ACK ms (exclusive): {}", u64::MAX))
        );
    }
    #[test]
    fn retention_plan_projection_rejects_ambiguous_or_unreviewed_results_without_values() {
        for mutation in 0..14 {
            let (mut response, mut request) = fixture();
            match mutation {
                0 => response.code = "CPF0001".into(),
                1 => response.tables[0].columns[0] = "PLAN".into(),
                2 => response.tables[0].rows[0][0] = Some("other-queue".into()),
                3 => response.tables[0].rows[0][1] = Some("1".into()),
                4 => response.tables[0].rows[0][2] = Some("A".repeat(64)),
                5 => response.tables[0].rows[0][3] = Some("RECORDED".into()),
                6 => response.tables[0].rows[0][4] = Some("63".into()),
                7 => response.tables[0].rows[0][5] = Some("1 1".into()),
                8 => response.tables[0].rows[0][5] = Some("0".into()),
                9 => response.tables[0].rows[0][6] = Some("65".into()),
                10 => response.tables[0].rows[0][8] = Some("4097".into()),
                11 => response.tables[0].rows[0][7] = None,
                12 => {
                    request.insert("BEFORE".into(), "1".into());
                }
                _ => response.tables[0].rows[0][2] = Some("secret-private-value".into()),
            }
            let error = project(&response, &request).unwrap_err();
            assert!(!error.contains("secret"));
        }
    }
}
