//! Exclusive command/DSPF handoff on a supplied authenticated channel. No
//! connection/authentication, server, terminal, history or automatic retry.
use super::*;
use crate::{
    display_exchange as display,
    service::{PROTOCOL_VERSION, Response, ResultTable, SessionInfo},
};
pub use l400_dspf::{Event as DisplayEvent, Frame as DisplayFrame};
pub use l400_format_bindings::response::exchange::Input as DisplayInput;
pub trait Duplex: Read + Write {}
impl<T: Read + Write> Duplex for T {}
const HANDOFF: &str = "L400DSPF1_HANDOFF";
fn invalid(e: impl ToString) -> io::Error {
    io::Error::other(e.to_string())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubfileLayout {
    pub format: String,
    pub first_line: usize,
    pub page_size: usize,
    pub capacity: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub layout_version: u32,
    pub lines: usize,
    pub columns: usize,
    pub format: String,
    pub subfile: Option<SubfileLayout>,
    pub max_events: usize,
}
impl Layout {
    pub fn plan(&self) -> io::Result<l400_dspf::DisplayPlan> {
        if self.layout_version != 1
            || !name(&self.format)
            || !(1..=MAX_EVENTS).contains(&self.max_events)
        {
            return Err(invalid("Display layout version/name/event bound"));
        }
        if self.subfile.as_ref().is_some_and(|s| {
            !name(&s.format)
                || s.capacity == 0
                || s.capacity > 9999
                || s.page_size == 0
                || s.page_size > self.lines
                || s.first_line >= self.lines
        }) {
            return Err(invalid("Display subfile layout bounds"));
        }
        Ok(l400_dspf::DisplayPlan {
            size: l400_dspf::ScreenSize::new(self.lines, self.columns).map_err(invalid)?,
            format: self.format.clone(),
            subfile: self.subfile.as_ref().map(|s| l400_dspf::SubfilePlan {
                format: s.format.clone(),
                first_line: s.first_line,
                page_size: s.page_size,
                capacity: s.capacity,
            }),
        })
    }
}
/// Connection-owned, non-serialized counter/state. Route is correlation, never
/// authentication. An unresolved/failed handoff cannot resume command framing.
#[derive(Default)]
pub struct Operations {
    owner: Option<display::Owner>,
    last: u64,
    active: bool,
    poisoned: bool,
}
impl Operations {
    pub fn poisoned() -> Self {
        Self {
            poisoned: true,
            ..Self::default()
        }
    }
    pub fn is_poisoned(&self) -> bool {
        self.poisoned || self.active
    }
    fn begin(&mut self, owner: &display::Owner) -> io::Result<Route> {
        if self.poisoned || self.active || self.owner.as_ref().is_some_and(|o| o != owner) {
            self.poisoned = true;
            return Err(invalid("Display channel owner/phase changed"));
        }
        let Some(n) = self.last.checked_add(1).and_then(NonZeroU64::new) else {
            self.poisoned = true;
            return Err(invalid("Display operation identifiers exhausted"));
        };
        self.owner = Some(owner.clone());
        self.last = n.get();
        self.active = true;
        Ok(Route {
            job: owner.session.clone(),
            operation: n,
        })
    }
    fn end(&mut self, clean: bool) {
        self.active = false;
        self.poisoned |= !clean;
    }
}
fn owner(info: &SessionInfo) -> io::Result<display::Owner> {
    crate::object::validate_object_name(&info.profile).map_err(invalid)?;
    if info.profile != info.profile.to_ascii_uppercase() {
        return Err(invalid("Canonical channel profile required"));
    }
    Ok(display::Owner {
        session: SessionId::try_from(info.job_id.clone()).map_err(invalid)?,
        uid: info.uid,
        profile: info.profile.clone(),
    })
}
fn offer(info: &SessionInfo, route: &Route) -> Response {
    Response {
        session: Some(info.clone()),
        tables: vec![ResultTable {
            columns: vec!["L400DSPF1".into(), "OPERATION".into()],
            rows: vec![vec![Some("1".into()), Some(route.operation.to_string())]],
        }],
        version: PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: HANDOFF.into(),
    }
}
fn offered(r: &Response) -> io::Result<Option<Route>> {
    let marked = r.message == HANDOFF
        || r.tables
            .iter()
            .any(|t| t.columns.first().is_some_and(|s| s == "L400DSPF1"));
    if !marked {
        return Ok(None);
    }
    if r.version != PROTOCOL_VERSION
        || !r.succeeded()
        || r.message != HANDOFF
        || r.tables.len() != 1
    {
        return Err(invalid("Malformed display handoff"));
    }
    let t = &r.tables[0];
    if t.columns != ["L400DSPF1", "OPERATION"]
        || t.rows.len() != 1
        || t.rows[0].len() != 2
        || t.rows[0][0].as_deref() != Some("1")
    {
        return Err(invalid("Display handoff shape/version"));
    }
    let text = t.rows[0][1]
        .as_deref()
        .ok_or_else(|| invalid("Missing display operation"))?;
    let n = text
        .parse::<u64>()
        .ok()
        .and_then(NonZeroU64::new)
        .filter(|n| n.to_string() == text)
        .ok_or_else(|| invalid("Noncanonical display operation"))?;
    let o = owner(
        r.session
            .as_ref()
            .ok_or_else(|| invalid("Missing bound display session"))?,
    )?;
    Ok(Some(Route {
        job: o.session,
        operation: n,
    }))
}
/// Real JobTransport with lazy handoff. Catalogue checks and record preflight
/// may fail before any bytes; after start every completion is explicit once.
pub struct ExchangeChannel<'a> {
    wire: JobTransport<&'a mut dyn Duplex>,
    operations: &'a mut Operations,
    info: SessionInfo,
    route: Route,
    started: bool,
    ended: bool,
}
impl<'a> ExchangeChannel<'a> {
    pub fn new(
        io: &'a mut dyn Duplex,
        operations: &'a mut Operations,
        info: SessionInfo,
        expected: &display::Owner,
    ) -> io::Result<Self> {
        if owner(&info)? != *expected {
            return Err(invalid("Caller/display channel owner mismatch"));
        }
        let route = operations.begin(expected)?;
        Ok(Self {
            wire: JobTransport::new(io, route.clone()),
            operations,
            info,
            route,
            started: false,
            ended: false,
        })
    }
    fn fail(&mut self) {
        self.ended = true;
        self.operations.end(false);
    }
    pub fn complete(
        &mut self,
        outcome: Result<&display::Completion, &display::Error>,
    ) -> Result<(), String> {
        if self.ended {
            return Err("Display completion already ended; no replay".into());
        }
        if !self.started {
            self.ended = true;
            self.operations.end(true);
            return Ok(());
        }
        let close = match outcome {
            Ok(display::Completion::Cancelled) => Close::Cancelled,
            Ok(display::Completion::EndOfInput) => Close::EndOfInput,
            Ok(_) => Close::Accepted,
            Err(_) => Close::Failed,
        };
        match self.wire.finish(close) {
            Ok(()) => {
                self.ended = true;
                self.operations.end(true);
                Ok(())
            }
            Err(e) => {
                self.fail();
                Err(e.to_string())
            }
        }
    }
    pub fn settle(&mut self) -> io::Result<()> {
        if !self.started && !self.ended {
            self.ended = true;
            self.operations.end(true);
        }
        if !self.ended {
            self.fail();
        }
        if self.operations.is_poisoned() {
            Err(invalid("Display channel unusable; no command resumption"))
        } else {
            Ok(())
        }
    }
}
impl Transport for ExchangeChannel<'_> {
    fn present(&mut self, frame: &Frame, help: Option<&str>) -> Result<(), String> {
        if self.ended {
            return Err("Display already ended".into());
        }
        if !self.started {
            self.started = true;
            if let Err(e) = write_frame(&mut self.wire.0.channel, &offer(&self.info, &self.route)) {
                self.fail();
                return Err(e.to_string());
            }
        }
        self.wire.present_frame(frame, help).map_err(|e| {
            self.fail();
            e.to_string()
        })
    }
    fn read(&mut self) -> Result<Input, String> {
        self.wire.read_input().map_err(|e| {
            self.fail();
            e.to_string()
        })
    }
}
/// Finite terminal pump. UI callback renders and yields one typed input. Errors
/// close the owning RuntimeSession; no implicit cancel, reconnect or Drop I/O.
pub fn pump(
    io: &mut dyn Duplex,
    route: Route,
    ui: &mut impl FnMut(&Frame, Option<&str>) -> io::Result<Input>,
) -> io::Result<Close> {
    let mut wire = TerminalTransport::new(io, route);
    for _ in 0..=MAX_EVENTS {
        match wire.receive().map_err(invalid)? {
            Notification::Present { frame, help } => {
                wire.reply(ui(&frame, help.as_deref())?).map_err(invalid)?
            }
            Notification::Closed(c) => return Ok(c),
        }
    }
    Err(invalid("Display terminal event limit"))
}
/// Client metadata belongs to the existing socket/descriptor capability. It is
/// used to reject adoption, not to authenticate arbitrary response JSON.
#[derive(Debug, Default)]
pub struct Replies {
    bound: Option<display::Owner>,
    last_operation: u64,
}
impl Replies {
    pub fn observe(&mut self, r: &Response) -> io::Result<()> {
        if r.version != PROTOCOL_VERSION {
            return Err(invalid("Unsupported command response"));
        }
        if let Some(info) = &r.session {
            let current = owner(info)?;
            if self.bound.as_ref().is_some_and(|old| old != &current) {
                return Err(invalid("Runtime job/UID/profile changed; no adoption"));
            }
            self.bound = Some(current);
        }
        Ok(())
    }
    pub fn is_bound(&self) -> bool {
        self.bound.is_some()
    }
    pub fn read(
        &mut self,
        io: &mut dyn Duplex,
        ui: &mut impl FnMut(&Frame, Option<&str>) -> io::Result<Input>,
    ) -> io::Result<Response> {
        if !self.is_bound() {
            return Err(invalid(
                "Existing channel session binding required before interactive CALL",
            ));
        }
        for _ in 0..=MAX_EVENTS {
            let r: Response = read_frame(io)?;
            self.observe(&r)?;
            let Some(route) = offered(&r)? else {
                return Ok(r);
            };
            if self.bound.as_ref().is_none_or(|o| o.session != route.job)
                || route.operation.get() <= self.last_operation
            {
                return Err(invalid("Display operation reused or owner unavailable"));
            }
            self.last_operation = route.operation.get();
            pump(io, route, ui)?;
        }
        Err(invalid("Display operation count exceeds command bound"))
    }
}

#[cfg(test)]
pub(crate) mod tests;
