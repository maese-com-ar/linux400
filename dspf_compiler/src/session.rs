use crate::{
    DataType, DisplayError, DisplayFile, DisplayPlan, Field, Record, RecordFormat, Usage, Values,
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Field(String),
    Subfile { id: String, field: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    pub target: Target,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Replace(String),
    Character(char),
    Backspace,
    Left,
    Right,
    Delete,
    Insert,
    Reset,
    EraseEnd,
    FieldExit,
    FieldPlus,
    FieldMinus,
    Tab,
    BackTab,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Function(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub values: Values,
    pub rows: Vec<Record>,
    pub selected_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Continue,
    Submit(Submission),
    Function(crate::FunctionResponse),
    ValidationErrors(Vec<FieldError>),
    Help {
        target: Option<Target>,
        message: String,
    },
    Cancel,
    Exit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub target: Target,
    pub line: usize,
    pub column: usize,
    pub width: usize,
    pub usage: Usage,
    pub focused: bool,
    pub selected: bool,
    pub invalid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Exact screen dimensions, including trailing spaces; no terminal escapes.
    pub lines: Vec<String>,
    pub regions: Vec<Region>,
    pub cursor: Option<(usize, usize)>,
    pub selected_id: Option<String>,
    pub page: usize,
    pub pages: usize,
    pub errors: Vec<FieldError>,
    pub closed: bool,
}

pub struct Session<'a> {
    definition: &'a DisplayFile,
    plan: DisplayPlan,
    original: Values,
    values: Values,
    original_rows: Vec<Record>,
    rows: Vec<Record>,
    selected: Option<usize>,
    focus: Option<Target>,
    // An absent position follows the draft end, including programmatic
    // replacements. Drafts are printable ASCII, one byte per display cell.
    position: Option<usize>,
    insert: bool,
    errors: Vec<FieldError>,
    closed: bool,
}

fn fail(message: impl Into<String>) -> DisplayError {
    DisplayError(message.into())
}

fn get_format<'a>(
    definition: &'a DisplayFile,
    name: &str,
) -> Result<&'a RecordFormat, DisplayError> {
    definition
        .formats
        .get(name)
        .ok_or_else(|| fail(format!("Unknown display format: {name}")))
}

fn check_draft(field: &Field, value: &str) -> Result<(), DisplayError> {
    if value.len() > field.width() || !value.bytes().all(|b| (32..=126).contains(&b)) {
        return Err(fail(format!(
            "Expected printable ASCII within {} columns; no truncation",
            field.width()
        )));
    }
    Ok(())
}

fn check_record(format: &RecordFormat, values: &Values, context: &str) -> Result<(), DisplayError> {
    let required = format
        .fields
        .iter()
        .filter_map(|f| f.name())
        .collect::<BTreeSet<_>>();
    if required != values.keys().map(String::as_str).collect::<BTreeSet<_>>() {
        return Err(fail(format!("{context}: missing or extra named fields")));
    }
    for field in &format.fields {
        let Some(name) = field.name() else {
            continue;
        };
        if field.usage == Usage::Input {
            check_draft(field, &values[name])
                .map_err(|e| fail(format!("{context}.{name}: {e}")))?;
        } else {
            field
                .raw
                .validate_value(&values[name])
                .map_err(|e| fail(format!("{context}.{name}: {e}")))?;
        }
    }
    Ok(())
}

fn same_cell(a: &Field, b: &Field, offset: usize) -> bool {
    a.line() == offset + b.line()
        && a.column() < b.column() + b.width()
        && b.column() < a.column() + a.width()
}

