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
        if self.definition_digest != printer.digest {
            return Err(invalid("Prepared report uses a different PRTF definition"));
        }
        self.submit_with(outq, key, name, |args| {
            let mut fields = vec![
                format!("PRTF({})", crate::cl::quote_value(&printer.name)),
                format!("OBJID({})", crate::cl::quote_value(&printer.id)),
                format!("DIGEST({})", crate::cl::quote_value(&printer.digest)),
            ];
            fields.extend_from_slice(args);
            send(&fields)
        })
    }
}
