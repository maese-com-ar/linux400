//! Bound traversal to the observed high-water mark. Reading one's own log
//! produces observations, so an unbounded cursor could advance forever.
use l400::{scheduler::SessionId, service::Response};

pub(super) struct Page {
    pub id: SessionId,
    pub through: u64,
    pub next: Option<u64>,
    pub rows: Vec<Vec<String>>,
}

const BAD: &str = "CPF9898 Inconsistent interactive history. Refresh the job list.";

fn number(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| n.to_string() == value)
        .ok_or_else(|| BAD.into())
}

pub(super) fn page(
    response: &Response,
    expected: Option<&SessionId>,
    first: u64,
    limit: usize,
    stop: Option<u64>,
) -> Result<Page, String> {
    let [events, endpoint] = response.tables.as_slice() else {
        return Err(BAD.into());
    };
    let [identity] = endpoint.rows.as_slice() else {
        return Err(BAD.into());
    };
    let [Some(id), Some(latest)] = identity.as_slice() else {
        return Err(BAD.into());
    };
    let id = SessionId::try_from(id.to_owned()).map_err(|_| BAD)?;
    let latest = number(latest)?;
    let through = stop.unwrap_or(latest);
    if expected.is_some_and(|pin| *pin != id)
        || latest < through
        || latest > 16384
        || endpoint.columns != ["SESSION_ID", "THROUGH"]
        || events.columns
            != [
                "SEQUENCE",
                "REQUEST",
                "COMMAND",
                "DEPTH",
                "CODE",
                "CLASS",
                "REFERENCE",
            ]
        || events.rows.len()
            != (latest.saturating_add(1).saturating_sub(first) as usize)
                .min(limit)
                .min(128)
    {
        return Err(BAD.into());
    }
    let mut rows = Vec::new();
    for row in &events.rows {
        let [
            Some(seq),
            Some(req),
            Some(verb),
            Some(depth),
            code,
            Some(class),
            reference,
        ] = row.as_slice()
        else {
            return Err(BAD.into());
        };
        let index = number(seq)?;
        if index > through {
            break;
        }
        let request = number(req)?;
        let label = |s: &str| {
            !s.is_empty()
                && s.len() <= 32
                && s.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        };
        if first.checked_add(rows.len() as u64) != Some(index)
            || !(1..=index).contains(&request)
            || !label(verb)
            || number(depth)? > u32::MAX as u64
            || !match (class.as_str(), code.as_deref()) {
                ("*INTENT" | "*PENDING", None) => index == request,
                ("*INFO", Some("CPF0000")) => index > request,
                ("*ERROR", Some(msg)) => index > request && label(msg) && msg != "CPF0000",
                _ => false,
            }
            || reference
                .as_ref()
                .is_some_and(|value| number(value).is_err())
        {
            return Err(BAD.into());
        }
        rows.push(vec![
            seq.clone(),
            req.clone(),
            verb.clone(),
            depth.clone(),
            class.clone(),
            code.clone().unwrap_or_default(),
            reference.clone().unwrap_or_default(),
        ]);
    }
    let next = first
        .checked_add(rows.len() as u64)
        .filter(|n| *n <= through);
    Ok(Page {
        id,
        through,
        next,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use l400::service::ResultTable;
    fn labels(data: &[&str]) -> Vec<String> {
        data.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn last_page_does_not_follow_the_log_reader_or_a_different_session() {
        let id = SessionId::try_from("aaaa1234567890123456789012345678".to_string()).unwrap();
        let mut response = Response {
            version: 1,
            code: "CPF0000".into(),
            message: String::new(),
            session: None,
            tables: vec![
                ResultTable {
                    columns: labels(&[
                        "SEQUENCE",
                        "REQUEST",
                        "COMMAND",
                        "DEPTH",
                        "CODE",
                        "CLASS",
                        "REFERENCE",
                    ]),
                    rows: vec![
                        vec![
                            Some("7".into()),
                            Some("7".into()),
                            Some("WRKJOB".into()),
                            Some("0".into()),
                            None,
                            Some("*INTENT".into()),
                            None,
                        ],
                        vec![
                            Some("8".into()),
                            Some("7".into()),
                            Some("WRKJOB".into()),
                            Some("0".into()),
                            Some("CPF0000".into()),
                            Some("*INFO".into()),
                            None,
                        ],
                    ],
                },
                ResultTable {
                    columns: labels(&["SESSION_ID", "THROUGH"]),
                    rows: vec![vec![Some(id.as_str().into()), Some("9".into())]],
                },
            ],
        };
        let last = page(&response, Some(&id), 7, 2, Some(7)).unwrap();
        assert_eq!(last.next, None);
        assert_eq!(last.rows.len(), 1);
        assert_eq!(page(&response, None, 7, 2, None).unwrap().next, Some(9));
        assert!(page(&response, None, 7, 2, Some(10)).is_err());
        response.tables[0].rows[0][0] = Some("8".into());
        assert!(page(&response, None, 7, 2, None).is_err());
        response.tables[0].rows[0][0] = Some("7".into());
        response.tables[1].rows[0][0] = Some("bbbb1234567890123456789012345678".into());
        assert!(page(&response, Some(&id), 7, 2, None).is_err());
    }
}