impl<'a> Session<'a> {
    pub fn new(
        definition: &'a DisplayFile,
        plan: DisplayPlan,
        values: Values,
        rows: Vec<Record>,
    ) -> Result<Self, DisplayError> {
        let base = get_format(definition, &plan.format)?;
        if base.height() > plan.size.lines || base.width() > plan.size.columns {
            return Err(fail("Main format extends beyond screen"));
        }
        check_record(base, &values, "main")?;
        if let Some(subfile) = &plan.subfile {
            if subfile.format == plan.format {
                return Err(fail("Main and subfile formats must differ"));
            }
            if !(1..=4096).contains(&subfile.capacity)
                || subfile.page_size == 0
                || subfile.page_size > subfile.capacity
            {
                return Err(fail(
                    "Subfile requires capacity 1-4096 and page size 1-capacity",
                ));
            }
            if subfile.first_line == 0 || subfile.first_line > plan.size.lines {
                return Err(fail("Subfile first line is outside screen"));
            }
            let record = get_format(definition, &subfile.format)?;
            if !record.function_keys().is_empty() {
                return Err(fail(
                    "Declare CF/CA on the main format; keys on subfile rows are unsupported",
                ));
            }
            if record.width() > plan.size.columns
                || subfile.first_line - 1 + record.height() * subfile.page_size > plan.size.lines
            {
                return Err(fail("A complete subfile page must fit the screen"));
            }
            for n in 0..subfile.page_size {
                let origin = subfile.first_line - 1 + n * record.height();
                if base
                    .fields
                    .iter()
                    .any(|a| record.fields.iter().any(|b| same_cell(a, b, origin)))
                {
                    return Err(fail("Main fields overlap the allocated subfile page"));
                }
            }
            if rows.len() > subfile.capacity {
                return Err(fail("Subfile row count exceeds declared capacity"));
            }
            let value_count = rows.iter().try_fold(values.len(), |count, row| {
                count.checked_add(row.values.len())
            });
            if value_count.is_none_or(|count| count > 65536) {
                return Err(fail(
                    "Display exceeds 65536 named values across main and subfile records",
                ));
            }
            let mut ids = BTreeSet::new();
            for row in &rows {
                if row.id.is_empty()
                    || row.id.len() > 10
                    || !row
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                    || !ids.insert(&row.id)
                {
                    return Err(fail("Subfile IDs must be distinct 1-10 A-Z/0-9/_ tokens"));
                }
                check_record(record, &row.values, &format!("row {}", row.id))?;
            }
        } else if !rows.is_empty() {
            return Err(fail("Rows supplied without a subfile plan"));
        }
        let selected = (!rows.is_empty()).then_some(0);
        let mut session = Self {
            definition,
            plan,
            original: values.clone(),
            values,
            original_rows: rows.clone(),
            rows,
            selected,
            focus: None,
            position: None,
            insert: false,
            errors: vec![],
            closed: false,
        };
        session.focus = session.focus_order().into_iter().next();
        Ok(session)
    }

    fn ensure_open(&self) -> Result<(), DisplayError> {
        if self.closed {
            Err(fail("Display session is closed"))
        } else {
            Ok(())
        }
    }

    fn resolve(&self, target: &Target) -> Result<(&Field, &str), DisplayError> {
        let (format, values, name) = match target {
            Target::Field(name) => (
                get_format(self.definition, &self.plan.format)?,
                &self.values,
                name,
            ),
            Target::Subfile { id, field } => {
                let sub = self
                    .plan
                    .subfile
                    .as_ref()
                    .ok_or_else(|| fail("No subfile is configured"))?;
                let row = self
                    .rows
                    .iter()
                    .find(|r| &r.id == id)
                    .ok_or_else(|| fail(format!("Unknown subfile ID: {id}")))?;
                (
                    get_format(self.definition, &sub.format)?,
                    &row.values,
                    field,
                )
            }
        };
        let field = format
            .fields
            .iter()
            .find(|f| f.name() == Some(name))
            .ok_or_else(|| fail(format!("Unknown display field: {name}")))?;
        Ok((
            field,
            values.get(name).expect("initial field maps validated"),
        ))
    }

