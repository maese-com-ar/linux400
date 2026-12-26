//! Typed PRTF buffers -> real report -> existing authenticated spool command.
//! No catalog publication, writer, job, history or recovery implementation.
use crate::{
    service::{Response, RuntimeSession},
    spool::{QueueRef, State},
};
mod catalog;
pub mod program;
pub use catalog::CatalogedPrinter;
mod collector;
mod rpg;
pub use collector::{NativeContext, RecordRole, ReportCollector};
pub use l400_format_file::{CompiledFile, FileName, Kind};
pub use l400_prtf::{PageSize, ReportPlan, SumBinding, Values};
pub use rpg::RpgReportBindings;
use std::io;

const MAX_INPUT: usize = 4 * 1024 * 1024;
const MAX_PAYLOAD: usize = 65536;
fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}
fn unconfirmed() -> io::Error {
    io::Error::other(
        "Spool submission outcome unconfirmed; inspect the existing queue/key before any explicit new attempt; no automatic replay",
    )
}
fn token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 128 && value.bytes().all(|b| b.is_ascii_graphic())
}
fn positive(value: &str) -> io::Result<u64> {
    let n = value.parse::<u64>().map_err(|_| unconfirmed())?;
    if n == 0 || n.to_string() != value {
        return Err(unconfirmed());
    }
    Ok(n)
}

