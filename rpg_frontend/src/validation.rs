//! Independent application validation of CF candidates, not an EXFMT/CALL runtime.
use crate::{
    Diagnostic, Program, RecordAdapter, Span, fail,
    response::{ResponseAdapter, RowSelection},
};
use l400_format_bindings::{
    ValidationBinding,
    response::validation::{DisplayError, MAIN_CONTEXT, Outcome, Session},
};
#[derive(Debug, Clone)]
pub struct ValidationAdapter {
    response: ResponseAdapter,
    output: RecordAdapter,
    binding: ValidationBinding,
}
impl ValidationAdapter {
    pub fn response(&self) -> &ResponseAdapter {
        &self.response
    }
    pub fn binding(&self) -> &ValidationBinding {
        &self.binding
    }
    pub(crate) fn check(&self, program: &Program) -> Result<(), Diagnostic> {
        self.response.check(program)?;
        self.output.check(&program.symbols)
    }
    pub(crate) fn function_with(
        &self,
        session: &mut Session<'_>,
        number: u8,
        mut execute: impl FnMut(
            &std::collections::BTreeMap<String, String>,
        ) -> Result<crate::Execution, Diagnostic>,
    ) -> Result<Outcome, DisplayError> {
        // Decode once for all contexts; the SDK keeps this candidate immutable.
        let mut decoded = None;
        self.binding
            .function_with(session, number, |wire, context| {
                if decoded.is_none() {
                    decoded = Some(self.binding.response().decode(wire)?);
                }
                let select = if context == MAIN_CONTEXT {
                    RowSelection::None
                } else {
                    RowSelection::Index(context as usize)
                };
                let error = |e: Diagnostic| l400_format_bindings::BindingError {
                    status: l400_format_bindings::Status::InvalidRecord,
                    field: None,
                    message: e.to_string(),
                };
                let inputs = self
                    .response
                    .inputs_decoded(decoded.as_ref().unwrap(), select)
                    .map_err(error)?;
                execute(&inputs)
                    .map_err(error)?
                    .encode_record(&self.output)
                    .map_err(error)
            })
    }
}
impl Program {
    pub fn bind_validation(
        &self,
        response: &ResponseAdapter,
        output: &str,
    ) -> Result<ValidationAdapter, Diagnostic> {
        response.check(self)?;
        if [&response.control, &response.main]
            .into_iter()
            .chain(response.row.iter())
            .any(|r| r.structure().eq_ignore_ascii_case(output))
        {
            return Err(fail(
                Span::START,
                "Validation output must be distinct from candidate DS",
            ));
        }
        let binding = ValidationBinding::new(response.binding());
        let output = self.bind_record(output, binding.verdict())?;
        Ok(ValidationAdapter {
            response: response.clone(),
            output,
            binding,
        })
    }
    pub fn validate_function(
        &self,
        adapter: &ValidationAdapter,
        session: &mut Session<'_>,
        number: u8,
    ) -> Result<Outcome, DisplayError> {
        adapter
            .check(self)
            .map_err(|e| DisplayError(e.to_string()))?;
        adapter.function_with(session, number, |inputs| self.execute(inputs))
    }
}