    pub fn focus(&mut self, target: Target) -> Result<(), DisplayError> {
        self.ensure_open()?;
        if !self.resolve(&target)?.0.usage.editable() {
            return Err(fail("Output field is not editable"));
        }
        if let Target::Subfile { id, .. } = &target {
            self.selected = self.rows.iter().position(|r| &r.id == id);
        }
        self.position = None;
        self.focus = Some(target);
        Ok(())
    }

    pub fn replace_input(&mut self, target: &Target, text: &str) -> Result<(), DisplayError> {
        self.ensure_open()?;
        let field = self.resolve(target)?.0;
        if !field.usage.editable() {
            return Err(fail("Output field is not editable"));
        }
        check_draft(field, text)?;
        if self.focus.as_ref() == Some(target) {
            self.position = None;
        }
        match target {
            Target::Field(name) => {
                self.values.insert(name.clone(), text.into());
            }
            Target::Subfile { id, field } => {
                self.rows
                    .iter_mut()
                    .find(|r| &r.id == id)
                    .expect("target resolved")
                    .values
                    .insert(field.clone(), text.into());
            }
        }
        self.errors.clear();
        Ok(())
    }

    fn focus_order(&self) -> Vec<Target> {
        let mut order = get_format(self.definition, &self.plan.format)
            .expect("plan validated")
            .fields
            .iter()
            .filter(|f| f.usage.editable())
            .map(|f| Target::Field(f.name().expect("named input").into()))
            .collect::<Vec<_>>();
        if let (Some(sub), Some(selected)) = (&self.plan.subfile, self.selected) {
            for field in &get_format(self.definition, &sub.format)
                .expect("plan validated")
                .fields
            {
                if field.usage.editable() {
                    order.push(Target::Subfile {
                        id: self.rows[selected].id.clone(),
                        field: field.name().expect("named input").into(),
                    });
                }
            }
        }
        order
    }

