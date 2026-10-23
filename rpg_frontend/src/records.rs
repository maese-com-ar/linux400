use crate::{Diagnostic, Execution, Program, Span, Symbol, Type, fail, normalize};
use l400_format_bindings::RecordBinding;
use l400_prtf::{DataType, DecimalType, Values};
use std::collections::{BTreeMap, BTreeSet};

/// Structural binding to one qualified DS, not a native/ILE memory layout.
#[derive(Debug, Clone)]
pub struct RecordAdapter {
    structure: String,
    pub(crate) fields: BTreeMap<String, Type>,
    binding: RecordBinding,
    span: Span,
}
impl RecordAdapter {
    pub fn structure(&self) -> &str {
        &self.structure
    }
    pub fn binding(&self) -> &RecordBinding {
        &self.binding
    }
    pub(crate) fn check(&self, symbols: &BTreeMap<String, Symbol>) -> Result<(), Diagnostic> {
        let prefix = format!("{}.", self.structure);
        let members = symbols
            .iter()
            .filter_map(|(name, s)| {
                name.strip_prefix(&prefix)
                    .map(|field| (field.to_string(), s.kind))
            })
            .collect::<BTreeMap<_, _>>();
        if members != self.fields {
            return Err(fail(
                self.span,
                format!(
                    "{}: DS fields/types do not match the record binding",
                    self.structure
                ),
            ));
        }
        Ok(())
    }
}
impl Program {
    pub fn bind_record(
        &self,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<RecordAdapter, Diagnostic> {
        self.bind_record_in_scope(None, structure, binding)
    }
    pub(crate) fn record_procedure(&self, name: &str) -> Result<&crate::Procedure, Diagnostic> {
        let name = normalize(name)
            .filter(|s| !s.contains('.'))
            .ok_or_else(|| fail(Span::START, "Expected a simple procedure name"))?;
        self.procedures
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| fail(Span::START, format!("Unknown record procedure {name}")))
    }
    pub(crate) fn record_symbols(
        &self,
        procedure: Option<&str>,
    ) -> Result<&BTreeMap<String, Symbol>, Diagnostic> {
        match procedure {
            Some(name) => Ok(&self.record_procedure(name)?.locals),
            None => Ok(&self.symbols),
        }
    }
    pub(crate) fn bind_record_in_scope(
        &self,
        procedure: Option<&str>,
        structure: &str,
        binding: &RecordBinding,
    ) -> Result<RecordAdapter, Diagnostic> {
        let (structures, symbols) = match procedure {
            Some(name) => {
                let p = self.record_procedure(name)?;
                (&p.structures, &p.locals)
            }
            None => (&self.structures, &self.symbols),
        };
        let structure = normalize(structure)
            .filter(|s| !s.contains('.'))
            .ok_or_else(|| fail(Span::START, "Expected a simple DS name"))?;
        let span = *structures
            .get(&structure)
            .ok_or_else(|| fail(Span::START, format!("Unknown qualified DS {structure}")))?;
        let fields = binding
            .fields()
            .iter()
            .map(|field| {
                let kind = match field.kind() {
                    DataType::Character { length } => Type::Character(*length),
                    DataType::Decimal { precision, scale } => Type::Packed(
                        DecimalType::new(*precision, *scale)
                            .map_err(|e| fail(span, e.to_string()))?,
                    ),
                    _ => {
                        return Err(fail(
                            span,
                            "Only named character/decimal fields can be bound",
                        ));
                    }
                };
                Ok((field.name().to_string(), kind))
            })
            .collect::<Result<BTreeMap<_, _>, Diagnostic>>()?;
        let adapter = RecordAdapter {
            structure,
            fields,
            binding: binding.clone(),
            span,
        };
        adapter.check(symbols)?;
        Ok(adapter)
    }
    pub fn execute_records(
        &self,
        records: &[(&RecordAdapter, &[u8])],
    ) -> Result<Execution, Diagnostic> {
        self.execute(&self.record_inputs(records)?)
    }
    pub(crate) fn record_inputs(
        &self,
        records: &[(&RecordAdapter, &[u8])],
    ) -> Result<BTreeMap<String, String>, Diagnostic> {
        if records.len() > 32 {
            return Err(fail(
                Span::START,
                "At most 32 input record bindings are supported",
            ));
        }
        let mut inputs = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for (adapter, bytes) in records {
            adapter.check(&self.symbols)?;
            if !seen.insert(&adapter.structure) {
                return Err(fail(
                    adapter.span,
                    format!("Duplicate input record {}", adapter.structure),
                ));
            }
            let values = adapter
                .binding
                .decode(bytes)
                .map_err(|e| fail(adapter.span, format!("{}: {e}", adapter.structure)))?;
            for (name, text) in values {
                inputs.insert(format!("{}.{name}", adapter.structure), text);
            }
        }
        Ok(inputs)
    }
}
impl Execution {
    pub fn encode_record(&self, adapter: &RecordAdapter) -> Result<Vec<u8>, Diagnostic> {
        adapter.check(&self.symbols)?;
        let values = adapter
            .fields
            .keys()
            .map(|name| {
                self.text(&format!("{}.{name}", adapter.structure))
                    .map(|text| (name.clone(), text))
            })
            .collect::<Result<Values, _>>()?;
        adapter
            .binding
            .encode(&values)
            .map_err(|e| fail(adapter.span, e.to_string()))
    }
}
