//! Typed RPG binding of the established DDS response, without an EXFMT runtime.
use crate::{Diagnostic, Execution, Program, RecordAdapter, Span, fail};
use l400_format_bindings::{Kind, RecordBinding, ResponseBinding};
use l400_prtf::Values;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSelection {
    None,
    Selected,
    Index(usize),
}
#[derive(Debug, Clone)]
pub struct ResponseAdapter {
    pub(crate) binding: ResponseBinding,
    pub(crate) control: RecordAdapter,
    pub(crate) main: RecordAdapter,
    pub(crate) row: Option<RecordAdapter>,
}
impl ResponseAdapter {
    pub fn binding(&self) -> &ResponseBinding {
        &self.binding
    }
    pub fn control(&self) -> &RecordAdapter {
        &self.control
    }
    pub fn main(&self) -> &RecordAdapter {
        &self.main
    }
    pub fn row(&self) -> Option<&RecordAdapter> {
        self.row.as_ref()
    }
    pub(crate) fn check(&self, program: &Program) -> Result<(), Diagnostic> {
        for adapter in [&self.control, &self.main]
            .into_iter()
            .chain(self.row.iter())
        {
            adapter.check(&program.symbols)?;
        }
        Ok(())
    }
    /// Complete validation precedes building inputs or executing any RPG body.
    pub fn inputs(
        &self,
        wire: &[u8],
        selection: RowSelection,
    ) -> Result<BTreeMap<String, String>, Diagnostic> {
        let error = |e| fail(Span::START, format!("DDS response: {e}"));
        let response = self.binding.decode(wire).map_err(error)?;
        self.inputs_decoded(&response, selection)
    }
    pub(crate) fn inputs_decoded(
        &self,
        response: &l400_format_bindings::response::FunctionResponse,
        selection: RowSelection,
    ) -> Result<BTreeMap<String, String>, Diagnostic> {
        let error = |e| fail(Span::START, format!("DDS response: {e}"));
        let data = response.data.as_ref();
        let rows = data.map_or(&[][..], |d| d.rows.as_slice());
        let selected = data
            .and_then(|d| d.selected_id.as_ref())
            .and_then(|id| rows.iter().position(|r| &r.id == id));
        let index = match selection {
            RowSelection::None => None,
            RowSelection::Selected => selected,
            RowSelection::Index(index) => {
                if self.row.is_none() || data.is_none() || index >= rows.len() {
                    return Err(fail(Span::START, "Requested DDS row is not available"));
                }
                Some(index)
            }
        };
        let values = Values::from([
            ("KEY".into(), response.key.number.to_string()),
            (
                "KIND".into(),
                if response.key.kind == l400_format_bindings::response::FunctionKind::Command {
                    "1"
                } else {
                    "2"
                }
                .into(),
            ),
            (
                "INDICATOR".into(),
                response.key.indicator.unwrap_or(0).to_string(),
            ),
            (
                "HASDATA".into(),
                if data.is_some() { "1" } else { "0" }.into(),
            ),
            ("ROWCOUNT".into(), rows.len().to_string()),
            ("SELECTED".into(), selected.unwrap_or(65535).to_string()),
            ("ROWINDEX".into(), index.unwrap_or(65535).to_string()),
            (
                "ROWID".into(),
                index.map_or(String::new(), |i| rows[i].id.clone()),
            ),
        ]);
        let mut result = BTreeMap::new();
        let mut add = |adapter: &RecordAdapter, values: &Values| -> Result<(), Diagnostic> {
            // Reuse the exact record codec, including field set/type checks.
            adapter.binding().encode(values).map_err(error)?;
            for (name, value) in values {
                result.insert(format!("{}.{name}", adapter.structure()), value.clone());
            }
            Ok(())
        };
        add(&self.control, &values)?;
        if let Some(data) = data {
            add(&self.main, &data.values)?;
        }
        if let Some(index) = index {
            add(
                self.row.as_ref().expect("row layout validated"),
                &rows[index].values,
            )?;
        }
        Ok(result)
    }
}
impl Program {
    pub fn bind_response(
        &self,
        binding: &ResponseBinding,
        control: &str,
        main: &str,
        row: Option<&str>,
    ) -> Result<ResponseAdapter, Diagnostic> {
        if !self.files.is_empty() || !crate::sql::instructions(self).is_empty() {
            return Err(fail(
                Span::START,
                "DDS response binding currently supports pure RPG, without SQL/file I/O",
            ));
        }
        let control = self.bind_record(control, &control_binding()?)?;
        let main = self.bind_record(main, binding.main())?;
        let row = match (row, binding.row()) {
            (Some(name), Some(record)) => Some(self.bind_record(name, record)?),
            (None, None) => None,
            _ => {
                return Err(fail(
                    Span::START,
                    "RPG row DS and DDS row layout must both be present or absent",
                ));
            }
        };
        if control.structure() == main.structure()
            || row.as_ref().is_some_and(|r| {
                r.structure() == main.structure() || r.structure() == control.structure()
            })
        {
            return Err(fail(
                Span::START,
                "DDS control, main and row DS must be distinct",
            ));
        }
        Ok(ResponseAdapter {
            binding: binding.clone(),
            control,
            main,
            row,
        })
    }
    pub fn execute_response(
        &self,
        adapter: &ResponseAdapter,
        wire: &[u8],
        selection: RowSelection,
    ) -> Result<Execution, Diagnostic> {
        adapter.check(self)?;
        self.execute(&adapter.inputs(wire, selection)?)
    }
}
fn control_binding() -> Result<RecordBinding, Diagnostic> {
    RecordBinding::compile(
        Kind::Display,
        include_str!("response_control.dds"),
        "RESPONSE",
    )
    .map_err(|e| fail(Span::START, e.to_string()))
}
