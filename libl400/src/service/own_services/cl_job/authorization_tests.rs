use super::complete_authorization;
use crate::cancellation;
use std::{
    io,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn expect_interruption(during_validation: impl FnOnce()) {
    let mut effect = false;
    let result = complete_authorization(|| {
        during_validation();
        Ok(())
    })
    .map(|()| effect = true);
    assert!(!effect, "cancelled CL validation admitted the next effect");
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
}

#[test]
fn job_or_service_cancelled_during_validation_cannot_start_an_effect() {
    let job = Arc::new(AtomicBool::new(false));
    cancellation::job_scope(job.clone(), || {
        expect_interruption(|| job.store(true, Ordering::Release));
    });
    cancellation::scope(Arc::new(AtomicBool::new(false)), || {
        expect_interruption(cancellation::cancel_current);
    });
    complete_authorization(|| Ok(())).unwrap();
}

#[test]
fn validation_checks_the_effective_deadline_and_peer_before_returning_success() {
    cancellation::deadline(Duration::ZERO, || expect_interruption(|| ()));
    let (server, client) = UnixStream::pair().unwrap();
    cancellation::peer(server, || {
        client.shutdown(std::net::Shutdown::Write).unwrap();
        complete_authorization(|| Ok(())).unwrap();
        expect_interruption(|| drop(client));
    });
    complete_authorization(|| Ok(())).unwrap();
}

#[test]
fn cancellation_does_not_reclassify_an_authority_error() {
    cancellation::scope(Arc::new(AtomicBool::new(false)), || {
        let error = complete_authorization(|| {
            cancellation::cancel_current();
            Err(io::Error::from_raw_os_error(libc::EACCES))
        })
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::EACCES));
    });
}
