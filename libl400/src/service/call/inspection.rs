//! One cooperative invocation on the job's existing display channel. Only
//! ordinary instrumented RPG entries can stop. The application never sees
//! the terminal descriptor or chooses which source file to open.
mod panel;

use super::{KernelGuard, Request, RwLock, Session, invalid};
use crate::{
    auth::L400Authority,
    display_exchange::{Completion, DisplayTransport, Owner},
    display_transport::channel::{DisplayEvent, DisplayInput, Duplex, ExchangeChannel, Operations},
    service::{
        self, Response, command_catalog, own_services::Job, program_view::DebugSource, source,
    },
};
use l400_rpg_frontend::native::inspection::{Control, MAX_PACKET, MAX_STOPS, Stop};
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    os::unix::{fs::MetadataExt, net::UnixStream},
    path::{Path, PathBuf},
    time::Duration,
};

pub(in crate::service) fn requested(arguments: &[String]) -> bool {
    crate::cl::parse_fields(&arguments.join(" ")).is_ok_and(|f| f.contains_key("BRKPT"))
}

pub(super) fn authorize(session: &Session) -> io::Result<()> {
    command_catalog::authorize_compiled(session, "CALL")?;
    command_catalog::authorize_compiled(session, "DSPPGM")
}

struct Grant {
    path: PathBuf,
    file: File,
    version: (u64, u64, u64, i64, i64),
    source: DebugSource,
}

fn version(m: &Metadata) -> (u64, u64, u64, i64, i64) {
    (m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec())
}

impl Grant {
    fn read(&self) -> io::Result<String> {
        let identity = crate::auth::L400Identity::from_env();
        let lib = self
            .path
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("Missing RPG library"))?;
        service::catalog::library_authority(lib, L400Authority::Use).map_err(invalid)?;
        if version(&self.file.metadata()?) != self.version
            || version(&fs::symlink_metadata(&self.path)?) != self.version
            || !crate::auth::check_authority_for_identity(&self.path, &identity, L400Authority::All)
                .map_err(invalid)?
        {
            return Err(invalid(
                "Program changed or *ALL authority unavailable during inspection",
            ));
        }
        let (file, member) = self
            .source
            .reference
            .strip_suffix(')')
            .and_then(|s| s.split_once('('))
            .ok_or_else(|| invalid("Missing captured source"))?;
        let current = source::read_for_compilation(file, member).map_err(invalid)?;
        if current.file_id != self.source.file_id
            || current.reference != self.source.reference
            || crate::spool::digest(current.content.as_bytes()) != self.source.digest
        {
            return Err(invalid(
                "RPG source changed since compilation. Review and recompile.",
            ));
        }
        Ok(current.content)
    }
}

/// Respect the execution deadline even if the operator leaves a partial
/// terminal reply. The command stream is exclusively borrowed for this CALL.
struct Terminal<'a> {
    io: &'a mut dyn Duplex,
    timer: UnixStream,
}
impl Read for Terminal<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let original = self.timer.read_timeout()?;
        loop {
            if crate::cancellation::requested() {
                return Err(invalid("RPG inspection interrupted"));
            }
            let remaining = crate::cancellation::bound_deadline()
                .and_then(|end| end.checked_duration_since(std::time::Instant::now()))
                .filter(|d| !d.is_zero())
                .ok_or_else(|| invalid("RPG inspection deadline expired"))?;
            self.timer
                .set_read_timeout(Some(remaining.min(Duration::from_millis(500))))?;
            let result = self.io.read(bytes);
            self.timer.set_read_timeout(original)?;
            if !matches!(&result, Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
            {
                return result;
            }
        }
    }
}
impl Write for Terminal<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.io.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.io.flush()
    }
}

pub(super) struct Live<'a> {
    channel: ExchangeChannel<'a>,
    program: String,
    spec: String,
    control: Control,
    grant: Option<Grant>,
    sequence: u32,
    cancelled: Option<Completion>,
}

