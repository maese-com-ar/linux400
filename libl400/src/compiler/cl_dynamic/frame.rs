use super::{Argument, Fault, Width, name};
use std::{collections::BTreeMap, sync::Arc};

/// Consistency token supplied by the bound caller; never decoded from the wire.
#[derive(Clone, Debug)]
pub struct Scope(Arc<()>);
impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}
impl Scope {
    /// Trusted host consistency identity; this alone grants no authority.
    pub fn from_identity(identity: Arc<()>) -> Self {
        Self(identity)
    }
    pub fn new() -> Self {
        Self(Arc::new(()))
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
#[derive(Clone, Debug)]
pub struct Declaration {
    pub name: String,
    pub width: Width,
    pub initial: Option<i64>,
}
#[derive(Clone, Copy)]
struct Cell {
    width: Width,
    value: i64,
}

pub struct CallerFrame {
    scope: Scope,
    names: BTreeMap<String, usize>,
    cells: Vec<Cell>,
}
impl CallerFrame {
    pub fn matches(&self, scope: &Scope) -> bool {
        self.scope.same(scope)
    }
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            names: BTreeMap::new(),
            cells: Vec::new(),
        }
    }
    pub fn define(&mut self, raw: &str, width: Width, value: i64) -> Result<(), Fault> {
        let key = name(raw)?;
        if self.names.contains_key(&key) {
            return Err(Fault::DuplicateName);
        }
        if self.cells.len() >= 128 {
            return Err(Fault::Capacity);
        }
        if !width.fits(value) {
            return Err(Fault::Overflow);
        }
        self.names.insert(key, self.cells.len());
        self.cells.push(Cell { width, value });
        Ok(())
    }
    pub fn value(&self, raw: &str) -> Result<i64, Fault> {
        Ok(self.cells[self.index(raw)?].value)
    }
    fn index(&self, raw: &str) -> Result<usize, Fault> {
        self.names
            .get(&name(raw)?)
            .copied()
            .ok_or(Fault::UnknownVariable)
    }
}
enum Place {
    Local(Cell),
    Caller(usize),
}
pub struct Frame<'a> {
    caller: &'a mut CallerFrame,
    places: BTreeMap<String, Place>,
}
impl<'a> Frame<'a> {
    pub fn bind(
        definitions: &[Declaration],
        parameters: &[String],
        arguments: &[Argument],
        caller: &'a mut CallerFrame,
        owner: &Scope,
    ) -> Result<Self, Fault> {
        if !caller.scope.same(owner) {
            return Err(Fault::ForeignScope);
        }
        if definitions.len() > 128 || parameters.len() > 64 {
            return Err(Fault::Capacity);
        }
        if parameters.len() != arguments.len() {
            return Err(Fault::ArgumentCount);
        }
        let mut parameter_indices = BTreeMap::new();
        for (i, parameter) in parameters.iter().enumerate() {
            if parameter_indices.insert(name(parameter)?, i).is_some() {
                return Err(Fault::DuplicateName);
            }
        }
        let mut places = BTreeMap::new();
        for definition in definitions {
            let key = name(&definition.name)?;
            if places.contains_key(&key) {
                return Err(Fault::DuplicateName);
            }
            let place = if let Some(i) = parameter_indices.get(&key) {
                if definition.initial.is_some() {
                    return Err(Fault::Unsupported);
                }
                match &arguments[*i] {
                    Argument::Integer(value, width) if *width == definition.width => {
                        if !width.fits(*value) {
                            return Err(Fault::Overflow);
                        }
                        Place::Local(Cell {
                            width: *width,
                            value: *value,
                        })
                    }
                    Argument::Reference(reference) => {
                        let index = caller.index(&format!("&{reference}"))?;
                        if caller.cells[index].width != definition.width {
                            return Err(Fault::TypeMismatch);
                        }
                        Place::Caller(index)
                    }
                    _ => return Err(Fault::TypeMismatch),
                }
            } else {
                let value = definition.initial.unwrap_or(0);
                if !definition.width.fits(value) {
                    return Err(Fault::Overflow);
                }
                Place::Local(Cell {
                    width: definition.width,
                    value,
                })
            };
            places.insert(key, place);
        }
        if parameter_indices
            .keys()
            .any(|key| !places.contains_key(key))
        {
            return Err(Fault::UnknownVariable);
        }
        Ok(Self { caller, places })
    }
    pub fn matches(&self, scope: &Scope) -> bool {
        self.caller.scope.same(scope)
    }
    pub fn read(&self, raw: &str) -> Result<i64, Fault> {
        Ok(self.cell(raw)?.value)
    }
    pub fn width(&self, raw: &str) -> Result<Width, Fault> {
        Ok(self.cell(raw)?.width)
    }
    fn cell(&self, raw: &str) -> Result<&Cell, Fault> {
        match self.places.get(&name(raw)?).ok_or(Fault::UnknownVariable)? {
            Place::Local(cell) => Ok(cell),
            Place::Caller(index) => Ok(&self.caller.cells[*index]),
        }
    }
    pub fn write(&mut self, raw: &str, value: i64) -> Result<(), Fault> {
        let place = self
            .places
            .get_mut(&name(raw)?)
            .ok_or(Fault::UnknownVariable)?;
        let cell = match place {
            Place::Local(cell) => cell,
            Place::Caller(index) => &mut self.caller.cells[*index],
        };
        if !cell.width.fits(value) {
            return Err(Fault::Overflow);
        }
        cell.value = value;
        Ok(())
    }
}
