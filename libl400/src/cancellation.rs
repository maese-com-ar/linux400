//! Cooperative service cancellation; never derived from client parameters.
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) mod end_ack;

thread_local! {
    static JOB: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    static CURRENT: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    static DEADLINE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static PEER: std::cell::Cell<Option<std::os::fd::RawFd>> = const { std::cell::Cell::new(None) };
}

/// Observation priority is explicit cancellation, elapsed deadline, then peer loss.
/// A reason describes this observation, not an assertion that other causes are absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    ExplicitCancellation,
    ElapsedDeadline,
    PeerDisconnected,
}

fn job_requested() -> bool {
    JOB.with(|job| {
        job.borrow()
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    })
}

// Any non-owned cause prevents classification as an acknowledged owned stop.
// This check also catches peer loss when reason() prioritizes the job flag.
pub(crate) fn ambient_requested() -> bool {
    CURRENT.with(|flag| {
        flag.borrow()
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }) || DEADLINE.with(|deadline| {
        deadline
            .get()
            .is_some_and(|time| std::time::Instant::now() >= time)
    }) || PEER.with(|peer| {
        peer.get().is_some_and(|fd| {
            let mut descriptor = libc::pollfd {
                fd,
                events: 0,
                revents: 0,
            };
            unsafe {
                libc::poll(&mut descriptor, 1, 0);
            }
            descriptor.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
        })
    })
}

pub(crate) fn reason() -> Option<Reason> {
    if ambient_requested() {
        end_ack::note_unowned_failure();
    }
    if CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }) || JOB.with(|job| {
        job.borrow()
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }) {
        #[cfg(test)]
        crate::execution_witness::cancellation_observed(Reason::ExplicitCancellation);
        return Some(Reason::ExplicitCancellation);
    }
    if DEADLINE.with(|deadline| {
        deadline
            .get()
            .is_some_and(|time| std::time::Instant::now() >= time)
    }) {
        #[cfg(test)]
        crate::execution_witness::cancellation_observed(Reason::ElapsedDeadline);
        return Some(Reason::ElapsedDeadline);
    }
    if PEER.with(|peer| {
        peer.get().is_some_and(|fd| {
            let mut descriptor = libc::pollfd {
                fd,
                events: 0,
                revents: 0,
            };
            unsafe {
                libc::poll(&mut descriptor, 1, 0);
            }
            descriptor.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0
        })
    }) {
        #[cfg(test)]
        crate::execution_witness::cancellation_observed(Reason::PeerDisconnected);
        return Some(Reason::PeerDisconnected);
    }
    None
}

pub(crate) fn requested() -> bool {
    reason().is_some()
}

/// The owned descriptor remains valid until its thread-local binding is restored.
/// A write half-close permits a final response; full disconnect cancels the job.
pub(crate) fn peer<T>(monitor: std::os::unix::net::UnixStream, operation: impl FnOnce() -> T) -> T {
    use std::os::fd::AsRawFd;
    struct Restore(Option<std::os::fd::RawFd>);
    impl Drop for Restore {
        fn drop(&mut self) {
            PEER.with(|peer| peer.set(self.0));
        }
    }
    let _restore = Restore(PEER.with(|peer| peer.replace(Some(monitor.as_raw_fd()))));
    operation()
}

pub(crate) fn deadline<T>(duration: std::time::Duration, operation: impl FnOnce() -> T) -> T {
    struct Restore(Option<std::time::Instant>);
    impl Drop for Restore {
        fn drop(&mut self) {
            DEADLINE.with(|deadline| deadline.set(self.0));
        }
    }
    let previous = DEADLINE.with(|deadline| {
        let end = std::time::Instant::now() + duration;
        let old = deadline.get();
        deadline.set(Some(old.map_or(end, |parent| parent.min(end))));
        old
    });
    let _restore = Restore(previous);
    operation()
}

pub(crate) fn cancel_current() {
    CURRENT.with(|current| {
        if let Some(flag) = current.borrow().as_ref() {
            flag.store(true, Ordering::Release);
        }
    });
}

