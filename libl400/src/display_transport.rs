//! DSPF1 byte transport only. No connection establishment, service dispatch,
//! process/terminal operations, history, authentication or authority changes.
pub mod channel;
use crate::{
    scheduler::SessionId,
    service::{read_frame, write_frame},
};
use l400_dspf::{Event, FieldError, Frame, Region, Target, Usage};
use l400_format_bindings::response::exchange::{Input, MAX_EVENTS, Transport};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::{self, Read, Write},
    num::NonZeroU64,
};

/// Correlation on a caller-owned trusted channel, never a credential. The caller
/// assigns an operation not previously used on that channel; neither role reconnects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub job: SessionId,
    pub operation: NonZeroU64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Close {
    Accepted,
    Cancelled,
    EndOfInput,
    Failed,
}
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Protocol(&'static str),
    State,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "DSPF channel: {e}"),
            Self::Protocol(e) => write!(f, "DSPF1 protocol: {e}"),
            Self::State => f.write_str("DSPF1 role/phase ended or out of order"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        if let Self::Io(e) = self {
            Some(e)
        } else {
            None
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    protocol: String,
    job: SessionId,
    operation: NonZeroU64,
    sequence: u32,
    message: Message,
}
#[derive(Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "body",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Message {
    Present(Box<Image>),
    Input(Key),
    Closed(Close),
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Image {
    lines: Vec<String>,
    regions: Vec<Area>,
    cursor: Option<(usize, usize)>,
    selected_id: Option<String>,
    page: usize,
    pages: usize,
    errors: Vec<Problem>,
    closed: bool,
    help: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Area {
    target: Address,
    line: usize,
    column: usize,
    width: usize,
    usage: Mode,
    focused: bool,
    selected: bool,
    invalid: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Problem {
    target: Address,
    message: String,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Address {
    Field { name: String },
    Subfile { id: String, field: String },
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Input,
    Output,
    Both,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Key {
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
    Cancel,
    EndOfInput,
}
impl From<&Target> for Address {
    fn from(t: &Target) -> Self {
        match t {
            Target::Field(n) => Self::Field { name: n.clone() },
            Target::Subfile { id, field } => Self::Subfile {
                id: id.clone(),
                field: field.clone(),
            },
        }
    }
}
impl From<Address> for Target {
    fn from(t: Address) -> Self {
        match t {
            Address::Field { name } => Self::Field(name),
            Address::Subfile { id, field } => Self::Subfile { id, field },
        }
    }
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 10
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn text(s: &str, limit: usize) -> bool {
    s.len() <= limit && !s.chars().any(char::is_control)
}
impl Address {
    fn valid(&self) -> bool {
        match self {
            Self::Field { name: n } => name(n),
            Self::Subfile { id, field } => name(id) && name(field),
        }
    }
}
impl Image {
    fn bounded_source(f: &Frame, help: Option<&str>) -> Result<(), Error> {
        let target = |t: &Target| match t {
            Target::Field(n) => name(n),
            Target::Subfile { id, field } => name(id) && name(field),
        };
        if f.lines.len() > 27
            || f.lines.iter().any(|s| s.len() > 132)
            || f.regions.len() > 27 * 132
            || f.regions.iter().any(|r| !target(&r.target))
            || f.selected_id.as_deref().is_some_and(|s| !name(s))
            || f.errors.len() > 256
            || f.errors
                .iter()
                .any(|e| !target(&e.target) || !text(&e.message, 1024))
            || help.is_some_and(|s| !text(s, 16384))
        {
            return Err(Error::Protocol("Source image bounds before copy"));
        }
        Ok(())
    }
    fn from_frame(f: &Frame, help: Option<&str>) -> Self {
        Self {
            lines: f.lines.clone(),
            regions: f
                .regions
                .iter()
                .map(|r| Area {
                    target: (&r.target).into(),
                    line: r.line,
                    column: r.column,
                    width: r.width,
                    usage: match r.usage {
                        Usage::Input => Mode::Input,
                        Usage::Output => Mode::Output,
                        Usage::Both => Mode::Both,
                    },
                    focused: r.focused,
                    selected: r.selected,
                    invalid: r.invalid,
                })
                .collect(),
            cursor: f.cursor,
            selected_id: f.selected_id.clone(),
            page: f.page,
            pages: f.pages,
            errors: f
                .errors
                .iter()
                .map(|e| Problem {
                    target: (&e.target).into(),
                    message: e.message.clone(),
                })
                .collect(),
            closed: f.closed,
            help: help.map(str::to_owned),
        }
    }
    fn validate(&self) -> Result<(), Error> {
        let h = self.lines.len();
        let w = match h {
            24 => 80,
            27 => 132,
            _ => return Err(Error::Protocol("Screen dimensions")),
        };
        if self
            .lines
            .iter()
            .any(|s| s.len() != w || !s.bytes().all(|b| (32..=126).contains(&b)))
            || self.regions.len() > h * w
            || self.regions.iter().any(|r| {
                !r.target.valid()
                    || r.line == 0
                    || r.line > h
                    || r.column == 0
                    || r.column > w
                    || r.width == 0
                    || r.width > w - r.column + 1
            })
            || self
                .cursor
                .is_some_and(|(l, c)| self.closed || l == 0 || l > h || c == 0 || c > w)
            || self.pages > 4096
            || self.page > self.pages
            || (self.page == 0) != (self.pages == 0)
            || self.selected_id.as_deref().is_some_and(|s| !name(s))
            || self.errors.len() > 256
            || self
                .errors
                .iter()
                .any(|e| !e.target.valid() || !text(&e.message, 1024))
            || self.help.as_deref().is_some_and(|s| !text(s, 16384))
        {
            return Err(Error::Protocol("Screen metadata/text bounds"));
        }
        Ok(())
    }
    fn into_frame(self) -> (Frame, Option<String>) {
        (
            Frame {
                lines: self.lines,
                regions: self
                    .regions
                    .into_iter()
                    .map(|r| Region {
                        target: r.target.into(),
                        line: r.line,
                        column: r.column,
                        width: r.width,
                        usage: match r.usage {
                            Mode::Input => Usage::Input,
                            Mode::Output => Usage::Output,
                            Mode::Both => Usage::Both,
                        },
                        focused: r.focused,
                        selected: r.selected,
                        invalid: r.invalid,
                    })
                    .collect(),
                cursor: self.cursor,
                selected_id: self.selected_id,
                page: self.page,
                pages: self.pages,
                errors: self
                    .errors
                    .into_iter()
                    .map(|e| FieldError {
                        target: e.target.into(),
                        message: e.message,
                    })
                    .collect(),
                closed: self.closed,
            },
            self.help,
        )
    }
}
impl Key {
    fn from_input(i: Input) -> Self {
        match i {
            Input::Cancel => Self::Cancel,
            Input::EndOfInput => Self::EndOfInput,
            Input::Event(e) => match e {
                Event::Replace(s) => Self::Replace(s),
                Event::Character(c) => Self::Character(c),
                Event::Backspace => Self::Backspace,
                Event::Left => Self::Left,
                Event::Right => Self::Right,
                Event::Delete => Self::Delete,
                Event::Insert => Self::Insert,
                Event::Reset => Self::Reset,
                Event::EraseEnd => Self::EraseEnd,
                Event::FieldExit => Self::FieldExit,
                Event::FieldPlus => Self::FieldPlus,
                Event::FieldMinus => Self::FieldMinus,
                Event::Tab => Self::Tab,
                Event::BackTab => Self::BackTab,
                Event::Up => Self::Up,
                Event::Down => Self::Down,
                Event::PageUp => Self::PageUp,
                Event::PageDown => Self::PageDown,
                Event::Home => Self::Home,
                Event::End => Self::End,
                Event::Enter => Self::Enter,
                Event::Function(n) => Self::Function(n),
            },
        }
    }
    fn validate(&self) -> Result<(), Error> {
        if match self {
            Self::Replace(s) => s.len() > 132 || !s.bytes().all(|b| (32..=126).contains(&b)),
            Self::Character(c) => !(' '..='~').contains(c),
            Self::Function(n) => !(1..=24).contains(n),
            _ => false,
        } {
            Err(Error::Protocol("Input bounds"))
        } else {
            Ok(())
        }
    }
    fn into_input(self) -> Input {
        Input::Event(match self {
            Self::Cancel => return Input::Cancel,
            Self::EndOfInput => return Input::EndOfInput,
            Self::Replace(s) => Event::Replace(s),
            Self::Character(c) => Event::Character(c),
            Self::Backspace => Event::Backspace,
            Self::Left => Event::Left,
            Self::Right => Event::Right,
            Self::Delete => Event::Delete,
            Self::Insert => Event::Insert,
            Self::Reset => Event::Reset,
            Self::EraseEnd => Event::EraseEnd,
            Self::FieldExit => Event::FieldExit,
            Self::FieldPlus => Event::FieldPlus,
            Self::FieldMinus => Event::FieldMinus,
            Self::Tab => Event::Tab,
            Self::BackTab => Event::BackTab,
            Self::Up => Event::Up,
            Self::Down => Event::Down,
            Self::PageUp => Event::PageUp,
            Self::PageDown => Event::PageDown,
            Self::Home => Event::Home,
            Self::End => Event::End,
            Self::Enter => Event::Enter,
            Self::Function(n) => Event::Function(n),
        })
    }
    fn closing(&self) -> Option<Close> {
        match self {
            Self::Cancel => Some(Close::Cancelled),
            Self::EndOfInput => Some(Close::EndOfInput),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Reply,
    Closing,
    Closed,
    Failed,
}
struct Link<S> {
    channel: S,
    route: Route,
    sequence: u32,
    phase: Phase,
    closing: Option<Close>,
    accept_key: bool,
}
impl<S: Read + Write> Link<S> {
    fn new(channel: S, route: Route) -> Self {
        Self {
            channel,
            route,
            sequence: 0,
            phase: Phase::Ready,
            closing: None,
            accept_key: false,
        }
    }
    fn send(&mut self, message: Message) -> Result<(), Error> {
        write_frame(
            &mut self.channel,
            &Envelope {
                protocol: "L400DSP1".into(),
                job: self.route.job.clone(),
                operation: self.route.operation,
                sequence: self.sequence,
                message,
            },
        )
        .map_err(Error::Io)
    }
    fn receive(&mut self, sequence: u32) -> Result<Message, Error> {
        let e: Envelope = read_frame(&mut self.channel).map_err(Error::Io)?;
        if e.protocol != "L400DSP1"
            || e.job != self.route.job
            || e.operation != self.route.operation
            || e.sequence != sequence
        {
            return Err(Error::Protocol("Route/sequence/version mismatch"));
        }
        Ok(e.message)
    }
    fn failed<T>(&mut self, r: Result<T, Error>) -> Result<T, Error> {
        if r.is_err() {
            self.phase = Phase::Failed;
        }
        r
    }
    fn close_valid(&self, c: Close) -> bool {
        self.closing.map_or(
            match c {
                Close::Accepted => self.accept_key,
                Close::Failed => true,
                _ => false,
            },
            |expected| c == expected || c == Close::Failed,
        )
    }
}
/// A single exchange on an already supplied channel, implementing the real
/// Exchange driver. One presentation followed by exactly one matching input.
pub struct JobTransport<S>(Link<S>);
impl<S: Read + Write> JobTransport<S> {
    pub fn new(channel: S, route: Route) -> Self {
        Self(Link::new(channel, route))
    }
    pub fn present_frame(&mut self, frame: &Frame, help: Option<&str>) -> Result<(), Error> {
        let l = &mut self.0;
        let r = (|| {
            if l.phase != Phase::Ready || l.sequence as usize >= MAX_EVENTS {
                return Err(Error::State);
            }
            Image::bounded_source(frame, help)?;
            let image = Image::from_frame(frame, help);
            image.validate()?;
            l.sequence += 1;
            l.send(Message::Present(Box::new(image)))?;
            l.phase = Phase::Reply;
            Ok(())
        })();
        l.failed(r)
    }
    pub fn read_input(&mut self) -> Result<Input, Error> {
        let l = &mut self.0;
        let r = (|| {
            if l.phase != Phase::Reply {
                return Err(Error::State);
            }
            let Message::Input(k) = l.receive(l.sequence)? else {
                return Err(Error::Protocol("Input required"));
            };
            k.validate()?;
            l.closing = k.closing();
            l.accept_key = matches!(k, Key::Enter | Key::Function(_));
            l.phase = if l.closing.is_some() {
                Phase::Closing
            } else {
                Phase::Ready
            };
            Ok(k.into_input())
        })();
        l.failed(r)
    }
    /// Explicit completion only after Exchange returned, never an implicit Drop RPC.
    /// A poisoned channel cannot be used to send a final status or reconnect.
    pub fn finish(&mut self, reason: Close) -> Result<(), Error> {
        let l = &mut self.0;
        let r = (|| {
            if !matches!(l.phase, Phase::Ready | Phase::Closing) || !l.close_valid(reason) {
                return Err(Error::State);
            }
            l.send(Message::Closed(reason))?;
            l.phase = Phase::Closed;
            Ok(())
        })();
        l.failed(r)
    }
}
impl<S: Read + Write> Transport for JobTransport<S> {
    fn present(&mut self, f: &Frame, h: Option<&str>) -> Result<(), String> {
        self.present_frame(f, h).map_err(|e| e.to_string())
    }
    fn read(&mut self) -> Result<Input, String> {
        self.read_input().map_err(|e| e.to_string())
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Notification {
    Present { frame: Frame, help: Option<String> },
    Closed(Close),
}
/// Terminal-side packet consumer; returns real Frame/Input values. No polling,
/// raw mode, screen effects, command execution or service setup is performed.
pub struct TerminalTransport<S>(Link<S>);
impl<S: Read + Write> TerminalTransport<S> {
    pub fn new(channel: S, route: Route) -> Self {
        Self(Link::new(channel, route))
    }
    pub fn receive(&mut self) -> Result<Notification, Error> {
        let l = &mut self.0;
        let r = (|| {
            if !matches!(l.phase, Phase::Ready | Phase::Closing) {
                return Err(Error::State);
            }
            // A close keeps the last sequence; a presentation advances it. Decode once.
            let e: Envelope = read_frame(&mut l.channel).map_err(Error::Io)?;
            if e.protocol != "L400DSP1" || e.job != l.route.job || e.operation != l.route.operation
            {
                return Err(Error::Protocol("Route/version mismatch"));
            }
            match e.message {
                Message::Present(image)
                    if l.phase == Phase::Ready
                        && (l.sequence as usize) < MAX_EVENTS
                        && e.sequence == l.sequence + 1 =>
                {
                    image.validate()?;
                    l.sequence = e.sequence;
                    l.phase = Phase::Reply;
                    let (frame, help) = image.into_frame();
                    Ok(Notification::Present { frame, help })
                }
                Message::Closed(c) if e.sequence == l.sequence && l.close_valid(c) => {
                    l.phase = Phase::Closed;
                    Ok(Notification::Closed(c))
                }
                _ => Err(Error::Protocol("Presentation/close required in sequence")),
            }
        })();
        l.failed(r)
    }
    pub fn reply(&mut self, input: Input) -> Result<(), Error> {
        let l = &mut self.0;
        let r = (|| {
            if l.phase != Phase::Reply {
                return Err(Error::State);
            }
            let k = Key::from_input(input);
            k.validate()?;
            l.closing = k.closing();
            l.accept_key = matches!(k, Key::Enter | Key::Function(_));
            l.send(Message::Input(k))?;
            l.phase = if l.closing.is_some() {
                Phase::Closing
            } else {
                Phase::Ready
            };
            Ok(())
        })();
        l.failed(r)
    }
}

#[cfg(test)]
#[path = "display_transport/tests.rs"]
mod tests;
