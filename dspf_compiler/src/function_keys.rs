use crate::{Diagnostic, DisplayError, Submission};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionKind {
    Command,
    Attention,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionKey {
    pub number: u8,
    pub kind: FunctionKind,
    pub indicator: Option<u8>,
    /// DDS documentation text, not an automatically displayed label.
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionResponse {
    pub key: FunctionKey,
    /// CF returns a complete validated record; CA returns no input data.
    pub data: Option<Submission>,
}
impl FunctionResponse {
    /// All response indicators other than this key's optional indicator are off.
    /// This is one operation's result, not a mutable global *IN array.
    pub fn indicator(&self, number: u8) -> Result<bool, DisplayError> {
        if !(1..=99).contains(&number) {
            return Err(DisplayError("Response indicator must be 01..99".into()));
        }
        Ok(self.key.indicator == Some(number))
    }
}

pub(crate) fn parse(text: &str, line: usize) -> Result<FunctionKey, Diagnostic> {
    let fail = |message: &str| Diagnostic {
        line,
        column: 45,
        message: message.into(),
    };
    let kind = if text.starts_with("CF") {
        FunctionKind::Command
    } else {
        FunctionKind::Attention
    };
    let number = text
        .get(2..4)
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|n| (1..=24).contains(n))
        .ok_or_else(|| fail("Use CF01..CF24 or CA01..CA24"))?;
    let suffix = &text[4..];
    let (indicator, label) = if suffix.is_empty() {
        (None, None)
    } else {
        let args = suffix
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .ok_or_else(|| fail("One key per line: CFnn/ CAnn[(01..99 ['text'])]"))?
            .trim();
        let indicator = args
            .get(..2)
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| (1..=99).contains(n))
            .ok_or_else(|| fail("Response indicator requires exactly two digits 01..99"))?;
        let rest = &args[2..];
        let label = if rest.is_empty() {
            None
        } else {
            if !rest.starts_with(' ') {
                return Err(fail("Separate indicator and quoted text with spaces"));
            }
            let quoted = rest.trim();
            let inside = quoted
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .ok_or_else(|| fail("Expected one quoted documentation text"))?;
            let mut label = String::new();
            let mut chars = inside.chars();
            while let Some(c) = chars.next() {
                if c == '\'' && chars.next() != Some('\'') {
                    return Err(fail("Escape a text apostrophe as two quotes"));
                }
                label.push(c);
            }
            if label.is_empty()
                || label.len() > 50
                || !label.bytes().all(|b| (32..=126).contains(&b))
            {
                return Err(fail(
                    "Documentation text requires 1..50 printable ASCII bytes",
                ));
            }
            Some(label)
        };
        (Some(indicator), label)
    };
    Ok(FunctionKey {
        number,
        kind,
        indicator,
        text: label,
    })
}
