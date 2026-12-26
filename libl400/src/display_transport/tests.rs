//! In-memory byte pipes only. No sockets, threads, service, installed main or F09.
use super::*;
use l400_dspf::{DisplayPlan, Record, ScreenSize, Session, SubfilePlan, Values};
use l400_format_bindings::{
    ResponseBinding,
    response::exchange::{Completion, Exchange, ProgramData},
};
use std::{cell::RefCell, collections::VecDeque, rc::Rc};
const SOURCE: &str = include_str!("../../../format_bindings/tests/response_native/display.dds");
fn route() -> Route {
    Route {
        job: SessionId::try_from("1234567890abcdef1234567890abcdef".to_owned()).unwrap(),
        operation: NonZeroU64::new(1).unwrap(),
    }
}
fn plan() -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(24, 80).unwrap(),
        format: "FORM".into(),
        subfile: None,
    }
}
fn data() -> ProgramData {
    ProgramData {
        values: Values::from([
            ("TITLE".into(), "Channel".into()),
            ("AMOUNT".into(), "1.00".into()),
        ]),
        rows: vec![],
    }
}
fn frame() -> Frame {
    let def = l400_dspf::parse(SOURCE).unwrap();
    Session::new(&def, plan(), data().values, vec![])
        .unwrap()
        .render()
}
#[derive(Clone)]
struct Pipe {
    input: Rc<RefCell<VecDeque<u8>>>,
    output: Rc<RefCell<VecDeque<u8>>>,
    writes: Rc<RefCell<usize>>,
    reads: Rc<RefCell<usize>>,
}
fn pair() -> (Pipe, Pipe) {
    let a = Rc::new(RefCell::new(VecDeque::new()));
    let b = Rc::new(RefCell::new(VecDeque::new()));
    (
        Pipe {
            input: a.clone(),
            output: b.clone(),
            writes: Rc::default(),
            reads: Rc::default(),
        },
        Pipe {
            input: b,
            output: a,
            writes: Rc::default(),
            reads: Rc::default(),
        },
    )
}
impl Read for Pipe {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        *self.reads.borrow_mut() += 1;
        let mut q = self.input.borrow_mut();
        let n = out.len().min(q.len()).min(3);
        for x in &mut out[..n] {
            *x = q.pop_front().unwrap()
        }
        Ok(n)
    }
}
impl Write for Pipe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        *self.writes.borrow_mut() += 1;
        let n = bytes.len().min(2);
        self.output.borrow_mut().extend(&bytes[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[derive(Default)]
struct Seen {
    frames: Vec<Frame>,
    help: Vec<Option<String>>,
    closed: Vec<Close>,
}
struct Script {
    job: Pipe,
    terminal: TerminalTransport<Pipe>,
    inputs: VecDeque<Input>,
    seen: Rc<RefCell<Seen>>,
}
impl Script {
    fn new(inputs: impl IntoIterator<Item = Input>) -> (Self, Rc<RefCell<Seen>>) {
        let (a, b) = pair();
        let seen = Rc::new(RefCell::new(Seen::default()));
        (
            Self {
                job: a,
                terminal: TerminalTransport::new(b, route()),
                inputs: inputs.into_iter().collect(),
                seen: seen.clone(),
            },
            seen,
        )
    }
}
impl Read for Script {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.job.read(b)
    }
}
impl Write for Script {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.job.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        match self.terminal.receive().map_err(io::Error::other)? {
            Notification::Present { frame, help } => {
                self.seen.borrow_mut().frames.push(frame);
                self.seen.borrow_mut().help.push(help);
                let input = self
                    .inputs
                    .pop_front()
                    .expect("explicit fixture event required");
                self.terminal.reply(input).map_err(io::Error::other)?;
            }
            Notification::Closed(c) => self.seen.borrow_mut().closed.push(c),
        }
        Ok(())
    }
}
#[test]
fn real_exchange_and_rpg_consumer_cross_both_roles_and_fragmented_bytes() {
    let binding = ResponseBinding::compile(SOURCE, "FORM", None).unwrap();
    let program = l400_rpg_frontend::Program::compile(include_str!(
        "../../../rpg_frontend/examples/dds_response.rpgle"
    ))
    .unwrap();
    let adapter = program
        .bind_response(&binding, "REPLY", "MAIN", None)
        .unwrap();
    let x = Exchange::new(binding, plan(), 8).unwrap();
    let (script, seen) = Script::new([
        Input::Event(Event::Replace("9007199254740992.03".into())),
        Input::Event(Event::Function(17)),
    ]);
    let mut job = JobTransport::new(script, route());
    let mut d = data();
    let Completion::Function { wire, .. } = x.run(&mut d, &mut job, |_| Ok(vec![])).unwrap() else {
        panic!("CF required")
    };
    job.finish(Close::Accepted).unwrap();
    let result = program
        .execute_response(
            &adapter,
            &wire,
            l400_rpg_frontend::response::RowSelection::None,
        )
        .unwrap();
    assert_eq!(result.text("RESULT.VALUE").unwrap(), "9007199254740992.04");
    let observed = seen.borrow();
    assert_eq!(observed.frames.len(), 2);
    assert_eq!(observed.closed, [Close::Accepted]);
    assert_eq!(observed.frames[0], frame());
    assert!(
        observed.frames[1]
            .lines
            .iter()
            .any(|s| s.contains("9007199254740992.03"))
    );
}
#[test]
fn ca_cancel_and_explicit_end_of_input_remain_distinct_without_data_copy() {
    for (input, close) in [
        (Input::Event(Event::Function(12)), Close::Accepted),
        (Input::Cancel, Close::Cancelled),
        (Input::EndOfInput, Close::EndOfInput),
    ] {
        let x = Exchange::new(
            ResponseBinding::compile(SOURCE, "FORM", None).unwrap(),
            plan(),
            8,
        )
        .unwrap();
        let (script, seen) = Script::new([Input::Event(Event::Replace("bad".into())), input]);
        let mut job = JobTransport::new(script, route());
        let mut d = data();
        let original = d.clone();
        let result = x
            .run(&mut d, &mut job, |_| {
                panic!("no validation on CA/cancel/EOF")
            })
            .unwrap();
        match close {
            Close::Accepted => assert!(
                matches!(result,Completion::Function{response,..} if response.data.is_none())
            ),
            Close::Cancelled => assert_eq!(result, Completion::Cancelled),
            Close::EndOfInput => assert_eq!(result, Completion::EndOfInput),
            _ => unreachable!(),
        };
        job.finish(close).unwrap();
        assert_eq!(d, original);
        assert_eq!(seen.borrow().closed, [close]);
    }
}
#[test]
fn invalid_cf_presents_actual_validation_errors_then_accepts_enter() {
    let x = Exchange::new(
        ResponseBinding::compile(SOURCE, "FORM", None).unwrap(),
        plan(),
        8,
    )
    .unwrap();
    let (script, seen) = Script::new([
        Input::Event(Event::Replace("bad".into())),
        Input::Event(Event::Function(17)),
        Input::Event(Event::Replace("2.25".into())),
        Input::Event(Event::Enter),
    ]);
    let mut job = JobTransport::new(script, route());
    let mut d = data();
    assert!(matches!(
        x.run(&mut d, &mut job, |_| Ok(vec![])).unwrap(),
        Completion::Enter(_)
    ));
    job.finish(Close::Accepted).unwrap();
    assert_eq!(d.values["AMOUNT"], "2.25");
    assert!(!seen.borrow().frames[2].errors.is_empty());
    assert_eq!(seen.borrow().frames.len(), 4);
}
#[test]
fn all_existing_event_variants_roundtrip_without_reinterpreting_function_keys() {
    let events = [
        Event::Replace("".into()),
        Event::Character('~'),
        Event::Backspace,
        Event::Left,
        Event::Right,
        Event::Delete,
        Event::Insert,
        Event::Reset,
        Event::EraseEnd,
        Event::FieldExit,
        Event::FieldPlus,
        Event::FieldMinus,
        Event::Tab,
        Event::BackTab,
        Event::Up,
        Event::Down,
        Event::PageUp,
        Event::PageDown,
        Event::Home,
        Event::End,
        Event::Enter,
        Event::Function(1),
        Event::Function(24),
    ];
    for event in events {
        let (a, b) = pair();
        let mut job = JobTransport::new(a, route());
        let mut terminal = TerminalTransport::new(b, route());
        job.present_frame(&frame(), Some("Existing help")).unwrap();
        let Notification::Present { help, .. } = terminal.receive().unwrap() else {
            panic!()
        };
        assert_eq!(help.as_deref(), Some("Existing help"));
        terminal.reply(Input::Event(event.clone())).unwrap();
        assert_eq!(job.read_input().unwrap(), Input::Event(event));
        job.finish(Close::Failed).unwrap();
        assert_eq!(
            terminal.receive().unwrap(),
            Notification::Closed(Close::Failed)
        );
    }
}
#[test]
fn real_subfile_images_preserve_regions_selection_pages_and_error_targets() {
    let def = l400_dspf::parse(SOURCE).unwrap();
    let mut p = plan();
    p.subfile = Some(SubfilePlan {
        format: "ROW".into(),
        first_line: 6,
        page_size: 1,
        capacity: 4,
    });
    let rows = ["A1", "A2"].map(|id| Record {
        id: id.into(),
        values: Values::from([
            ("CODE".into(), id.into()),
            ("QTY".into(), "0".into()),
            ("NET".into(), "1.01".into()),
        ]),
    });
    let mut s = Session::new(&def, p, data().values, rows.into()).unwrap();
    s.event(Event::PageDown).unwrap();
    s.submit_with(|_| {
        Ok(vec![FieldError {
            target: Target::Subfile {
                id: "A2".into(),
                field: "NET".into(),
            },
            message: "Row validation".into(),
        }])
    })
    .unwrap();
    let f = s.render();
    assert_eq!((f.page, f.pages), (2, 2));
    assert_eq!(f.selected_id.as_deref(), Some("A2"));
    assert_eq!(
        f.errors[0].target,
        Target::Subfile {
            id: "A2".into(),
            field: "NET".into()
        }
    );
    let (a, b) = pair();
    let mut job = JobTransport::new(a, route());
    let mut terminal = TerminalTransport::new(b, route());
    job.present_frame(&f, None).unwrap();
    assert_eq!(
        terminal.receive().unwrap(),
        Notification::Present {
            frame: f,
            help: None
        }
    );
}
fn incoming(message: Message, sequence: u32) -> Envelope {
    Envelope {
        protocol: "L400DSP1".into(),
        job: route().job,
        operation: route().operation,
        sequence,
        message,
    }
}
fn send(pipe: &mut Pipe, e: Envelope) {
    write_frame(pipe, &e).unwrap()
}
#[test]
fn wrong_job_operation_sequence_version_or_direction_poison_without_second_read() {
    for mode in 0..6 {
        let (a, mut b) = pair();
        let reads = a.reads.clone();
        let mut job = JobTransport::new(a, route());
        job.present_frame(&frame(), None).unwrap();
        let _: Envelope = read_frame(&mut b).unwrap();
        let mut e = incoming(Message::Input(Key::Enter), 1);
        match mode {
            0 => {
                e.job = SessionId::try_from("abcdef1234567890abcdef1234567890".to_owned()).unwrap()
            }
            1 => e.operation = NonZeroU64::new(2).unwrap(),
            2 => e.sequence = 0,
            3 => e.sequence = 2,
            4 => e.protocol = "OTHER".into(),
            _ => e.message = Message::Closed(Close::Failed),
        }
        send(&mut b, e);
        assert!(matches!(job.read_input(), Err(Error::Protocol(_))));
        let count = *reads.borrow();
        assert!(matches!(job.read_input(), Err(Error::State)));
        assert_eq!(*reads.borrow(), count);
        assert!(job.finish(Close::Failed).is_err());
    }
}
#[test]
fn duplicate_or_unsolicited_input_and_presentation_are_rejected_by_phase() {
    let (a, b) = pair();
    let writes = a.writes.clone();
    let mut job = JobTransport::new(a, route());
    assert!(matches!(job.read_input(), Err(Error::State)));
    assert_eq!(*writes.borrow(), 0);
    let mut terminal = TerminalTransport::new(b, route());
    assert!(terminal.reply(Input::Cancel).is_err());
    let (a, b) = pair();
    let mut job = JobTransport::new(a, route());
    let mut terminal = TerminalTransport::new(b, route());
    job.present_frame(&frame(), None).unwrap();
    terminal.receive().unwrap();
    terminal.reply(Input::Event(Event::Enter)).unwrap();
    assert!(terminal.reply(Input::Event(Event::Enter)).is_err());
    job.read_input().unwrap();
    assert!(job.read_input().is_err());
    let (a, _) = pair();
    let mut job = JobTransport::new(a, route());
    job.present_frame(&frame(), None).unwrap();
    assert!(job.present_frame(&frame(), None).is_err());
}
#[test]
fn cancel_waits_for_matching_close_and_never_accepts_a_new_frame() {
    for next_frame in [false, true] {
        let (mut a, b) = pair();
        let mut terminal = TerminalTransport::new(b, route());
        send(
            &mut a,
            incoming(
                Message::Present(Box::new(Image::from_frame(&frame(), None))),
                1,
            ),
        );
        terminal.receive().unwrap();
        terminal.reply(Input::Cancel).unwrap();
        let _: Envelope = read_frame(&mut a).unwrap();
        send(
            &mut a,
            if next_frame {
                incoming(
                    Message::Present(Box::new(Image::from_frame(&frame(), None))),
                    2,
                )
            } else {
                incoming(Message::Closed(Close::Accepted), 1)
            },
        );
        assert!(terminal.receive().is_err());
    }
}
#[test]
fn malformed_size_json_unknown_fields_and_physical_eof_are_failures_not_input_eof() {
    for bytes in [
        vec![],
        vec![0, 0],
        vec![0, 0, 0, 0],
        ((crate::service::MAX_FRAME + 1) as u32)
            .to_be_bytes()
            .to_vec(),
        vec![0, 0, 0, 2, b'{'],
        vec![0, 0, 0, 1, b'!'],
    ] {
        let (a, b) = pair();
        a.input.borrow_mut().extend(bytes);
        let mut terminal = TerminalTransport::new(a, route());
        assert!(matches!(terminal.receive(), Err(Error::Io(_))));
        assert!(matches!(terminal.receive(), Err(Error::State)));
        drop(b);
    }
    let (mut a, b) = pair();
    let e = incoming(Message::Closed(Close::Failed), 0);
    let mut value = serde_json::to_value(e).unwrap();
    value["unexpected"] = serde_json::Value::Bool(true);
    write_frame(&mut a, &value).unwrap();
    assert!(matches!(
        TerminalTransport::new(b, route()).receive(),
        Err(Error::Io(_))
    ));
}
#[test]
fn invalid_input_text_function_and_image_bounds_are_not_delivered() {
    for input in [
        Input::Event(Event::Replace("X".repeat(133))),
        Input::Event(Event::Character('\u{1b}')),
        Input::Event(Event::Function(0)),
        Input::Event(Event::Function(25)),
    ] {
        let (a, b) = pair();
        let mut job = JobTransport::new(a, route());
        let writes = b.writes.clone();
        let mut terminal = TerminalTransport::new(b, route());
        job.present_frame(&frame(), None).unwrap();
        terminal.receive().unwrap();
        assert!(terminal.reply(input).is_err());
        assert_eq!(*writes.borrow(), 0);
    }
    for mode in 0..6 {
        let (a, _) = pair();
        let writes = a.writes.clone();
        let mut job = JobTransport::new(a, route());
        let mut f = frame();
        match mode {
            0 => f.lines[0] = "short".into(),
            1 => f.regions[0].width = usize::MAX,
            2 => f.cursor = Some((0, 0)),
            3 => f.pages = 4097,
            4 => f.selected_id = Some("bad id".into()),
            _ => {
                f.errors = vec![FieldError {
                    target: Target::Field("AMOUNT".into()),
                    message: "\u{1b}".into(),
                }]
            }
        };
        assert!(job.present_frame(&f, None).is_err());
        assert_eq!(*writes.borrow(), 0);
    }
}
#[test]
fn dropped_or_closed_endpoint_never_emits_cleanup_or_reconnects() {
    let (a, b) = pair();
    let writes = a.writes.clone();
    drop(JobTransport::new(a, route()));
    assert_eq!(*writes.borrow(), 0);
    drop(TerminalTransport::new(b, route()));
    let (a, b) = pair();
    let mut job = JobTransport::new(a, route());
    let mut terminal = TerminalTransport::new(b, route());
    job.finish(Close::Failed).unwrap();
    assert_eq!(
        terminal.receive().unwrap(),
        Notification::Closed(Close::Failed)
    );
    assert!(terminal.receive().is_err());
    assert!(job.present_frame(&frame(), None).is_err());
}
#[test]
fn partial_write_failure_poison_is_terminal_and_does_not_touch_program_records() {
    struct Broken {
        writes: usize,
    }
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("no read after write failure")
        }
    }
    impl Write for Broken {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            if self.writes == 1 {
                Ok(b.len().min(1))
            } else {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "synthetic cut"))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            panic!("no flush after cut")
        }
    }
    let x = Exchange::new(
        ResponseBinding::compile(SOURCE, "FORM", None).unwrap(),
        plan(),
        8,
    )
    .unwrap();
    let mut job = JobTransport::new(Broken { writes: 0 }, route());
    let mut d = data();
    let original = d.clone();
    assert!(x.run(&mut d, &mut job, |_| Ok(vec![])).is_err());
    assert_eq!(d, original);
    assert_eq!(job.0.channel.writes, 2);
    assert!(job.finish(Close::Failed).is_err());
    assert_eq!(job.0.channel.writes, 2);
}