impl Live<'_> {
    pub(super) fn breakpoints(&self) -> &str {
        &self.spec
    }

    pub(super) fn bind(&mut self, path: &Path, file: &File, source: DebugSource) -> io::Result<()> {
        if self.grant.is_some() {
            return Err(invalid("Debug invocation already bound"));
        }
        let grant = Grant {
            path: path.to_owned(),
            file: file.try_clone()?,
            version: version(&file.metadata()?),
            source,
        };
        grant.read()?;
        self.grant = Some(grant);
        Ok(())
    }

    pub(super) fn check(
        &self,
        session: &Session,
        lock: &RwLock<()>,
        guard: Option<&KernelGuard>,
    ) -> io::Result<String> {
        if crate::cancellation::requested() || session.call_depth != 1 {
            return Err(invalid("Inspection cancelled or job changed"));
        }
        let _read = lock
            .try_read()
            .map_err(|_| invalid("Catalog busy during inspection"))?;
        if let Some(guard) = guard {
            guard.check()?;
        }
        session.lifetime.check_root(&session.context.root)?;
        if service::filesystem::pending(&session.context.root)? {
            return Err(invalid("Catalog pending during inspection"));
        }
        authorize(session)?;
        let grant = self
            .grant
            .as_ref()
            .ok_or_else(|| invalid("No verified RPG program"))?;
        crate::context::with_context(&session.context, || grant.read())
    }

    pub(super) fn exchange(
        &mut self,
        session: &Session,
        lock: &RwLock<()>,
        guard: Option<&KernelGuard>,
        request: Request,
        broker: &mut UnixStream,
    ) -> io::Result<()> {
        let [packet] = request.arguments.as_slice() else {
            return Err(invalid("Expected one statement snapshot"));
        };
        if request.version != service::PROTOCOL_VERSION
            || !request.structured
            || self.cancelled.is_some()
            || self.sequence >= MAX_STOPS
            || packet.len() > MAX_PACKET
        {
            return Err(invalid("Invalid or excessive inspection traffic"));
        }
        let stop: Stop =
            serde_json::from_str(packet).map_err(|_| invalid("Malformed inspection snapshot"))?;
        if stop.sequence != self.sequence + 1
            || (!self.control.step && !self.control.points.contains(&stop.line))
        {
            return Err(invalid("Unexpected RPG statement stop"));
        }
        self.sequence += 1;
        // A catalog lock protects each recheck. No lock spans operator input.
        let source = self.check(session, lock, guard)?;
        let program = self.program.clone();
        let panel = panel::Panel::new(&program, &session.job_id, &source, &stop)?;
        let mut page = 0;
        let mut status = String::new();
        let mut accepted = false;
        let mut help = None;
        for _ in 0..256 {
            self.check(session, lock, guard)?;
            self.channel
                .present(&panel.frame(page, &self.control, &status), help.take())
                .map_err(invalid)?;
            let event = self.channel.read().map_err(invalid)?;
            self.check(session, lock, guard)?;
            if matches!(event, DisplayInput::Event(DisplayEvent::Function(1))) {
                help = Some(panel::HELP);
                continue;
            }
            let closing = match &event {
                DisplayInput::Cancel => Completion::Cancelled,
                DisplayInput::EndOfInput => Completion::EndOfInput,
                // An accepted F3 or F12 exits this display. The final CALL
                // response separately reports the cancelled calculation.
                DisplayInput::Event(_) => Completion::Exited,
            };
            if let Some(advance) = panel.input(event, &mut page, &mut status, &mut self.control) {
                accepted = true;
                if !advance {
                    self.cancelled = Some(closing);
                }
                break;
            }
        }
        if !accepted {
            return Err(invalid("Inspection input bound reached"));
        }
        let answer = if self.cancelled.is_some() {
            "CANCEL".into()
        } else {
            serde_json::to_string(&self.control).map_err(invalid)?
        };
        broker.set_nonblocking(false)?;
        let result = service::write_frame(broker, &Response::status("CPF0000", answer));
        broker.set_nonblocking(true)?;
        result
    }
}

pub(in crate::service) struct Plan {
    args: Vec<String>,
    program: String,
    control: Control,
    spec: String,
}

pub(in crate::service) fn plan(args: &[String]) -> io::Result<Plan> {
    let tokens = crate::cl::tokenize(&args.join(" ")).map_err(invalid)?;
    crate::cl::validate_arguments(&tokens).map_err(invalid)?;
    let mut fields = crate::cl::parse_fields(&tokens.join(" ")).map_err(invalid)?;
    let spec = fields
        .remove("BRKPT")
        .ok_or_else(|| invalid("BRKPT required"))?;
    let control = Control::start(&spec).map_err(invalid)?;
    let args: Vec<_> = tokens
        .into_iter()
        .filter(|t| {
            !t.split_once('(')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case("BRKPT"))
        })
        .collect();
    let (program, library, _) = super::parameters(&args)?;
    if !fields
        .get("DSPMODE")
        .is_some_and(|m| m.eq_ignore_ascii_case("*CHANNEL"))
        || library.is_some()
        || !program.split_once('/').is_some_and(|(lib, name)| {
            [lib, name]
                .iter()
                .all(|n| crate::object::validate_object_name(n).is_ok())
        })
    {
        return Err(invalid(
            "BRKPT requires PGM(LIB/NAME) and DSPMODE(*CHANNEL)",
        ));
    }
    Ok(Plan {
        args,
        program,
        control,
        spec,
    })
}