    fn advance(&mut self, reverse: bool) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let index = self
            .focus
            .as_ref()
            .and_then(|f| order.iter().position(|t| t == f));
        let next = if reverse {
            (index.unwrap_or(0) + order.len() - 1) % order.len()
        } else {
            index.map_or(0, |i| (i + 1) % order.len())
        };
        self.focus = Some(order[next].clone());
        self.position = None;
    }

    fn edit(&mut self, event: Event) -> Result<(), DisplayError> {
        let target = self
            .focus
            .clone()
            .ok_or_else(|| fail("No editable field is focused"))?;
        let (field, draft) = self.resolve(&target)?;
        let mut pos = self.position.unwrap_or(draft.len());
        let mut text = draft.to_owned();
        let mut advance = false;
        match event {
            Event::Left => pos = pos.saturating_sub(1),
            Event::Right => pos = (pos + 1).min(text.len()),
            Event::Home => pos = 0,
            Event::End => pos = text.len(),
            Event::Insert => {
                self.insert = !self.insert;
                return Ok(());
            }
            Event::Reset => {
                self.insert = false;
                self.errors.clear();
                return Ok(());
            }
            Event::Character(c) => {
                if !c.is_ascii() || c.is_ascii_control() {
                    return Err(fail("Only printable ASCII input is supported"));
                }
                if !self.insert && pos < text.len() {
                    text.remove(pos);
                }
                text.insert(pos, c);
                pos += 1;
            }
            Event::Delete => {
                if pos < text.len() {
                    text.remove(pos);
                }
            }
            Event::Backspace => {
                if pos > 0 {
                    pos -= 1;
                    text.remove(pos);
                }
            }
            Event::EraseEnd | Event::FieldExit => {
                text.truncate(pos);
                advance = event == Event::FieldExit;
            }
            Event::FieldPlus | Event::FieldMinus => {
                if !matches!(field.kind(), DataType::Decimal { .. }) {
                    return Err(fail("A field sign requires a decimal input field"));
                }
                text.truncate(pos);
                let digits = text.strip_prefix('-').unwrap_or(&text);
                if digits.starts_with('-') {
                    return Err(fail("Invalid decimal sign"));
                }
                text = if event == Event::FieldMinus {
                    format!("-{digits}")
                } else {
                    digits.to_owned()
                };
                field
                    .raw
                    .validate_value(&text)
                    .map_err(|error| fail(error.to_string()))?;
                advance = true;
            }
            _ => unreachable!("expected a field edit"),
        }
        // Validate all bytes and width before changing the draft or focus.
        if text != draft {
            self.replace_input(&target, &text)?;
        }
        if advance {
            self.advance(false);
            self.position = Some(0);
            self.insert = false;
        } else {
            self.position = Some(pos);
        }
        Ok(())
    }

    fn navigate(&mut self, event: &Event) -> Result<(), DisplayError> {
        let sub = self
            .plan
            .subfile
            .as_ref()
            .ok_or_else(|| fail("Row navigation requires a subfile"))?;
        let Some(current) = self.selected else {
            return Ok(());
        };
        let last = self.rows.len() - 1;
        let selected = match event {
            Event::Up => current.saturating_sub(1),
            Event::Down => (current + 1).min(last),
            Event::PageUp => current.saturating_sub(sub.page_size),
            Event::PageDown => current.saturating_add(sub.page_size).min(last),
            Event::Home => 0,
            Event::End => last,
            _ => unreachable!(),
        };
        if let Some(Target::Subfile { field, .. }) = &self.focus {
            self.position = None;
            self.focus = Some(Target::Subfile {
                id: self.rows[selected].id.clone(),
                field: field.clone(),
            });
        }
        self.selected = Some(selected);
        Ok(())
    }

    fn validate(&self) -> Vec<FieldError> {
        let mut errors = Vec::new();
        let mut visit = |record: &RecordFormat, values: &Values, id: Option<&str>| {
            for field in &record.fields {
                if !field.usage.editable() {
                    continue;
                }
                let name = field.name().expect("named input");
                if let Err(error) = field.raw.validate_value(&values[name]) {
                    let target = match id {
                        Some(id) => Target::Subfile {
                            id: id.into(),
                            field: name.into(),
                        },
                        None => Target::Field(name.into()),
                    };
                    errors.push(FieldError {
                        target,
                        message: error.to_string(),
                    });
                }
            }
        };
        visit(
            get_format(self.definition, &self.plan.format).expect("plan validated"),
            &self.values,
            None,
        );
        if let Some(sub) = &self.plan.subfile {
            for row in &self.rows {
                visit(
                    get_format(self.definition, &sub.format).expect("plan validated"),
                    &row.values,
                    Some(&row.id),
                );
            }
        }
        errors
    }

    fn discard(&mut self) {
        self.values = self.original.clone();
        self.rows = self.original_rows.clone();
        self.errors.clear();
        self.closed = true;
    }

    fn reject_submission(&mut self, errors: Vec<FieldError>) -> Result<Outcome, DisplayError> {
        if errors.is_empty() || errors.len() > 65536 {
            return Err(fail("Validation requires 1-65536 field errors"));
        }
        let mut targets = BTreeSet::new();
        for error in &errors {
            if !self.resolve(&error.target)?.0.usage.editable() {
                return Err(fail("Validation errors must target an editable field"));
            }
            if !targets.insert(&error.target)
                || error.message.is_empty()
                || error.message.len() > 256
                || !error.message.bytes().all(|b| (32..=126).contains(&b))
            {
                return Err(fail(
                    "Validation requires unique targets and printable ASCII messages of 1-256 characters",
                ));
            }
        }
        self.focus(errors[0].target.clone())?;
        self.errors = errors;
        Ok(Outcome::ValidationErrors(self.errors.clone()))
    }

    /// Run pure application validation before closing a typed, complete form.
    /// Field errors keep drafts editable; an application error leaves it open.
    pub fn submit_with(
        &mut self,
        validator: impl FnOnce(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<Outcome, DisplayError> {
        self.ensure_open()?;
        let errors = self.validate();
        if !errors.is_empty() {
            return self.reject_submission(errors);
        }
        let candidate = Submission {
            values: self.values.clone(),
            rows: self.rows.clone(),
            selected_id: self.selected.map(|i| self.rows[i].id.clone()),
        };
        let errors = validator(&candidate)?;
        if !errors.is_empty() {
            return self.reject_submission(errors);
        }
        self.errors.clear();
        self.closed = true;
        Ok(Outcome::Submit(candidate))
    }

    pub fn event(&mut self, event: Event) -> Result<Outcome, DisplayError> {
        self.ensure_open()?;
        if let Event::Function(number) = event
            && !self.function_keys().is_empty()
        {
            return self.function_with(number, |_| Ok(Vec::new()));
        }
        match event {
            Event::Replace(text) => {
                let target = self
                    .focus
                    .clone()
                    .ok_or_else(|| fail("No editable field is focused"))?;
                self.replace_input(&target, &text)?;
            }
            Event::Tab | Event::BackTab => self.advance(event == Event::BackTab),
            Event::Backspace => self.edit(event)?,
            Event::Character(_) if !self.insert => self.edit(event)?,
            Event::Character(_)
            | Event::Left
            | Event::Right
            | Event::Delete
            | Event::Insert
            | Event::Reset
            | Event::EraseEnd
            | Event::FieldExit
            | Event::FieldPlus
            | Event::FieldMinus => {
                // An invalid sign or a full field in insert mode must not
                // terminate the exchange or discard the operator's other edits.
                if let Err(e) = self.edit(event) {
                    let Some(target) = self.focus.clone() else {
                        return Ok(Outcome::Help {
                            target: None,
                            message: e.to_string(),
                        });
                    };
                    self.errors = vec![FieldError {
                        target,
                        message: e.to_string(),
                    }];
                    return Ok(Outcome::ValidationErrors(self.errors.clone()));
                }
            }
            Event::Home | Event::End if self.plan.subfile.is_none() => {
                if self.focus.is_some() {
                    self.edit(event)?;
                }
            }
            Event::Up
            | Event::Down
            | Event::PageUp
            | Event::PageDown
            | Event::Home
            | Event::End => self.navigate(&event)?,
            Event::Enter => return self.submit_with(|_| Ok(Vec::new())),
            Event::Function(1) => {
                let message = if let Some(target) = &self.focus {
                    let field = self.resolve(target)?.0;
                    match field.kind() {
                        DataType::Character { length } => {
                            format!("Printable ASCII, at most {length} characters; no truncation")
                        }
                        DataType::Decimal { precision, scale } => format!(
                            "Canonical exact decimal ({precision},{scale}); no rounding; Enter validates"
                        ),
                        _ => unreachable!(),
                    }
                } else {
                    "Tab/BackTab: fields; arrows/PageUp/PageDown/Home/End: rows; Enter: submit; F3: exit; F12: cancel".into()
                };
                return Ok(Outcome::Help {
                    target: self.focus.clone(),
                    message,
                });
            }
            Event::Function(3) => {
                self.discard();
                return Ok(Outcome::Exit);
            }
            Event::Function(12) => {
                self.discard();
                return Ok(Outcome::Cancel);
            }
            Event::Function(number) => {
                return Err(fail(format!(
                    "Unsupported function key F{number}; supported: F1, F3, F12"
                )));
            }
        }
        Ok(Outcome::Continue)
    }

    /// Read-only layout for independent typed bindings; no session state is exposed.
    pub fn definition(&self) -> &DisplayFile {
        self.definition
    }
    pub fn plan(&self) -> &DisplayPlan {
        &self.plan
    }

    pub fn function_keys(&self) -> &std::collections::BTreeMap<u8, crate::FunctionKey> {
        get_format(self.definition, &self.plan.format)
            .expect("plan validated")
            .function_keys()
    }

    /// Dispatch a declared key with pure application validation for CF only.
    /// CA bypasses input validation and returns no data; no external effects occur.
    pub fn function_with(
        &mut self,
        number: u8,
        validator: impl FnOnce(&Submission) -> Result<Vec<FieldError>, DisplayError>,
    ) -> Result<Outcome, DisplayError> {
        self.ensure_open()?;
        let key = self.function_keys().get(&number).cloned().ok_or_else(|| {
            fail(format!(
                "Function key F{number} is not declared on the main format"
            ))
        })?;
        if key.kind == crate::FunctionKind::Attention {
            self.discard();
            return Ok(Outcome::Function(crate::FunctionResponse {
                key,
                data: None,
            }));
        }
        match self.submit_with(validator)? {
            Outcome::Submit(data) => Ok(Outcome::Function(crate::FunctionResponse {
                key,
                data: Some(data),
            })),
            other => Ok(other),
        }
    }

    pub fn render(&self) -> Frame {
        let mut cells = vec![vec![b' '; self.plan.size.columns]; self.plan.size.lines];
        let mut regions = Vec::new();
        let mut cursor = None;
        let invalid = self
            .errors
            .iter()
            .map(|error| &error.target)
            .collect::<BTreeSet<_>>();
        let mut paint = |record: &RecordFormat,
                         values: &Values,
                         origin: usize,
                         id: Option<&str>,
                         selected: bool| {
            for field in &record.fields {
                let width = field.width();
                let text = match field.kind() {
                    DataType::Constant(text) => text.clone(),
                    DataType::Character { .. } => {
                        format!("{:<width$}", values[field.name().expect("named character")])
                    }
                    DataType::Decimal { .. } => {
                        format!("{:>width$}", values[field.name().expect("named decimal")])
                    }
                    DataType::PageNumber => unreachable!("printer keywords rejected"),
                };
                cells[origin + field.line() - 1][field.column() - 1..field.column() - 1 + width]
                    .copy_from_slice(text.as_bytes());
                if let Some(name) = field.name() {
                    let target = match id {
                        Some(id) => Target::Subfile {
                            id: id.into(),
                            field: name.into(),
                        },
                        None => Target::Field(name.into()),
                    };
                    let focused = self.focus.as_ref() == Some(&target);
                    if focused && !self.closed {
                        let len = values[name].len();
                        let start = if matches!(field.kind(), DataType::Decimal { .. }) {
                            width - len
                        } else {
                            0
                        };
                        let offset = (start + self.position.unwrap_or(len)).min(width - 1);
                        cursor = Some((origin + field.line(), field.column() + offset));
                    }
                    regions.push(Region {
                        invalid: invalid.contains(&target),
                        target,
                        line: origin + field.line(),
                        column: field.column(),
                        width,
                        usage: field.usage,
                        focused,
                        selected,
                    });
                }
            }
        };
        paint(
            get_format(self.definition, &self.plan.format).expect("plan validated"),
            &self.values,
            0,
            None,
            false,
        );
        let mut page = 0;
        let mut pages = 0;
        if let Some(sub) = &self.plan.subfile {
            pages = self.rows.len().div_ceil(sub.page_size);
            if let Some(selected) = self.selected {
                page = selected / sub.page_size + 1;
                let start = (page - 1) * sub.page_size;
                let record = get_format(self.definition, &sub.format).expect("plan validated");
                for (n, row) in self.rows.iter().skip(start).take(sub.page_size).enumerate() {
                    paint(
                        record,
                        &row.values,
                        sub.first_line - 1 + n * record.height(),
                        Some(&row.id),
                        start + n == selected,
                    );
                }
            }
        }
        Frame {
            lines: cells
                .into_iter()
                .map(|r| String::from_utf8(r).expect("ASCII values validated"))
                .collect(),
            regions,
            cursor,
            selected_id: self.selected.map(|i| self.rows[i].id.clone()),
            page,
            pages,
            errors: self.errors.clone(),
            closed: self.closed,
        }
    }
}