#[test]
fn terminal_rejects_foreign_routes_invalid_images_and_skipped_sequences() {
    for mode in 0..7 {
        let (mut a, b) = pair();
        let mut e = incoming(
            Message::Present(Box::new(Image::from_frame(&frame(), None))),
            1,
        );
        match mode {
            0 => {
                e.job = SessionId::try_from("abcdef1234567890abcdef1234567890".to_owned()).unwrap()
            }
            1 => e.operation = NonZeroU64::new(2).unwrap(),
            2 => e.protocol = "OTHER".into(),
            3 => e.sequence = 0,
            4 => e.sequence = 2,
            5 => e.message = Message::Input(Key::Enter),
            _ => {
                if let Message::Present(ref mut image) = e.message {
                    image.lines[0] = "short".into()
                }
            }
        }
        send(&mut a, e);
        let reads = b.reads.clone();
        let writes = b.writes.clone();
        let mut terminal = TerminalTransport::new(b, route());
        assert!(matches!(terminal.receive(), Err(Error::Protocol(_))));
        let count = *reads.borrow();
        assert!(matches!(terminal.receive(), Err(Error::State)));
        assert_eq!(*reads.borrow(), count);
        assert_eq!(*writes.borrow(), 0);
    }
}

#[test]
fn job_rejects_invalid_input_wire_and_delayed_duplicate_response() {
    for key in [
        Key::Replace("X".repeat(133)),
        Key::Character('\u{1b}'),
        Key::Function(0),
        Key::Function(25),
    ] {
        let (a, mut b) = pair();
        let mut job = JobTransport::new(a, route());
        job.present_frame(&frame(), None).unwrap();
        let _: Envelope = read_frame(&mut b).unwrap();
        send(&mut b, incoming(Message::Input(key), 1));
        assert!(matches!(job.read_input(), Err(Error::Protocol(_))));
    }
    let (a, mut b) = pair();
    let mut job = JobTransport::new(a, route());
    job.present_frame(&frame(), None).unwrap();
    let _: Envelope = read_frame(&mut b).unwrap();
    send(&mut b, incoming(Message::Input(Key::Enter), 1));
    assert_eq!(job.read_input().unwrap(), Input::Event(Event::Enter));
    send(&mut b, incoming(Message::Input(Key::Enter), 1));
    job.present_frame(&frame(), None).unwrap();
    assert!(matches!(job.read_input(), Err(Error::Protocol(_))));
}

#[test]
fn event_limit_and_incompatible_finish_are_checked_before_channel_effects() {
    let (a, _) = pair();
    let writes = a.writes.clone();
    let mut job = JobTransport::new(a, route());
    job.0.sequence = MAX_EVENTS as u32;
    assert!(job.present_frame(&frame(), None).is_err());
    assert_eq!(*writes.borrow(), 0);
    let (a, _) = pair();
    let writes = a.writes.clone();
    let mut job = JobTransport::new(a, route());
    assert!(job.finish(Close::Accepted).is_err());
    assert_eq!(*writes.borrow(), 0);
    let (a, b) = pair();
    let mut job = JobTransport::new(a, route());
    let mut terminal = TerminalTransport::new(b, route());
    job.present_frame(&frame(), None).unwrap();
    terminal.receive().unwrap();
    terminal.reply(Input::EndOfInput).unwrap();
    job.read_input().unwrap();
    let count = *job.0.channel.writes.borrow();
    assert!(job.finish(Close::Cancelled).is_err());
    assert_eq!(*job.0.channel.writes.borrow(), count);
}
