use std::fmt;
/// Five uppercase ASCII alphanumeric SQLSTATE characters, independent of vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SqlState([u8; 5]);
impl SqlState {
    pub const SUCCESS: Self = Self(*b"00000");
    pub const NO_DATA: Self = Self(*b"02000");
    pub const CARDINALITY: Self = Self(*b"21000");
    pub const DATA: Self = Self(*b"22000");
    pub const NULL_INDICATOR: Self = Self(*b"22002");
    pub const ARGUMENT: Self = Self(*b"22023");
    pub const COUNT: Self = Self(*b"07002");
    pub const UNSUPPORTED: Self = Self(*b"0A000");
    pub const CONNECTION: Self = Self(*b"08006");
    pub const CLOSED: Self = Self(*b"08003");
    pub const PROTOCOL: Self = Self(*b"08P01");
    pub const TRANSACTION: Self = Self(*b"25000");
    pub const ACTIVE_TRANSACTION: Self = Self(*b"25001");
    pub const NO_TRANSACTION: Self = Self(*b"25P01");
    pub const FAILED_TRANSACTION: Self = Self(*b"25P02");
    pub const CURSOR: Self = Self(*b"24000");
    pub const LIMIT: Self = Self(*b"54000");
    pub fn parse(value: &str) -> Result<Self, StateError> {
        if value.len() != 5
            || !value
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err(StateError);
        }
        let mut bytes = [0; 5];
        bytes.copy_from_slice(value.as_bytes());
        Ok(Self(bytes))
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("checked ASCII")
    }
    pub fn class(&self) -> &str {
        &self.as_str()[..2]
    }
}
impl fmt::Display for SqlState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
#[derive(Debug, Clone, Copy)]
pub struct StateError;
impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SQLSTATE requires five uppercase ASCII letters/digits")
    }
}
impl std::error::Error for StateError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    HostBinding,
    Session,
    Dialect,
    Backend,
    Transport,
}
/// Describes statement processing, never an assertion that a transaction committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    NotSent,
    Completed,
    ServerReported,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub state: Option<SqlState>,
    pub origin: Origin,
    pub effect: Effect,
    pub message: String,
    pub backend: Option<String>,
}
impl Failure {
    pub fn new(
        state: Option<SqlState>,
        origin: Origin,
        effect: Effect,
        message: impl Into<String>,
    ) -> Self {
        Self {
            state,
            origin,
            effect,
            message: message.into(),
            backend: None,
        }
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.state {
            Some(s) => write!(
                f,
                "SQLSTATE {s} ({:?}/{:?}): {}",
                self.origin, self.effect, self.message
            ),
            None => write!(
                f,
                "SQLSTATE unavailable ({:?}/{:?}): {}",
                self.origin, self.effect, self.message
            ),
        }
    }
}
impl std::error::Error for Failure {}
