//! Finite memory byte channels only: no sockets, threads, installed runtime or F09.
use super::*;
use crate::{
    display_exchange::{CatalogSession, CatalogedExchange, ProgramData},
    service::{
        ResultTable,
        activation::binder::imports::resources::{Display, DisplayLoan},
    },
};
use l400_dspf::{Event, Values};
use l400_format_file::{CompiledFile, FileName, Kind};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
const SOURCE: &str = include_str!("../../../../format_bindings/tests/response_native/display.dds");
fn info() -> SessionInfo {
    SessionInfo {
        job_id: "1234567890abcdef1234567890abcdef".into(),
        uid: 1234,
        profile: "FIXTURE".into(),
        current_library: "APP".into(),
        library_list: vec!["APP".into()],
    }
}
fn response() -> Response {
    Response {
        version: PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message: "Done".into(),
        session: Some(info()),
        tables: vec![],
    }
}
struct Catalog {
    model: CompiledFile,
    reads: usize,
    deny_at: Option<usize>,
}
impl Catalog {
    fn new() -> Self {
        Self {
            model: CompiledFile::compile(
                FileName::new("APP", "DISPLAY").unwrap(),
                Kind::Display,
                SOURCE,
            )
            .unwrap(),
            reads: 0,
            deny_at: None,
        }
    }
}
impl CatalogSession for Catalog {
    fn display_snapshot(&mut self, _: &str) -> io::Result<Response> {
        self.reads += 1;
        let mut r = response();
        if self.deny_at == Some(self.reads) {
            r.code = "CPF9802".into();
            return Ok(r);
        }
        let b = self.model.manifest();
        r.tables = vec![ResultTable {
            columns: ["DSPF", "OBJID", "SHA256", "MANIFEST"]
                .map(String::from)
                .to_vec(),
            rows: vec![vec![
                Some("APP/DISPLAY".into()),
                Some("own-display".into()),
                Some(crate::spool::digest(&b)),
                Some(String::from_utf8(b.to_vec()).unwrap()),
            ]],
        }];
        Ok(r)
    }
}
fn layout() -> Layout {
    Layout {
        layout_version: 1,
        lines: 24,
        columns: 80,
        format: "FORM".into(),
        subfile: None,
        max_events: 8,
    }
}
fn data() -> ProgramData {
    ProgramData {
        values: Values::from([
            ("TITLE".into(), "Caller".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        rows: vec![],
    }
}
#[derive(Clone, Default)]
struct Pipe {
    input: Rc<RefCell<VecDeque<u8>>>,
    output: Rc<RefCell<VecDeque<u8>>>,
}
impl Read for Pipe {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let mut q = self.input.borrow_mut();
        let n = b.len().min(q.len()).min(7);
        for x in &mut b[..n] {
            *x = q.pop_front().unwrap();
        }
        Ok(n)
    }
}
impl Write for Pipe {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = b.len().min(11);
        self.output.borrow_mut().extend(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[derive(Default)]
struct Seen {
    bytes: Vec<u8>,
    frames: usize,
    closes: Vec<Close>,
    routes: Vec<u64>,
}
struct Script {
    job: Pipe,
    peer: Pipe,
    terminal: Option<TerminalTransport<Pipe>>,
    events: VecDeque<Input>,
    seen: Rc<RefCell<Seen>>,
    fail_finish: bool,
}
impl Script {
    fn new(events: impl IntoIterator<Item = Input>) -> Self {
        let a = Pipe::default();
        let b = Pipe {
            input: a.output.clone(),
            output: a.input.clone(),
        };
        Self {
            job: a,
            peer: b,
            terminal: None,
            events: events.into_iter().collect(),
            seen: Rc::default(),
            fail_finish: false,
        }
    }
}
impl Read for Script {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.job.read(b)
    }
}
impl Write for Script {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.job.write(b)?;
        self.seen.borrow_mut().bytes.extend(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        if self.terminal.is_none() {
            let r: Response = read_frame(&mut self.peer)?;
            let route = offered(&r)?.expect("explicit handoff");
            self.seen.borrow_mut().routes.push(route.operation.get());
            self.terminal = Some(TerminalTransport::new(self.peer.clone(), route));
            return Ok(());
        }
        match self.terminal.as_mut().unwrap().receive().map_err(invalid)? {
            Notification::Present { .. } => {
                self.seen.borrow_mut().frames += 1;
                self.terminal
                    .as_mut()
                    .unwrap()
                    .reply(self.events.pop_front().expect("finite scripted event"))
                    .map_err(invalid)?;
            }
            Notification::Closed(c) => {
                self.seen.borrow_mut().closes.push(c);
                self.terminal = None;
                if self.fail_finish {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "synthetic finish flush failed",
                    ));
                }
            }
        }
        Ok(())
    }
}
fn run(
    s: &mut Script,
    ops: &mut Operations,
    c: &mut Catalog,
    d: &mut ProgramData,
) -> Result<display::Completion, display::Error> {
    let p = CatalogedExchange::prepare(c, "APP/DISPLAY", layout().plan().unwrap(), 8).unwrap();
    let own = p.owner().clone();
    let mut x = ExchangeChannel::new(s, ops, info(), &own).unwrap();
    let result = DisplayLoan::new("SCREEN".into(), p, c, &mut x)
        .unwrap()
        .with_completion(|x, r| x.complete(r))
        .run(d, &mut |_| Ok(vec![]));
    let settled = x.settle();
    if result.is_ok() {
        settled.unwrap();
    }
    result
}
#[test]
fn caller_records_cf_ca_cancel_and_eof_use_one_exclusive_finite_channel() {
    for (input, close, changed) in [
        (Input::Event(Event::Function(17)), Close::Accepted, true),
        (Input::Event(Event::Function(12)), Close::Accepted, false),
        (Input::Cancel, Close::Cancelled, false),
        (Input::EndOfInput, Close::EndOfInput, false),
    ] {
        let mut s = Script::new([Input::Event(Event::Replace("12.34".into())), input]);
        let mut o = Operations::default();
        let mut c = Catalog::new();
        let mut d = data();
        let result = run(&mut s, &mut o, &mut c, &mut d).unwrap();
        assert_eq!(s.seen.borrow().closes, [close]);
        assert_eq!(s.seen.borrow().frames, 2);
        assert!(!o.is_poisoned());
        assert_eq!(d.values["AMOUNT"], if changed { "12.34" } else { "1.00" });
        assert!(matches!(
            (close, result),
            (Close::Accepted, _)
                | (Close::Cancelled, display::Completion::Cancelled)
                | (Close::EndOfInput, display::Completion::EndOfInput)
        ));
    }
}
#[test]
fn same_channel_advances_operation_and_client_pump_reads_the_final_response() {
    let mut s = Script::new([Input::Event(Event::Function(17)), Input::Cancel]);
    let mut o = Operations::default();
    for _ in 0..2 {
        run(&mut s, &mut o, &mut Catalog::new(), &mut data()).unwrap();
    }
    assert_eq!(s.seen.borrow().routes, [1, 2]);
    let mut bytes = s.seen.borrow().bytes.clone();
    write_frame(&mut bytes, &response()).unwrap();
    struct Replay {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }
    impl Read for Replay {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.input.read(b)
        }
    }
    impl Write for Replay {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.output.extend(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut replay = Replay {
        input: io::Cursor::new(bytes),
        output: vec![],
    };
    let mut replies = Replies::default();
    replies.observe(&response()).unwrap();
    let mut n = 0;
    let result = replies
        .read(&mut replay, &mut |_, _| {
            n += 1;
            Ok(if n == 1 {
                Input::Event(Event::Function(17))
            } else {
                Input::Cancel
            })
        })
        .unwrap();
    assert!(result.succeeded());
    assert_eq!(n, 2);
    assert_eq!(replies.last_operation, 2);
    assert!(!replay.output.is_empty());
}
#[test]
fn failed_final_flush_cannot_publish_caller_records_or_resume_commands() {
    let mut s = Script::new([
        Input::Event(Event::Replace("42.00".into())),
        Input::Event(Event::Function(17)),
    ]);
    s.fail_finish = true;
    let mut o = Operations::default();
    let mut d = data();
    let original = d.clone();
    assert!(run(&mut s, &mut o, &mut Catalog::new(), &mut d).is_err());
    assert_eq!(d, original);
    assert!(o.is_poisoned());
    let count = s.seen.borrow().bytes.len();
    assert!(ExchangeChannel::new(&mut s, &mut o, info(), &owner(&info()).unwrap()).is_err());
    assert_eq!(s.seen.borrow().bytes.len(), count);
}
#[test]
fn catalog_denial_after_input_fails_without_copy_or_replay() {
    let mut s = Script::new([
        Input::Event(Event::Replace("7.00".into())),
        Input::Event(Event::Function(17)),
    ]);
    let mut o = Operations::default();
    let mut c = Catalog::new();
    c.deny_at = Some(4);
    let mut d = data();
    let original = d.clone();
    assert!(run(&mut s, &mut o, &mut c, &mut d).is_err());
    assert_eq!(d, original);
    assert_eq!(s.seen.borrow().closes, [Close::Failed]);
    assert_eq!(s.seen.borrow().frames, 1);
}
#[test]
fn owner_sequence_and_malformed_handoffs_are_rejected_without_adoption() {
    let own = owner(&info()).unwrap();
    let mut o = Operations::default();
    let r = o.begin(&own).unwrap();
    o.end(true);
    let mut foreign = own.clone();
    foreign.uid += 1;
    assert!(o.begin(&foreign).is_err());
    let mut bad = offer(&info(), &r);
    bad.tables[0].rows[0][1] = Some("01".into());
    assert!(offered(&bad).is_err());
    let mut replies = Replies::default();
    replies.observe(&response()).unwrap();
    let mut changed = response();
    changed.session.as_mut().unwrap().uid += 1;
    assert!(replies.observe(&changed).is_err());
    let mut bytes = vec![];
    write_frame(&mut bytes, &offer(&info(), &r)).unwrap();
    let mut cursor = io::Cursor::new(bytes);
    replies.last_operation = 1;
    assert!(
        replies
            .read(&mut cursor, &mut |_, _| panic!(
                "no terminal input on reuse"
            ))
            .is_err()
    );
}
#[test]
fn unused_display_has_no_io_and_unfinished_started_display_stays_terminal() {
    let mut s = Script::new([]);
    let mut o = Operations::default();
    {
        let mut x = ExchangeChannel::new(&mut s, &mut o, info(), &owner(&info()).unwrap()).unwrap();
        x.settle().unwrap();
    }
    assert!(s.seen.borrow().bytes.is_empty());
    assert!(!o.is_poisoned());
    {
        let x = ExchangeChannel::new(&mut s, &mut o, info(), &owner(&info()).unwrap()).unwrap();
        drop(x);
    }
    assert!(o.is_poisoned());
    assert!(s.seen.borrow().bytes.is_empty());
}

/// Shared isolated fixture: real channel and DisplayLoan, never a service entry.
pub(crate) fn with_loan<R>(
    c: &mut impl CatalogSession,
    info: SessionInfo,
    events: impl IntoIterator<Item = Input>,
    body: impl FnOnce(&mut dyn Display) -> R,
) -> (R, Vec<Close>) {
    let mut script = Script::new(events);
    let mut ops = Operations::default();
    let p = CatalogedExchange::prepare(c, "APP/DISPLAY", layout().plan().unwrap(), 8).unwrap();
    let own = p.owner().clone();
    let result = {
        let mut t = ExchangeChannel::new(&mut script, &mut ops, info, &own).unwrap();
        let r = {
            let mut d = DisplayLoan::new("SCREEN".into(), p, c, &mut t)
                .unwrap()
                .with_completion(|t, r| t.complete(r));
            body(&mut d)
        };
        t.settle().unwrap();
        r
    };
    assert!(!ops.is_poisoned());
    let closes = script.seen.borrow().closes.clone();
    (result, closes)
}
