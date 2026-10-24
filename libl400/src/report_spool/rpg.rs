//! Existing RPG RecordAdapter/Execution contracts feed the same collector.
use super::*;
use l400_rpg_frontend::{Execution, Program, RecordAdapter};
pub struct RpgReportBindings {
    header: Option<RecordAdapter>,
    details: Vec<RecordAdapter>,
}
impl RpgReportBindings {
    pub fn bind(
        program: &Program,
        collector: &ReportCollector<'_>,
        header: Option<&str>,
        details: &[&str],
    ) -> io::Result<Self> {
        if details.len() > 10000 {
            return Err(invalid("Too many RPG report output structures"));
        }
        let detail_bytes = collector.binding(RecordRole::Detail)?.record_len();
        let header_bytes = if header.is_some() {
            collector.binding(RecordRole::Header)?.record_len()
        } else {
            0
        };
        if details
            .len()
            .checked_mul(detail_bytes)
            .and_then(|n| n.checked_add(header_bytes))
            .is_none_or(|n| n > MAX_INPUT)
        {
            return Err(invalid("Encoded RPG report structures exceed4MiB"));
        }
        let header = header
            .map(|name| {
                program
                    .bind_record(name, collector.binding(RecordRole::Header)?)
                    .map_err(invalid)
            })
            .transpose()?;
        let binding = collector.binding(RecordRole::Detail)?;
        let details = details
            .iter()
            .map(|name| program.bind_record(name, binding).map_err(invalid))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Self { header, details })
    }
    /// Collect the declared output structures of one successful execution in
    /// caller-declared order. This is not IBM WRITE or a cataloged printer device.
    pub fn collect(
        &self,
        execution: &Execution,
        collector: &mut ReportCollector<'_>,
    ) -> io::Result<()> {
        let encoded = (|| -> io::Result<Vec<(RecordRole, Vec<u8>)>> {
            let mut output = vec![];
            if let Some(binding) = &self.header {
                output.push((
                    RecordRole::Header,
                    execution.encode_record(binding).map_err(invalid)?,
                ));
            }
            for binding in &self.details {
                output.push((
                    RecordRole::Detail,
                    execution.encode_record(binding).map_err(invalid)?,
                ));
            }
            Ok(output)
        })();
        let encoded = match encoded {
            Ok(records) => records,
            Err(error) => return collector.fail(error),
        };
        for (role, bytes) in encoded {
            collector.push(role, &bytes)?;
        }
        Ok(())
    }
}
