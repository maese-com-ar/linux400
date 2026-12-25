//! One absolute frame deadline; partial progress never renews CALL time.
use crate::service::{self, Response};
use std::io::{self, Write};
use std::time::Instant;

pub(super) fn write(
    stream: &mut std::os::unix::net::UnixStream,
    response: &Response,
    deadline: Option<Instant>,
    mut cancelled: impl FnMut(bool) -> bool,
) -> io::Result<()> {
    let Some(deadline) = deadline else {
        return service::write_frame(stream, response);
    };
    let old = stream.write_timeout()?;
    let sent = (|| {
        let payload = serde_json::to_vec(response)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if payload.is_empty() || payload.len() > service::MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Frame size out of range",
            ));
        }
        let mut frame = Vec::with_capacity(payload.len() + 4);
        frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frame.extend_from_slice(&payload);
        let mut position = 0;
        loop {
            if cancelled(position == frame.len()) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "CL delivery cancelled; no replay",
                ));
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        "CL frame deadline elapsed; no replay",
                    )
                })?;
            if position == frame.len() {
                return Ok(());
            }
            stream.set_write_timeout(Some(old.map_or(remaining, |old| old.min(remaining))))?;
            match stream.write(&frame[position..]) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "CL frame stopped; no replay",
                    ));
                }
                Ok(count) => position += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    if cancelled(false) {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "CL delivery cancelled; no replay",
                        ));
                    }
                    if Instant::now() >= deadline {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "CL frame deadline elapsed; no replay",
                        ));
                    }
                    return Err(error);
                }
            }
        }
    })();
    let restored = stream.set_write_timeout(old);
    sent.and(restored)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Read,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };
    fn response(message: String) -> Response {
        Response {
            version: service::PROTOCOL_VERSION,
            code: "CPF0000".into(),
            message,
            session: None,
            tables: vec![],
        }
    }
    #[derive(Clone, Copy, Debug)]
    enum ReaderExit {
        Consumed,
        Discarded,
        ShutdownWithPendingData,
    }

    // The whole tiny frame fits in a fresh socket. Make the reader exit
    // after send() but before its sender resumes, without scheduling sleeps.
    fn exit_at_final_check(how: ReaderExit, stop: Option<Arc<AtomicBool>>) -> io::Result<()> {
        use std::os::unix::net::UnixStream;

        let (mut writer, reader) = UnixStream::pair()?;
        let mut peer = Some(reader);
        let old = Some(Duration::from_secs(1));
        writer.set_write_timeout(old)?;
        let mut checked = false;
        let result = crate::cancellation::peer(writer.try_clone()?, || {
            write(
                &mut writer,
                &response("complete".into()),
                Some(Instant::now() + Duration::from_secs(2)),
                |complete| {
                    if complete {
                        assert!(!checked);
                        checked = true;
                        let reader = peer.as_mut().unwrap();
                        reader.set_nonblocking(true).unwrap();
                        match how {
                            ReaderExit::Consumed => {
                                let reply: Response = service::read_frame(reader).unwrap();
                                assert_eq!(reply.message, "complete");
                                drop(peer.take());
                            }
                            ReaderExit::Discarded => {
                                let mut header = [0; 4];
                                reader.read_exact(&mut header).unwrap();
                                assert!(u32::from_be_bytes(header) > 0);
                                drop(peer.take());
                            }
                            ReaderExit::ShutdownWithPendingData => {
                                reader.shutdown(std::net::Shutdown::Both).unwrap();
                            }
                        }
                        if let Some(flag) = &stop {
                            flag.store(true, Ordering::Release);
                        }
                    }
                    crate::cancellation::delivery_cancelled(complete)
                },
            )
        });
        assert!(checked);
        assert_eq!(writer.write_timeout()?, old);
        result
    }

    #[test]
    fn reader_can_close_after_consuming_the_complete_reply() {
        exit_at_final_check(ReaderExit::Consumed, None).unwrap();
    }

    #[test]
    fn discarded_payload_or_pending_output_still_interrupts_the_writer() {
        for how in [ReaderExit::Discarded, ReaderExit::ShutdownWithPendingData] {
            let err = exit_at_final_check(how, None).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Interrupted, "{how:?}");
        }
    }

    #[test]
    fn final_peer_close_cannot_hide_a_job_or_service_stop() {
        for job in [true, false] {
            let flag = Arc::new(AtomicBool::new(false));
            let send = || exit_at_final_check(ReaderExit::Consumed, Some(flag.clone()));
            let result = if job {
                crate::cancellation::job_scope(flag.clone(), send)
            } else {
                crate::cancellation::scope(flag.clone(), send)
            };
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        }
    }

    #[test]
    fn slow_partial_reader_cannot_reset_the_original_frame_deadline() {
        let (mut writer, mut reader) = std::os::unix::net::UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let child_stop = stop.clone();
        let child = std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_millis(250);
            let mut buffer = [0u8; 1024];
            while !child_stop.load(Ordering::Acquire) && Instant::now() < end {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(_) => (),
                    Err(e)
                        if [io::ErrorKind::WouldBlock, io::ErrorKind::TimedOut]
                            .contains(&e.kind()) => {}
                    Err(_) => break,
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let result = write(
            &mut writer,
            &response("x".repeat(512 * 1024)),
            Some(Instant::now() + Duration::from_millis(80)),
            |_| false,
        );
        stop.store(true, Ordering::Release);
        child.join().unwrap();
        assert_eq!(
            result.unwrap_err().kind(),
            io::ErrorKind::TimedOut,
            "Frame deadline must survive partial progress"
        );
        assert_eq!(writer.write_timeout().unwrap(), None);
    }
    #[test]
    fn normal_framing_without_candidate_deadline_is_unchanged() {
        let (mut writer, mut reader) = std::os::unix::net::UnixStream::pair().unwrap();
        let value = response("exact frame".into());
        write(&mut writer, &value, None, |_| false).unwrap();
        let actual: Response = service::read_frame(&mut reader).unwrap();
        assert_eq!(actual.message, value.message);
        assert_eq!(actual.code, value.code);
    }
    #[test]
    fn cancellation_at_a_partial_write_boundary_stops_without_replay() {
        let (mut writer, _reader) = std::os::unix::net::UnixStream::pair().unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let other = cancelled.clone();
        let child = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            other.store(true, Ordering::Release);
        });
        let result = write(
            &mut writer,
            &response("x".repeat(512 * 1024)),
            Some(Instant::now() + Duration::from_millis(80)),
            |_| cancelled.load(Ordering::Acquire),
        );
        child.join().unwrap();
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(writer.write_timeout().unwrap(), None);
    }
}
