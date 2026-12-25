//! Application validation before CF closes, with the existing typed record ABI.
//! One verdict per principal/row context; the complete result is staged locally.
use super::{FunctionResponse, ResponseBinding};
use crate::{BindingError, Kind, RecordBinding, Status, error};
pub use l400_dspf::{DisplayError, FieldError, Outcome, Session, Target};
use l400_prtf::Values;
use std::ffi::c_void;

/// Principal context; row contexts are zero-based indices in the immutable candidate.
pub const MAIN_CONTEXT: u32 = 65535;
pub const VERDICT_SOURCE: &str = include_str!("validation.dds");
/// Synchronous, borrowed ABI. Scalars are BY REFERENCE for C/GnuCOBOL.
/// Status zero means a complete CHECKV1 record was written, not automatic acceptance.
pub type NativeValidator = unsafe extern "C" fn(
    *const u8,
    *const u32,
    *const u32,
    *mut u8,
    *const u32,
    *mut u32,
    *mut c_void,
) -> u32;
#[derive(Debug, Clone)]
pub struct ValidationBinding {
    response: ResponseBinding,
    verdict: RecordBinding,
}
impl ValidationBinding {
    pub fn new(response: &ResponseBinding) -> Self {
        Self {
            response: response.clone(),
            verdict: RecordBinding::compile(Kind::Printer, VERDICT_SOURCE, "CHECKV1")
                .expect("built-in validation record"),
        }
    }
    pub fn response(&self) -> &ResponseBinding {
        &self.response
    }
    /// Generate ordinary C/COBOL record bindings from this exact layout.
    pub fn verdict(&self) -> &RecordBinding {
        &self.verdict
    }
    /// Build an explicit success or one field error. Fixed blank padding plus
    /// explicit lengths preserve trailing message spaces and the 256-byte limit.
    pub fn encode(&self, error: Option<(&str, &str)>) -> Result<Vec<u8>, BindingError> {
        let (field, message) = error.unwrap_or(("", ""));
        if error.is_some()
            && (!name(field)
                || message.is_empty()
                || message.len() > 256
                || !message.bytes().all(|b| (32..=126).contains(&b)))
        {
            return Err(invalid("Invalid validation field/message"));
        }
        let padded = format!("{message:256}");
        self.verdict.encode(&Values::from([
            (
                "REJECT".into(),
                if error.is_some() { "1" } else { "0" }.into(),
            ),
            ("FIELD".into(), format!("{field:10}")),
            ("FIELDLEN".into(), field.len().to_string()),
            ("MESSAGE1".into(), padded[..128].into()),
            ("MESSAGE2".into(), padded[128..].into()),
            ("MSGLEN".into(), message.len().to_string()),
        ]))
    }
    /// Validate the full typed record, lengths, padding and target against the
    /// immutable CF candidate. IDs come from that candidate, never foreign output.
    pub fn decode(
        &self,
        candidate: &[u8],
        context: u32,
        wire: &[u8],
    ) -> Result<Option<FieldError>, BindingError> {
        let candidate = self.response.decode(candidate)?;
        self.decode_for(&candidate, context, wire)
    }
    fn decode_for(
        &self,
        candidate: &FunctionResponse,
        context: u32,
        wire: &[u8],
    ) -> Result<Option<FieldError>, BindingError> {
        let data = candidate
            .data
            .as_ref()
            .ok_or_else(|| invalid("CA has no validation candidate"))?;
        let (record, id) = if context == MAIN_CONTEXT {
            (&self.response.main, None)
        } else {
            let row = data
                .rows
                .get(context as usize)
                .ok_or_else(|| invalid("Unknown validation row"))?;
            (
                self.response
                    .row
                    .as_ref()
                    .ok_or_else(|| invalid("Missing row binding"))?,
                Some(&row.id),
            )
        };
        let values = self.verdict.decode(wire)?;
        let field_len = length(&values["FIELDLEN"])?;
        let msg_len = length(&values["MSGLEN"])?;
        let field = &values["FIELD"];
        let msg = format!("{}{}", values["MESSAGE1"], values["MESSAGE2"]);
        if field.len() != 10
            || values["MESSAGE1"].len() != 128
            || values["MESSAGE2"].len() != 128
            || field_len > 10
            || msg_len > 256
            || !field.as_bytes()[field_len..].iter().all(|b| *b == b' ')
            || !msg.as_bytes()[msg_len..].iter().all(|b| *b == b' ')
        {
            return Err(invalid("Invalid verdict length/padding"));
        }
        match values["REJECT"].as_str() {
            "0" if field_len == 0 && msg_len == 0 => Ok(None),
            "1" if field_len > 0 && msg_len > 0 => {
                let field = &field[..field_len];
                if !name(field)
                    || !record
                        .fields()
                        .iter()
                        .any(|f| f.name() == field && f.usage() != 0)
                {
                    return Err(invalid(
                        "Validation target must be an editable field in this context",
                    ));
                }
                Ok(Some(FieldError {
                    target: id.map_or_else(
                        || Target::Field(field.into()),
                        |id| Target::Subfile {
                            id: id.clone(),
                            field: field.into(),
                        },
                    ),
                    message: msg[..msg_len].into(),
                }))
            }
            _ => Err(invalid("Verdict requires explicit accept or reject")),
        }
    }
    /// The binding must match the live layout before a program sees any data.
    fn check_session(&self, session: &Session<'_>) -> Result<(), BindingError> {
        let plan = session.plan();
        if plan.format != self.response.format
            || session.function_keys() != &self.response.keys
            || plan.subfile.as_ref().map(|s| (&s.format, s.capacity))
                != self
                    .response
                    .row_format
                    .as_ref()
                    .map(|f| (f, self.response.max_rows))
        {
            return Err(invalid(
                "Validation binding differs from session plan/key table",
            ));
        }
        for (name, binding) in [
            Some((&self.response.format, &self.response.main)),
            self.response
                .row_format
                .as_ref()
                .zip(self.response.row.as_ref()),
        ]
        .into_iter()
        .flatten()
        {
            let fields = session
                .definition()
                .formats()
                .get(name)
                .ok_or_else(|| invalid("Missing format"))?
                .fields()
                .iter()
                .filter(|f| f.name().is_some())
                .collect::<Vec<_>>();
            if fields.len() != binding.fields().len()
                || fields.iter().zip(binding.fields()).any(|(a, b)| {
                    a.name() != Some(b.name())
                        || a.kind() != b.kind()
                        || (match a.usage() {
                            l400_dspf::Usage::Output => 0,
                            l400_dspf::Usage::Input => 1,
                            l400_dspf::Usage::Both => 2,
                        }) != b.usage()
                })
            {
                return Err(invalid("Validation binding differs from session fields"));
            }
        }
        Ok(())
    }
    /// Calls the application once for principal data and once per row, in order.
    /// No errors/focus/closure are applied until every verdict passes. Application
    /// side effects are outside this in-process, synchronous contract.
    pub fn function_with(
        &self,
        session: &mut Session<'_>,
        number: u8,
        mut validator: impl FnMut(&[u8], u32) -> Result<Vec<u8>, BindingError>,
    ) -> Result<Outcome, DisplayError> {
        self.check_session(session).map_err(display)?;
        let key = session
            .function_keys()
            .get(&number)
            .cloned()
            .ok_or_else(|| DisplayError("Undeclared function key".into()))?;
        session.function_with(number, |data| {
            let response = FunctionResponse {
                key,
                data: Some(data.clone()),
            };
            let wire = self.response.encode(&response).map_err(display)?;
            let mut errors = Vec::new();
            for context in std::iter::once(MAIN_CONTEXT).chain(0..data.rows.len() as u32) {
                let label = if context == MAIN_CONTEXT {
                    "principal".into()
                } else {
                    format!("row {}", data.rows[context as usize].id)
                };
                let contextual = |e: BindingError| {
                    DisplayError(format!(
                        "DDS application validation F{number}, {label}: {e}"
                    ))
                };
                let verdict = validator(&wire, context).map_err(contextual)?;
                if let Some(error) = self
                    .decode_for(&response, context, &verdict)
                    .map_err(contextual)?
                {
                    errors.push(error);
                }
            }
            Ok(errors)
        })
    }
    /// # Safety
    /// Callback must honor the borrowed, disjoint spans/aligned scalar pointers,
    /// write at most capacity bytes, retain no pointers, and return normally.
    /// Context belongs to the caller; this layer neither dereferences nor retains it.
    pub unsafe fn function_with_native(
        &self,
        session: &mut Session<'_>,
        number: u8,
        validator: Option<NativeValidator>,
        context: *mut c_void,
    ) -> Result<Outcome, DisplayError> {
        self.function_with(session, number, |candidate, row| {
            let callback =
                validator.ok_or_else(|| error(Status::InvalidArgument, "Missing CF validator"))?;
            let capacity = self.verdict.record_len() as u32;
            let mut output = vec![0; capacity as usize];
            let mut written = 0;
            let length = candidate.len() as u32;
            let status = unsafe {
                callback(
                    candidate.as_ptr(),
                    &length,
                    &row,
                    output.as_mut_ptr(),
                    &capacity,
                    &mut written,
                    context,
                )
            };
            if status != 0 {
                return Err(invalid(format!(
                    "Application validator returned status {status}"
                )));
            }
            if written != capacity {
                return Err(invalid(
                    "Application validator returned incomplete/oversized record",
                ));
            }
            Ok(output)
        })
    }
}
fn display(e: BindingError) -> DisplayError {
    DisplayError(format!("DDS application validation: {e}"))
}
fn invalid(message: impl Into<String>) -> BindingError {
    error(Status::InvalidRecord, message)
}
fn length(value: &str) -> Result<usize, BindingError> {
    let n = value
        .parse::<usize>()
        .map_err(|_| invalid("Invalid verdict length"))?;
    if n.to_string() != value {
        return Err(invalid("Noncanonical verdict length"));
    }
    Ok(n)
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 10
        && value.as_bytes()[0].is_ascii_uppercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