/// Owns a completely rendered bounded payload. A submission consumes its single
/// attempt even if transport/receipt is uncertain; it never reconnects or retries.
#[derive(Debug)]
pub struct PreparedReport {
    payload: String,
    definition_digest: String,
    digest: String,
    pages: usize,
    rows: usize,
    totals: Values,
    attempted: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoolReceipt {
    pub number: u64,
    pub uid: u32,
    pub profile: String,
    pub job: Option<u64>,
    pub session: crate::scheduler::SessionId,
    pub queue: QueueRef,
    pub state: State,
    pub bytes: usize,
    pub digest: String,
}
impl PreparedReport {
    /// The caller supplies a real compiled PRTF and L400TXT1 records. No record
    /// is printed/submitted until EVERY buffer, total, page and limit is valid.
    pub fn prepare(
        file: &CompiledFile,
        plan: &ReportPlan,
        header: Option<&[u8]>,
        records: &[Vec<u8>],
    ) -> io::Result<Self> {
        let printer = file
            .printer()
            .ok_or_else(|| invalid("A compiled PRTF is required"))?;
        if records.len() > 10000 {
            return Err(invalid("Report exceeds10000 detail records"));
        }
        records
            .iter()
            .try_fold(header.map_or(0, <[u8]>::len), |total, row| {
                total
                    .checked_add(row.len())
                    .filter(|n| *n <= MAX_INPUT)
                    .ok_or_else(|| invalid("Encoded report inputs exceed4MiB"))
            })?;
        if header.is_some_and(|h| h.len() > MAX_INPUT) {
            return Err(invalid("Encoded report inputs exceed4MiB"));
        }
        let binding = |format: &str| {
            file.records()
                .get(format)
                .ok_or_else(|| invalid(format!("Unknown PRTF format {format}")))
        };
        let common = match (&plan.header, header) {
            (Some(name), Some(bytes)) => binding(name)?.decode(bytes).map_err(invalid)?,
            (None, None) => Values::new(),
            _ => {
                return Err(invalid(
                    "Header buffer must match the explicit report header",
                ));
            }
        };
        let detail = binding(&plan.detail)?;
        let rows = records
            .iter()
            .enumerate()
            .map(|(index, bytes)| {
                detail
                    .decode(bytes)
                    .map_err(|e| invalid(format!("Detail record {}: {e}", index + 1)))
            })
            .collect::<io::Result<Vec<_>>>()?;
        let report = l400_prtf::render(printer, plan, &common, &rows).map_err(invalid)?;
        let payload = report.text();
        if payload.is_empty() || payload.len() > MAX_PAYLOAD {
            return Err(invalid(
                "Rendered report exceeds1..65536 spool bytes; no truncation or partial submission",
            ));
        }
        Ok(Self {
            definition_digest: crate::spool::digest(&file.manifest()),
            digest: crate::spool::digest(payload.as_bytes()),
            payload,
            pages: report.pages.len(),
            rows: report.row_count,
            totals: report.totals,
            attempted: false,
        })
    }
    pub fn text(&self) -> &str {
        &self.payload
    }
    pub fn page_count(&self) -> usize {
        self.pages
    }
    pub fn row_count(&self) -> usize {
        self.rows
    }
    pub fn totals(&self) -> &Values {
        &self.totals
    }
    pub fn attempted(&self) -> bool {
        self.attempted
    }
    /// Uses the caller-owned session, preserving its authenticated job context.
    /// No endpoint discovery, session creation, fallback or automatic retry.
    pub fn submit(
        &mut self,
        session: &mut RuntimeSession,
        outq: &str,
        key: &str,
        name: &str,
    ) -> io::Result<SpoolReceipt> {
        self.submit_with(outq, key, name, |args| {
            session.structured("L400SPOOL", args)
        })
    }
    pub(crate) fn submit_with(
        &mut self,
        outq: &str,
        key: &str,
        name: &str,
        send: impl FnOnce(&[String]) -> io::Result<Response>,
    ) -> io::Result<SpoolReceipt> {
        let args = self.arguments(outq, key, name)?;
        let response = send(&args).map_err(|_| unconfirmed())?;
        self.receipt(response, outq, name, |_, _| Err(unconfirmed()))
    }
    fn arguments(&mut self, outq: &str, key: &str, name: &str) -> io::Result<Vec<String>> {
        if self.attempted {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Report submission already attempted; no implicit retry",
            ));
        }
        let outq = outq.to_ascii_uppercase();
        let (library, queue) = outq
            .split_once('/')
            .ok_or_else(|| invalid("Explicit library/OUTQ required"))?;
        for value in [library, queue, name] {
            crate::object::validate_object_name(value).map_err(invalid)?;
        }
        if !token(key) {
            return Err(invalid("Spool key requires 1..128 printable ASCII bytes"));
        }
        let args = vec![
            format!("OUTQ({})", crate::cl::quote_value(&outq)),
            format!("KEY({})", crate::cl::quote_value(key)),
            format!("NAME({})", crate::cl::quote_value(name)),
            format!("TEXT({})", crate::cl::quote_value(&self.payload)),
        ];
        crate::cl::validate_arguments(&args).map_err(invalid)?;
        self.attempted = true;
        Ok(args)
    }
    fn receipt(
        &self,
        response: Response,
        outq: &str,
        name: &str,
        review: impl FnOnce(&SpoolReceipt, &crate::service::SessionInfo) -> io::Result<()>,
    ) -> io::Result<SpoolReceipt> {
        let outq = outq.to_ascii_uppercase();
        const COLUMNS: [&str; 11] = [
            "NUMBER",
            "NAME",
            "UID",
            "USER",
            "JOB",
            "SESSION_ID",
            "OUTQ",
            "QUEUE_ID",
            "STATE",
            "BYTES",
            "SHA256",
        ];
        if !response.succeeded() || response.tables.len() != 1 {
            return Err(unconfirmed());
        }
        let table = &response.tables[0];
        if table.columns.iter().map(String::as_str).ne(COLUMNS)
            || table.rows.len() != 1
            || table.rows[0].len() != COLUMNS.len()
        {
            return Err(unconfirmed());
        }
        let row = &table.rows[0];
        let get = |i: usize| row[i].as_deref().ok_or_else(unconfirmed);
        let number = positive(get(0)?)?;
        let uid = get(2)?.parse::<u32>().map_err(|_| unconfirmed())?;
        if get(1)? != name
            || uid.to_string() != get(2)?
            || get(6)? != outq
            || !token(get(7)?)
            || get(10)? != self.digest
        {
            return Err(unconfirmed());
        }
        let profile = get(3)?.to_string();
        crate::object::validate_object_name(&profile).map_err(|_| unconfirmed())?;
        let session = crate::scheduler::SessionId::try_from(get(5)?.to_string())
            .map_err(|_| unconfirmed())?;
        if response
            .session
            .as_ref()
            .is_some_and(|s| s.uid != uid || s.profile != profile)
        {
            return Err(unconfirmed());
        }
        let job = row[4].as_deref().map(positive).transpose()?;
        let bytes = get(9)?.parse::<usize>().map_err(|_| unconfirmed())?;
        if bytes != self.payload.len() || bytes.to_string() != get(9)? {
            return Err(unconfirmed());
        }
        // A reused key may refer to an advanced/moved/retired file. Such a reply
        // is not a fresh admission confirmation; it requires explicit review.
        let state = match get(8)? {
            "Ready" => State::Ready,
            "Held" => State::Held,
            _ => return Err(unconfirmed()),
        };
        let (library, queue) = outq.split_once('/').unwrap();
        let receipt = SpoolReceipt {
            number,
            uid,
            profile,
            job,
            session,
            queue: QueueRef {
                library: library.into(),
                name: queue.into(),
                object_id: get(7)?.into(),
            },
            state,
            bytes,
            digest: self.digest.clone(),
        };
        if let Some(caller) = response.session.as_ref()
            && caller.job_id != receipt.session.as_str()
        {
            review(&receipt, caller).map_err(|_| unconfirmed())?;
        }
        Ok(receipt)
    }
}

#[cfg(test)]
pub(crate) mod tests;
