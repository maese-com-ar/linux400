//! Cooperative service cancellation; never derived from client parameters.
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

thread_local! {
    static CURRENT: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    static DEADLINE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static PEER: std::cell::Cell<Option<std::os::fd::RawFd>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn requested() -> bool {
    CURRENT.with(|current| {
        current
            .borrow()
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

#[cfg(test)]
mod tests {
    use super::*;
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
