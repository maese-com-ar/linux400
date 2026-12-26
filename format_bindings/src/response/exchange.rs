//! One synchronous program-record/display exchange. No terminal/job/runtime I/O.
use super::ResponseBinding;
use crate::BindingError;
use l400_dspf::{
    DisplayError, DisplayFile, DisplayPlan, Event, FieldError, Frame, FunctionResponse, Outcome,
    Record, Session, Submission, Values,
};
use std::fmt;
pub const MAX_EVENTS: usize = 10000;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramData {
    pub values: Values,
    pub rows: Vec<Record>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Event(Event),
    Cancel,
    EndOfInput,
}
/// The caller owns this driver and every external effect. Borrowed frames/help
/// are read-only; no Session or caller record ownership crosses this interface.
pub trait Transport {
    fn present(&mut self, frame: &Frame, help: Option<&str>) -> Result<(), String>;
    fn read(&mut self) -> Result<Input, String>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Completion {
    Enter(Submission),
    Function {
        response: FunctionResponse,
        wire: Vec<u8>,
    },
    Cancelled,
    EndOfInput,
    Exited,
}
#[derive(Debug)]
pub enum ExchangeError {
    Preflight(String),
    Session(DisplayError),
    Binding(BindingError),
    Transport(String),
    EventLimit,
}
impl fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Preflight(e) => write!(f, "DSPF exchange preflight: {e}"),
            Self::Session(e) => write!(f, "DSPF session: {e}"),
            Self::Binding(e) => write!(f, "DSPF binding: {e}"),
            Self::Transport(e) => write!(f, "DSPF transport: {e}"),
            Self::EventLimit => f.write_str("DSPF exchange event budget exhausted"),
        }
    }
}
impl std::error::Error for ExchangeError {}
/// Owns immutable compiled exchange inputs. Each run borrows the program's
/// records and creates a fresh Session; only validated Enter/CF commits data.
pub struct Exchange {
    binding: ResponseBinding,
    definition: DisplayFile,
    plan: DisplayPlan,
    max_events: usize,
}
impl Exchange {
    pub fn new(
        binding: ResponseBinding,
        plan: DisplayPlan,
        max_events: usize,
    ) -> Result<Self, ExchangeError> {
        let row = plan
            .subfile
            .as_ref()
            .map(|s| (s.format.as_str(), s.capacity));
        let expected = binding.row_format.as_deref().map(|s| (s, binding.max_rows));
        if plan.format != binding.format
            || row != expected
            || !(1..=MAX_EVENTS).contains(&max_events)
        {
            return Err(ExchangeError::Preflight(
                "Same main/subfile format and capacity required; event budget1..10000".into(),
            ));
        }
        let definition = l400_dspf::parse(&binding.source)
            .map_err(|e| ExchangeError::Preflight(e.to_string()))?;
        Ok(Self {
            binding,
            definition,
            plan,
            max_events,
        })
    }
    pub fn binding(&self) -> &ResponseBinding {
        &self.binding
    }
    /// Validate bounded record/identifier inputs before a host stages a copy.
    /// No driver or session is entered; layout checks still occur in run.
    pub fn validate_records(&self, data: &ProgramData) -> Result<(), ExchangeError> {
        if data.rows.len() > self.binding.max_rows {
            return Err(ExchangeError::Preflight(
                "Row count exceeds bound capacity".into(),
            ));
        }
        self.binding
            .main
            .encode(&data.values)
            .map_err(ExchangeError::Binding)?;
        let mut count = data.values.len();
        let mut ids = std::collections::BTreeSet::new();
        for row in &data.rows {
            count = count
                .checked_add(row.values.len())
                .filter(|n| *n <= 65536)
                .ok_or_else(|| {
                    ExchangeError::Preflight("Display exceeds65536 named values".into())
                })?;
            if row.id.is_empty()
                || row.id.len() > 10
                || !row
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                || !ids.insert(row.id.as_str())
            {
                return Err(ExchangeError::Preflight(
                    "Distinct row IDs require1..10 A-Z/0-9/_ bytes".into(),
                ));
            }
            self.binding
                .row
                .as_ref()
                .ok_or_else(|| ExchangeError::Preflight("Rows without a subfile binding".into()))?
                .encode(&row.values)
                .map_err(ExchangeError::Binding)?;
        }
        Ok(())
    }
    /// All caller data remain unchanged on CA, cancellation, EOF or error. No
    /// rollback of driver/validator external effects is promised; keep validators pure.
    pub fn run(
        &self,
        data: &mut ProgramData,
        transport: &mut impl Transport,
        mut validator: impl FnMut(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<Completion, ExchangeError> {
        self.validate_records(data)?;
        let mut session = Session::new(
            &self.definition,
            self.plan.clone(),
            data.values.clone(),
            data.rows.clone(),
        )
        .map_err(ExchangeError::Session)?;
        let mut help = None;
        for _ in 0..self.max_events {
            transport
                .present(&session.render(), help.as_deref())
                .map_err(ExchangeError::Transport)?;
            help = None;
            let outcome = match transport.read().map_err(ExchangeError::Transport)? {
                Input::Cancel => return Ok(Completion::Cancelled),
                Input::EndOfInput => return Ok(Completion::EndOfInput),
                Input::Event(Event::Enter) => session.submit_with(&mut validator),
                Input::Event(Event::Function(n)) => session.function_with(n, &mut validator),
                Input::Event(event) => session.event(event),
            }
            .map_err(ExchangeError::Session)?;
            match outcome {
                Outcome::Submit(submission) => {
                    let next = ProgramData {
                        values: submission.values.clone(),
                        rows: submission.rows.clone(),
                    };
                    self.validate_records(&next)?;
                    *data = next;
                    return Ok(Completion::Enter(submission));
                }
                Outcome::Function(response) => {
                    let wire = self
                        .binding
                        .encode(&response)
                        .map_err(ExchangeError::Binding)?;
                    if let Some(submission) = &response.data {
                        *data = ProgramData {
                            values: submission.values.clone(),
                            rows: submission.rows.clone(),
                        };
                    }
                    return Ok(Completion::Function { response, wire });
                }
                Outcome::Cancel => return Ok(Completion::Cancelled),
                Outcome::Exit => return Ok(Completion::Exited),
                Outcome::Help { message, .. } => help = Some(message),
                Outcome::Continue | Outcome::ValidationErrors(_) => {}
            }
        }
        Err(ExchangeError::EventLimit)
    }
}