/// Independent executor cancellation augments daemon scope and outer deadlines.
pub(crate) fn job_scope<T>(flag: Arc<AtomicBool>, operation: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            JOB.with(|job| *job.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(JOB.with(|job| job.replace(Some(flag))));
    operation()
}

pub(crate) fn scope<T>(flag: Arc<AtomicBool>, operation: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<AtomicBool>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|current| *current.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(CURRENT.with(|current| current.replace(Some(flag))));
    operation()
}

/// Internal delivery guard borrows the existing effective deadline; never client-set.
pub(crate) fn bound_deadline() -> Option<std::time::Instant> {
    DEADLINE.with(std::cell::Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn job_cancellation_augments_daemon_scope_without_extending_deadlines() {
        let daemon = Arc::new(AtomicBool::new(false));
        let job = Arc::new(AtomicBool::new(false));
        scope(daemon.clone(), || {
            job_scope(job.clone(), || {
                assert!(!requested());
                daemon.store(true, Ordering::Release);
                assert!(requested());
                daemon.store(false, Ordering::Release);
                job.store(true, Ordering::Release);
                assert_eq!(reason(), Some(Reason::ExplicitCancellation));
                job.store(false, Ordering::Release);
                deadline(std::time::Duration::ZERO, || {
                    assert_eq!(reason(), Some(Reason::ElapsedDeadline))
                });
            })
        });
        assert!(!requested());
        assert!(std::panic::catch_unwind(|| job_scope(job, || panic!("fixture unwind"))).is_err());
        assert!(!requested());
    }

    #[test]
    fn reasons_distinguish_deadline_peer_and_explicit_cancellation() {
        let (monitor, client) = std::os::unix::net::UnixStream::pair().unwrap();
        let flag = Arc::new(AtomicBool::new(false));
        scope(flag.clone(), || {
            peer(monitor, || {
                assert_eq!(reason(), None);
                drop(client);
                assert_eq!(reason(), Some(Reason::PeerDisconnected));
                deadline(std::time::Duration::ZERO, || {
                    assert_eq!(reason(), Some(Reason::ElapsedDeadline));
                    flag.store(true, Ordering::Release);
                    assert_eq!(reason(), Some(Reason::ExplicitCancellation));
                    flag.store(false, Ordering::Release);
                });
                assert_eq!(reason(), Some(Reason::PeerDisconnected));
            })
        });
        assert_eq!(reason(), None);
    }

    #[test]
    fn deadline_and_peer_bindings_restore_after_unwinding() {
        let (monitor, _client) = std::os::unix::net::UnixStream::pair().unwrap();
        assert!(
            std::panic::catch_unwind(|| peer(monitor, || {
                deadline(std::time::Duration::ZERO, || {
                    assert_eq!(reason(), Some(Reason::ElapsedDeadline));
                    panic!("fixture panic");
                });
            }))
            .is_err()
        );
        assert_eq!(reason(), None);
    }

    #[test]
    fn disconnect_cancels_only_the_bound_job_and_preserves_write_half_close() {
        let (monitor, client) = std::os::unix::net::UnixStream::pair().unwrap();
        peer(monitor, || {
            assert!(!requested());
            client.shutdown(std::net::Shutdown::Write).unwrap();
            assert!(!requested());
            client.shutdown(std::net::Shutdown::Both).unwrap();
            assert!(requested());
        });
        assert!(!requested());
    }
    #[test]
    fn nested_deadline_cannot_extend_parent_and_restores_after_return() {
        assert!(!requested());
        deadline(std::time::Duration::ZERO, || {
            assert!(requested());
            deadline(std::time::Duration::from_secs(30), || assert!(requested()));
        });
        assert!(!requested());
    }
    #[test]
    fn cancellation_is_shared_but_scope_restores_the_calling_thread() {
        let flag = Arc::new(AtomicBool::new(false));
        scope(flag.clone(), || {
            assert!(!requested());
            let other = flag.clone();
            std::thread::spawn(move || scope(other, cancel_current))
                .join()
                .unwrap();
            assert!(requested());
            scope(Arc::new(AtomicBool::new(false)), || assert!(!requested()));
            assert!(requested());
        });
        assert!(!requested());
    }
}
