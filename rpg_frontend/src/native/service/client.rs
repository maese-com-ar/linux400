use super::*;
use std::rc::Rc;
/// Trusted host bridge: call accept exactly once under its final authority guard.
/// Success means acceptance completed; never report an error after accepting.
pub trait Dispatcher {
    fn invoke(
        &mut self,
        expected: &Signature,
        inputs: &[String],
        accept: &mut dyn FnMut(Transfer) -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic>;
}
type ClientEntry = fn(&mut Frame, &mut dyn Dispatcher) -> Result<(), Diagnostic>;
pub struct NativeClient {
    layout: Program,
    imports: Vec<Signature>,
    entry: ClientEntry,
    owner: Rc<()>,
}
pub struct ClientFrame {
    frame: Frame,
    owner: Rc<()>,
}
impl ClientFrame {
    pub fn text(&self, name: &str) -> Result<String, Diagnostic> {
        let name = normalize(name).ok_or_else(|| fail(Span::START, "Invalid client field"))?;
        let s = self
            .frame
            .layout
            .symbols
            .get(&name)
            .ok_or_else(|| fail(Span::START, "Unknown client field"))?;
        runtime::text(s.kind, &self.frame.values[&name], s.span)
    }
    pub fn finish(self) -> Execution {
        self.frame.finish()
    }
}
impl NativeClient {
    pub fn new(
        fields: &[Field<'_>],
        structures: &[Structure<'_>],
        imports: Vec<Signature>,
        entry: ClientEntry,
    ) -> Result<Self, Diagnostic> {
        let layout = NativeProgram::new(fields, structures, |f| Ok(f.finish()))?.layout;
        let mut names = std::collections::BTreeSet::new();
        if imports.is_empty() || imports.len() > 32 {
            return Err(fail(Span::START, "Invalid native client imports"));
        }
        for s in &imports {
            s.validate()?;
            if !names.insert(&s.name) {
                return Err(fail(Span::START, "Duplicate native client import"));
            }
        }
        Ok(Self {
            layout,
            imports,
            entry,
            owner: Rc::new(()),
        })
    }
    pub fn imports(&self) -> &[Signature] {
        &self.imports
    }
    pub fn frame(
        &self,
        inputs: &BTreeMap<String, String>,
        limits: ExecutionLimits,
    ) -> Result<ClientFrame, Diagnostic> {
        runtime::Budget::new(limits)?;
        let values = runtime::initialize(&self.layout, inputs)?;
        Ok(ClientFrame {
            frame: Frame {
                layout: self.layout.clone(),
                values,
                limits,
            },
            owner: self.owner.clone(),
        })
    }
    /// Retains earlier consumer effects on error; an unaccepted response never
    /// changes its reference arguments. Frames cannot be adopted by another client.
    pub fn execute_frame(
        &self,
        frame: &mut ClientFrame,
        dispatcher: &mut dyn Dispatcher,
    ) -> Result<(), Diagnostic> {
        if !Rc::ptr_eq(&frame.owner, &self.owner) {
            return Err(fail(Span::START, "Client frame ownership mismatch"));
        }
        (self.entry)(&mut frame.frame, dispatcher)
    }
}
/// Fully validate a response before any generated caller cell is changed.
pub struct Accepted {
    values: BTreeMap<usize, Value>,
    result: Option<Value>,
}
impl Accepted {
    pub fn new(signature: &Signature, transfer: Transfer) -> Result<Self, Diagnostic> {
        signature.validate()?;
        let expected = signature
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, p)| p.passing == Passing::Reference)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if transfer.values.iter().map(|(i, _)| *i).collect::<Vec<_>>() != expected {
            return Err(fail(Span::START, "Service response formal table mismatch"));
        }
        let mut values = BTreeMap::new();
        for (i, t) in transfer.values {
            values.insert(i, canonical(signature.parameters[i].kind, &t)?);
        }
        let result = match (signature.result, transfer.result) {
            (Some(k), Some(t)) => Some(canonical(k, &t)?),
            (None, None) => None,
            _ => return Err(fail(Span::START, "Service response result mismatch")),
        };
        Ok(Self { values, result })
    }
    pub fn character(&self, i: usize) -> Result<String, Diagnostic> {
        match self.values.get(&i) {
            Some(Value::Text(v)) => Ok(v.clone()),
            _ => Err(fail(Span::START, "Response CHAR formal mismatch")),
        }
    }
    pub fn decimal(&self, i: usize) -> Result<Decimal, Diagnostic> {
        match self.values.get(&i) {
            Some(Value::Number(v)) => Ok(Decimal(*v)),
            _ => Err(fail(Span::START, "Response numeric formal mismatch")),
        }
    }
    pub fn indicator(&self, i: usize) -> Result<bool, Diagnostic> {
        match self.values.get(&i) {
            Some(Value::Boolean(v)) => Ok(*v),
            _ => Err(fail(Span::START, "Response IND formal mismatch")),
        }
    }
    pub fn result_character(&self) -> Result<String, Diagnostic> {
        match &self.result {
            Some(Value::Text(v)) => Ok(v.clone()),
            _ => Err(fail(Span::START, "Response CHAR return mismatch")),
        }
    }
    pub fn result_decimal(&self) -> Result<Decimal, Diagnostic> {
        match self.result {
            Some(Value::Number(v)) => Ok(Decimal(v)),
            _ => Err(fail(Span::START, "Response numeric return mismatch")),
        }
    }
    pub fn result_indicator(&self) -> Result<bool, Diagnostic> {
        match self.result {
            Some(Value::Boolean(v)) => Ok(v),
            _ => Err(fail(Span::START, "Response IND return mismatch")),
        }
    }
}
