//! Canonical catalog snapshot and same-session PRTF revalidation at admission.
use super::*;
pub struct CatalogedPrinter {
    model: CompiledFile,
    name: String,
    id: String,
    digest: String,
}
impl CatalogedPrinter {
    pub fn resolve(session: &mut RuntimeSession, spec: &str) -> io::Result<Self> {
        Self::resolve_with(spec, |args| session.structured("L400DSPPRT", args))
    }
    pub fn model(&self) -> &CompiledFile {
        &self.model
    }
    /// Core of a report program's in-process native entry, using the reviewed
    /// PRTF snapshot and the existing C/COBOL borrowed-record ABI. Validates the
    /// complete structural plan BEFORE invoking the producer. A known producer,
    /// record or rendering error returns no prepared output; no submission occurs.
    ///
    /// `entry` receives the address of a borrowed context pointer, as declared in
    /// l400_prtf_records_v1.h. Native calls must obey its same-thread/non-retention
    /// contract. Caller owns language runtime initialization and cleanup; cleanup
    /// which needs the borrowed scope belongs inside this closure. This is not an
    /// installed main, context registration, Worker/CALL or a new job capability.
    pub fn run_native(
        &self,
        plan: &ReportPlan,
        entry: impl FnOnce(*const *const NativeContext) -> i32,
    ) -> io::Result<PreparedReport> {
        let mut collector = ReportCollector::new(&self.model, plan)?;
        collector.with_native(|context| entry(&context))?;
        collector.finish()
    }
    pub(crate) fn resolve_with(
        spec: &str,
        send: impl FnOnce(&[String]) -> io::Result<Response>,
    ) -> io::Result<Self> {
        let response = send(&[format!("PRTF({})", crate::cl::quote_value(spec))])?;
        if !response.succeeded() || response.tables.len() != 1 {
            return Err(invalid("PRTF snapshot unavailable"));
        }
        let table = &response.tables[0];
        if table.columns != ["PRTF", "OBJID", "SHA256", "MANIFEST"]
            || table.rows.len() != 1
            || table.rows[0].len() != 4
        {
            return Err(invalid("Invalid PRTF snapshot"));
        }
        let get = |i: usize| {
            table.rows[0][i]
                .as_deref()
                .ok_or_else(|| invalid("Missing PRTF snapshot field"))
        };
        let manifest = get(3)?.as_bytes();
        let model = CompiledFile::from_manifest(manifest).map_err(invalid)?;
        // Match the same trimmed, ASCII case-insensitive reference accepted by
        // the object resolver. An unqualified request leaves library selection
        // with the existing caller LIBL; it still fixes the object name.
        let requested = spec.trim();
        let matches_requested = match requested.split_once('/') {
            Some((library, object)) => {
                model.file().library().eq_ignore_ascii_case(library.trim())
                    && model.file().object().eq_ignore_ascii_case(object.trim())
            }
            None => model.file().object().eq_ignore_ascii_case(requested),
        };
        if !matches_requested {
            return Err(invalid("PRTF snapshot does not match the requested file"));
        }
        if model.printer().is_none()
            || model.file().to_string() != get(0)?
            || !token(get(1)?)
            || crate::spool::digest(manifest) != get(2)?
        {
            return Err(invalid("PRTF snapshot identity/content mismatch"));
        }
        Ok(Self {
            model,
            name: get(0)?.into(),
            id: get(1)?.into(),
            digest: get(2)?.into(),
        })
    }
}
impl PreparedReport {
    pub fn submit_cataloged(
        &mut self,
        session: &mut RuntimeSession,
        printer: &CatalogedPrinter,
        outq: &str,
        key: &str,
        name: &str,
    ) -> io::Result<SpoolReceipt> {
        self.submit_cataloged_with(printer, outq, key, name, |args| {
            session.structured("L400PRTF", args)
        })
    }
    pub(crate) fn submit_cataloged_with(
        &mut self,
        printer: &CatalogedPrinter,
        outq: &str,
        key: &str,
        name: &str,
        send: impl FnOnce(&[String]) -> io::Result<Response>,
    ) -> io::Result<SpoolReceipt> {
        let fields = self.catalog_args(printer, outq, key, name)?;
        let response = send(&fields).map_err(|_| unconfirmed())?;
        self.receipt(response, outq, name, |_, _| Err(unconfirmed()))
    }
    pub(super) fn catalog_args(
        &mut self,
        printer: &CatalogedPrinter,
        outq: &str,
        key: &str,
        name: &str,
    ) -> io::Result<Vec<String>> {
        if self.definition_digest != printer.digest {
            return Err(invalid("Prepared report uses a different PRTF definition"));
        }
        let mut fields = vec![
            format!("PRTF({})", crate::cl::quote_value(&printer.name)),
            format!("OBJID({})", crate::cl::quote_value(&printer.id)),
            format!("DIGEST({})", crate::cl::quote_value(&printer.digest)),
        ];
        fields.extend(self.arguments(outq, key, name)?);
        Ok(fields)
    }
}

#[cfg(test)]
mod tests;
