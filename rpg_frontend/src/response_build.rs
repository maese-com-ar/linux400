//! Compose the existing record build with a typed DDS response contract.
use crate::{
    Diagnostic, Span, fail,
    record_build::{Binding, Cursor, RecordBuild},
    response::ResponseAdapter,
};
use l400_format_bindings::ResponseBinding;
use l400_format_file::{Catalog, Kind, MAX_MANIFEST_BYTES};
use std::fmt::Write;
#[derive(Debug, Clone)]
pub struct ResponseBuild {
    base: RecordBuild,
    adapter: ResponseAdapter,
    row: Option<(Binding, usize)>,
}
impl ResponseBuild {
    pub fn compile(
        base: RecordBuild,
        control: &str,
        row: Option<(Binding, usize)>,
        catalog: &Catalog,
    ) -> Result<Self, Diagnostic> {
        let base = RecordBuild::from_manifest(&base.manifest(), catalog)?;
        let main = catalog.resolve(&base.input().reference).map_err(error)?;
        if main.file.kind() != Kind::Display {
            return Err(fail(Span::START, "Response main must reference DSPF"));
        }
        if let Some((row, _)) = &row {
            catalog.resolve(&row.reference).map_err(error)?;
            if row.reference.file() != base.input().reference.file()
                || row.reference.kind() != Kind::Display
            {
                return Err(fail(
                    Span::START,
                    "Response row must reference the same DSPF file",
                ));
            }
        }
        let response = ResponseBinding::compile(
            main.file.source(),
            base.input().reference.format(),
            row.as_ref().map(|(r, n)| (r.reference.format(), *n)),
        )
        .map_err(error)?;
        let adapter = base.program().bind_response(
            &response,
            control,
            &base.input().structure,
            row.as_ref().map(|(r, _)| r.structure.as_str()),
        )?;
        let row = row.map(|(mut r, n)| {
            r.structure = adapter.row().unwrap().structure().into();
            (r, n)
        });
        let build = Self { base, adapter, row };
        if build.manifest().len() > MAX_MANIFEST_BYTES {
            return Err(fail(Span::START, "Response build exceeds262144bytes"));
        }
        Ok(build)
    }
    pub fn base(&self) -> &RecordBuild {
        &self.base
    }
    pub fn adapter(&self) -> &ResponseAdapter {
        &self.adapter
    }
    pub fn row(&self) -> Option<&(Binding, usize)> {
        self.row.as_ref()
    }
    pub fn header(&self, prefix: &str) -> Result<String, Diagnostic> {
        self.base
            .program()
            .c_response_header(prefix, &self.adapter, self.base.output_adapter())
    }
    pub fn rust_module(&self, prefix: &str) -> Result<String, Diagnostic> {
        crate::response_c::prefix(prefix)?;
        self.base.program().emit_c_module(prefix)
    }
    pub fn manifest(&self) -> Vec<u8> {
        let mut out = format!(
            "L400RPGRESPONSE1\nCONTROL {}\n",
            self.adapter.control().structure()
        );
        if let Some((row, capacity)) = &self.row {
            let reference = row.reference.manifest();
            writeln!(
                out,
                "ROW {} {} {}",
                row.structure,
                capacity,
                reference.len()
            )
            .unwrap();
            out.push_str(std::str::from_utf8(&reference).unwrap());
        } else {
            out.push_str("ROW NONE\n");
        }
        let contract = self.adapter.binding().contract();
        writeln!(out, "CONTRACT {}", contract.len()).unwrap();
        out.push_str(&contract);
        out.push('\n');
        let base = self.base.manifest();
        writeln!(out, "BASE {}", base.len()).unwrap();
        out.push_str(std::str::from_utf8(&base).unwrap());
        out.push_str("END\n");
        out.into_bytes()
    }
    pub fn from_manifest(bytes: &[u8], catalog: &Catalog) -> Result<Self, Diagnostic> {
        let invalid = || {
            fail(
                Span::START,
                "Invalid/noncanonical response build or changed response contract",
            )
        };
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(invalid());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
        let mut cursor = Cursor { text };
        if cursor.line()? != "L400RPGRESPONSE1" {
            return Err(invalid());
        }
        let control = cursor
            .line()?
            .strip_prefix("CONTROL ")
            .ok_or_else(invalid)?;
        let row = cursor.line()?.split(' ').collect::<Vec<_>>();
        let row = if row == ["ROW", "NONE"] {
            None
        } else {
            if row.len() != 4 || row[0] != "ROW" {
                return Err(invalid());
            }
            let capacity = row[2].parse::<usize>().map_err(|_| invalid())?;
            let size = row[3]
                .parse::<usize>()
                .ok()
                .filter(|n| *n <= MAX_MANIFEST_BYTES)
                .ok_or_else(invalid)?;
            let reference = catalog
                .reference_from_manifest(cursor.take(size)?.as_bytes())
                .map_err(|_| invalid())?;
            Some((
                Binding {
                    structure: row[1].into(),
                    reference,
                },
                capacity,
            ))
        };
        let size = cursor
            .line()?
            .strip_prefix("CONTRACT ")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= MAX_MANIFEST_BYTES)
            .ok_or_else(invalid)?;
        let contract = cursor.take(size)?;
        if cursor.take(1)? != "\n" {
            return Err(invalid());
        }
        let size = cursor
            .line()?
            .strip_prefix("BASE ")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= MAX_MANIFEST_BYTES)
            .ok_or_else(invalid)?;
        let base = RecordBuild::from_manifest(cursor.take(size)?.as_bytes(), catalog)?;
        if cursor.text != "END\n" {
            return Err(invalid());
        }
        let build = Self::compile(base, control, row, catalog)?;
        if build.adapter.binding().contract() != contract || build.manifest() != bytes {
            return Err(invalid());
        }
        Ok(build)
    }
}
fn error(e: impl std::fmt::Display) -> Diagnostic {
    fail(Span::START, format!("DDS response build: {e}"))
}
