//! Source record observations. Plain content stays UTF8; dates never come from mtime.
use crate::service::ResultTable;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io,
    time::{SystemTime, UNIX_EPOCH},
};
pub(crate) const ATTRIBUTE: &str = "user.l400.source.records";
pub(crate) const MAX_BYTES: usize = 16384;
const MAGIC: &[u8; 8] = b"L4SRC1\0\0";
const HEADER: usize = 44;
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Records {
    dates: Vec<Option<u32>>,
}
fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
fn valid_date(value: u32) -> bool {
    let (year, month, day) = (value / 10000, value / 100 % 100, value % 100);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    (1970..=9999).contains(&year) && day > 0 && day <= days
}
pub(crate) fn utc_today() -> io::Result<u32> {
    let seconds: libc::time_t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| invalid("Clock predates supported source dates"))?
        .as_secs()
        .try_into()
        .map_err(|_| invalid("Clock exceeds supported source dates"))?;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    // gmtime_r uses UTC without changing process/host timezone state.
    if unsafe { libc::gmtime_r(&seconds, tm.as_mut_ptr()) }.is_null() {
        return Err(invalid("UTC date unavailable"));
    }
    let tm = unsafe { tm.assume_init() };
    let year = i64::from(tm.tm_year) + 1900;
    if !(1970..=9999).contains(&year) {
        return Err(invalid("Clock exceeds supported source dates"));
    }
    let date = year as u32 * 10000
        + u32::try_from(tm.tm_mon + 1).unwrap_or(0) * 100
        + u32::try_from(tm.tm_mday).unwrap_or(0);
    if !valid_date(date) {
        return Err(invalid("Clock exceeds supported source dates"));
    }
    Ok(date)
}
impl Records {
    pub(crate) fn unknown(content: &str) -> Self {
        Self {
            dates: vec![None; content.split('\n').count()],
        }
    }
    pub(crate) fn decode(content: &str, bytes: &[u8]) -> io::Result<Self> {
        if content.len() > 65536
            || content.contains('\0')
            || bytes.len() < HEADER + 8
            || bytes.len() > MAX_BYTES
            || !bytes.starts_with(MAGIC)
            || !(bytes.len() - HEADER).is_multiple_of(8)
        {
            return Err(invalid("Invalid source record format/version/size"));
        }
        if bytes[8..40] != Sha256::digest(content.as_bytes())[..] {
            return Err(invalid("Source record content hash differs"));
        }
        let count = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
        if count != content.split('\n').count() || count > 65537 {
            return Err(invalid("Source record count differs"));
        }
        let mut dates = Vec::with_capacity(count);
        let mut previous = None;
        for row in bytes[HEADER..].as_chunks::<8>().0 {
            let length = u32::from_le_bytes(row[..4].try_into().unwrap()) as usize;
            let raw = u32::from_le_bytes(row[4..].try_into().unwrap());
            if length == 0
                || length > count - dates.len()
                || previous == Some(raw)
                || (raw != 0 && !valid_date(raw))
            {
                return Err(invalid("Invalid or noncanonical source date run"));
            }
            dates.resize(
                dates.len() + length,
                if raw == 0 { None } else { Some(raw) },
            );
            previous = Some(raw);
        }
        if dates.len() != count {
            return Err(invalid("Incomplete source record dates"));
        }
        Ok(Self { dates })
    }
    pub(crate) fn encode(&self, content: &str) -> io::Result<Vec<u8>> {
        if content.len() > 65536
            || content.contains('\0')
            || self.dates.len() != content.split('\n').count()
            || self.dates.len() > 65537
            || self.dates.iter().flatten().any(|d| !valid_date(*d))
        {
            return Err(invalid("Source record dates/count invalid"));
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&Sha256::digest(content.as_bytes()));
        bytes.extend_from_slice(&(self.dates.len() as u32).to_le_bytes());
        for (from, to, date) in self.spans() {
            if bytes.len() + 8 > MAX_BYTES {
                return Err(invalid(
                    "Source date run budget exceeds 16384 bytes; previous generation preserved",
                ));
            }
            bytes.extend_from_slice(&((to - from + 1) as u32).to_le_bytes());
            bytes.extend_from_slice(&date.unwrap_or(0).to_le_bytes());
        }
        Ok(bytes)
    }
    pub(crate) fn updated(&self, old: &str, next: &str, today: u32) -> io::Result<Self> {
        if !valid_date(today) || self.dates.len() != old.split('\n').count() {
            return Err(invalid("Source date update inputs invalid"));
        }
        let old: Vec<_> = old.split('\n').collect();
        let next: Vec<_> = next.split('\n').collect();
        let mut dates = vec![None; next.len()];
        let mut start = 0;
        while start < old.len().min(next.len()) && old[start] == next[start] {
            dates[start] = self.dates[start];
            start += 1;
        }
        let (mut old_end, mut new_end) = (old.len(), next.len());
        while old_end > start && new_end > start && old[old_end - 1] == next[new_end - 1] {
            old_end -= 1;
            new_end -= 1;
            dates[new_end] = self.dates[old_end];
        }
        let mut old_rows = BTreeMap::new();
        let mut new_counts = BTreeMap::new();
        for (i, line) in old.iter().enumerate().take(old_end).skip(start) {
            let entry = old_rows.entry(*line).or_insert((0usize, i));
            entry.0 += 1;
        }
        for line in &next[start..new_end] {
            *new_counts.entry(*line).or_insert(0usize) += 1;
        }
        for i in start..new_end {
            dates[i] = match old_rows.get(next[i]) {
                Some((1, index)) if new_counts[next[i]] == 1 => self.dates[*index],
                Some(_) => None, // Repeated unmatched content has ambiguous history.
                None => Some(today),
            };
        }
        let result = Self { dates };
        result.encode(&next.join("\n"))?;
        Ok(result)
    }
    pub(crate) fn copied(
        source: &str,
        source_records: Option<&Self>,
        previous: Option<(&str, Option<&Self>)>,
        append: bool,
    ) -> Self {
        let source_records = source_records
            .cloned()
            .unwrap_or_else(|| Self::unknown(source));
        if !append {
            return source_records;
        }
        let Some((prefix, records)) = previous else {
            return source_records;
        };
        let mut records = records.cloned().unwrap_or_else(|| Self::unknown(prefix));
        if source.is_empty() {
            return records;
        }
        if prefix.is_empty() {
            return source_records;
        }
        if prefix.ends_with('\n') {
            records.dates.pop();
        }
        records.dates.extend(source_records.dates);
        records
    }
    fn spans(&self) -> Vec<(usize, usize, Option<u32>)> {
        let mut result = Vec::new();
        let mut start = 0;
        for end in 1..=self.dates.len() {
            if end == self.dates.len() || self.dates[end] != self.dates[start] {
                result.push((start + 1, end, self.dates[start]));
                start = end;
            }
        }
        result
    }
    pub(crate) fn tables(&self, tracked: bool) -> Vec<ResultTable> {
        vec![
            ResultTable {
                columns: [
                    "RECORD_FORMAT",
                    "TRACKING",
                    "RECORD_COUNT",
                    "SEQUENCE_POLICY",
                    "DATE_ZONE",
                ]
                .map(str::to_string)
                .to_vec(),
                rows: vec![vec![
                    Some(if tracked { "L4SRC1" } else { "LEGACY_UTF8" }.into()),
                    Some(if tracked { "TRACKED" } else { "LEGACY_UNKNOWN" }.into()),
                    Some(self.dates.len().to_string()),
                    Some("ORDINAL_1_BASED".into()),
                    Some("UTC".into()),
                ]],
            },
            ResultTable {
                columns: ["FROM_SEQUENCE", "TO_SEQUENCE", "CHANGE_DATE"]
                    .map(str::to_string)
                    .to_vec(),
                rows: self
                    .spans()
                    .into_iter()
                    .map(|(from, to, date)| {
                        vec![
                            Some(from.to_string()),
                            Some(to.to_string()),
                            date.map(|d| {
                                format!("{:04}-{:02}-{:02}", d / 10000, d / 100 % 100, d % 100)
                            }),
                        ]
                    })
                    .collect(),
            },
        ]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_dates_bind_exact_utf8_and_trailing_empty_rows() {
        let content = "á\n\nlast\n";
        let records = Records {
            dates: vec![Some(20240229), None, Some(20261020), None],
        };
        let bytes = records.encode(content).unwrap();
        assert_eq!(Records::decode(content, &bytes).unwrap(), records);
        assert!(Records::decode("a\n\nlast\n", &bytes).is_err());
        assert_eq!(
            records.tables(true)[1].rows[3],
            [Some("4".into()), Some("4".into()), None]
        );
        for bad in [19691231, 20230229, 20261301, 20260001, 20260431, 100000101] {
            assert!(!valid_date(bad), "{bad}");
        }
        assert!(valid_date(20000229));
        assert!(!valid_date(21000229));
        assert!(valid_date(19700101));
    }
    #[test]
    fn malformed_version_runs_counts_dates_and_budget_are_not_adopted() {
        let content = "a\nb";
        let good = Records {
            dates: vec![None, Some(20261020)],
        }
        .encode(content)
        .unwrap();
        for offset in [0, 8, 40, 44, 48, 52, 56] {
            let mut bad = good.clone();
            bad[offset] ^= 255;
            assert!(Records::decode(content, &bad).is_err(), "offset{offset}");
        }
        for size in [0, 43, 44, 51, good.len() - 1] {
            assert!(Records::decode(content, &good[..size]).is_err());
        }
        let mut duplicate = Records::unknown(content).encode(content).unwrap();
        duplicate[44..48].copy_from_slice(&1u32.to_le_bytes());
        duplicate.extend_from_slice(&1u32.to_le_bytes());
        duplicate.extend_from_slice(&0u32.to_le_bytes());
        assert!(Records::decode(content, &duplicate).is_err());
        let content = "\n".repeat(65536);
        assert!(Records::unknown(&content).encode(&content).unwrap().len() < 60);
        let alternating = Records {
            dates: (0..65537).map(|i| Some(20261019 + i % 2)).collect(),
        };
        assert!(alternating.encode(&content).is_err());
    }
    #[test]
    fn edits_preserve_unambiguous_content_and_never_guess_duplicate_history() {
        let old = "prefix\na\nb\na\nsuffix";
        let r = Records {
            dates: vec![
                None,
                Some(20261016),
                Some(20261017),
                Some(20261018),
                Some(20261019),
            ],
        };
        assert_eq!(r.updated(old, old, 20261020).unwrap(), r);
        let changed = r
            .updated(old, "prefix\nb\na\nx\na\nz\nsuffix", 20261020)
            .unwrap();
        assert_eq!(
            changed.dates,
            [
                None,
                Some(20261017),
                None,
                Some(20261020),
                None,
                Some(20261020),
                Some(20261019)
            ]
        );
        let moved = Records {
            dates: vec![Some(20261017), Some(20261018)],
        }
        .updated("one\ntwo", "two\none", 20261020)
        .unwrap();
        assert_eq!(moved.dates, [Some(20261018), Some(20261017)]);
    }
    #[test]
    fn explicit_copy_and_append_keep_origin_unknowns_and_boundary_rows() {
        let source = Records {
            dates: vec![Some(20261018), None],
        };
        let prefix = Records {
            dates: vec![Some(20261017), None],
        };
        let joined = Records::copied("b\n", Some(&source), Some(("a\n", Some(&prefix))), true);
        assert_eq!(joined.dates, [Some(20261017), Some(20261018), None]);
        assert!(joined.encode("a\nb\n").is_ok());
        assert_eq!(
            Records::copied("b\n", None, None, false).dates,
            [None, None]
        );
        assert_eq!(
            Records::copied("", None, Some(("a\n", Some(&prefix))), true),
            prefix
        );
        let joined = Records::copied("b\n", Some(&source), Some(("a", None)), true);
        assert_eq!(joined.dates, [None, Some(20261018), None]);
        assert!(joined.encode("a\nb\n").is_ok());
    }
    #[test]
    fn max_date_response_fits_transport_even_with_max_source_content() {
        let mut content = (0..2000).map(|_| "x\n").collect::<String>();
        content.push_str(&"x".repeat(65536 - content.len()));
        let r = Records {
            dates: (0..2001).map(|i| Some(20261019 + i % 2)).collect(),
        };
        assert!(r.encode(&content).is_ok());
        let mut tables = vec![ResultTable {
            columns: vec!["CONTENT".into()],
            rows: vec![vec![Some(content)]],
        }];
        tables.extend(r.tables(true));
        let response = crate::service::Response {
            version: 1,
            code: "CPF0000".into(),
            message: tables
                .iter()
                .map(ResultTable::display)
                .collect::<Vec<_>>()
                .join("\n"),
            session: None,
            tables,
        };
        assert!(serde_json::to_vec(&response).unwrap().len() < crate::service::MAX_FRAME);
    }
    #[test]
    fn utc_clock_and_maximum_newline_member_remain_bounded() {
        assert!(valid_date(utc_today().unwrap()));
        let content = "\n".repeat(65536);
        let r = Records::unknown("")
            .updated("", &content, 20261020)
            .unwrap();
        assert_eq!(r.dates.len(), 65537);
        assert_eq!(
            Records::decode(&content, &r.encode(&content).unwrap()).unwrap(),
            r
        );
    }
}
