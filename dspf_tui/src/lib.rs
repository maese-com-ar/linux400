//! Actual TUI types, but no terminal/backend initialization or input polling.
//! Reuses the repository's common key normalization and the existing DSPF model.
mod input;
mod screen;

// This module is pure. Compiling it independently avoids linking os400-tui's
// runtime dependency while keeping one implementation of shared normalization.
#[path = "../../os400-tui/src/keyboard.rs"]
mod keyboard;

pub use input::translate_key;
pub use screen::{Palette, paint};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterError(pub String);
impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AdapterError {}