pub(in crate::service) fn execute(
    session: &mut Session,
    args: &[String],
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
    resources: &mut Job,
    channel: Option<&mut dyn Duplex>,
) -> io::Result<String> {
    if session.control.is_some() || session.call_depth != 0 || session.resource_job.is_some() {
        return Err(invalid("BRKPT requires a direct interactive CALL"));
    }
    let Plan {
        args,
        program,
        control,
        spec,
    } = plan(args)?;
    let info = session.info();
    let owner = Owner {
        session: crate::scheduler::SessionId::try_from(info.job_id.clone()).map_err(invalid)?,
        uid: info.uid,
        profile: info.profile.clone(),
    };
    let mut terminal = Terminal {
        io: channel.ok_or_else(|| invalid("Inspection needs the existing terminal channel"))?,
        timer: session
            .writer_channel
            .as_ref()
            .ok_or_else(|| invalid("Missing authenticated terminal"))?
            .try_clone()?,
    };
    let mut ops = std::mem::replace(&mut resources.display_operations, Operations::poisoned());
    let result = (|| {
        let channel = ExchangeChannel::new(&mut terminal, &mut ops, info, &owner)?;
        let mut live = Live {
            channel,
            program,
            spec,
            control,
            grant: None,
            sequence: 0,
            cancelled: None,
        };
        let result = super::execute_entry(
            session,
            &args,
            lock,
            guard,
            resources,
            None,
            Some(&mut live),
        )
        .and_then(|output| {
            if live.sequence == 0 {
                return Err(invalid("No native statement stop was recorded"));
            }
            Ok(output)
        });
        let outcome = if let Some(reason) = &live.cancelled {
            Ok(reason.clone())
        } else if result.is_err() {
            Err(crate::display_exchange::Error::Protocol(
                "Inspection ended without a result".into(),
            ))
        } else {
            Ok(Completion::Exited)
        };
        live.channel.complete(outcome.as_ref()).map_err(invalid)?;
        live.channel.settle()?;
        if live.cancelled.is_some() {
            return Err(invalid(
                "RPG inspection cancelled before the selected statement",
            ));
        }
        result
    })();
    resources.display_operations = ops;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_direct_qualified_call_can_request_native_stops() {
        for bad in [
            "PGM(QGPL/P) BRKPT(*ENTRY)",
            "PGM(QGPL/P) DSPMODE(*NONE) BRKPT(1)",
            "PGM(P) DSPMODE(*CHANNEL) BRKPT(1)",
            "PGM(QGPL/P) LIB(QGPL) DSPMODE(*CHANNEL) BRKPT(2)",
            "PGM(QGPL/P) DSPMODE(*CHANNEL) BRKPT(1 1)",
            "PGM(QGPL/P) DSPMODE(*CHANNEL) BRKPT(1) BRKPT(2)",
            "PGM(QGPL/P) DSPMODE(*CHANNEL) BRKPT(*ENTRY) DEBUG(*YES)",
            "PGM(QGPL/P) DSPMODE(*CHANNEL) PARM('BRKPT(1)')",
        ] {
            assert!(plan(&[bad.into()]).is_err(), "{bad}");
        }
        let request = plan(&[
            "PGM(QGPL/DEMO) PARM('BRKPT(2)' 'two words')".into(),
            "brkpt(5 12) DSPMODE(*CHANNEL)".into(),
        ])
        .unwrap();
        assert_eq!(request.control.points, [5, 12]);
        assert_eq!(
            super::super::parameters(&request.args).unwrap().2,
            ["BRKPT(2)", "two words"]
        );
    }

    #[test]
    fn partial_input_cannot_extend_the_deadline_or_change_later_timeouts() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        let saved = Some(Duration::from_secs(7));
        server.set_read_timeout(saved).unwrap();
        client.write_all(b"a").unwrap();
        let timer = server.try_clone().unwrap();
        crate::cancellation::deadline(Duration::from_millis(25), || {
            let mut terminal = Terminal {
                io: &mut server,
                timer,
            };
            assert!(terminal.read_exact(&mut [0; 2]).is_err());
        });
        assert_eq!(server.read_timeout().unwrap(), saved);
        client.write_all(b"b").unwrap();
        let mut next = [0];
        server.read_exact(&mut next).unwrap();
        assert_eq!(&next, b"b");
    }
}
