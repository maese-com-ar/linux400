//! Fault scheduling around REAL product operations, never replacement IO/types.
use std::cell::RefCell;
type Hook = Box<dyn FnMut(&str, &str)>;
thread_local! { static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) }; }
pub(crate) fn with_observer<T>(
    observer: impl FnMut(&str, &str) + 'static,
    run: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Hook>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HOOK.with(|h| *h.borrow_mut() = self.0.take());
        }
    }
    let previous = HOOK.with(|h| h.replace(Some(Box::new(observer))));
    let _restore = Restore(previous);
    run()
}
pub(super) fn observe(stage: &str, sql: &str) {
    let hook = HOOK.with(|h| h.take());
    if let Some(mut hook) = hook {
        hook(stage, sql);
        HOOK.with(|h| *h.borrow_mut() = Some(hook));
    }
}

// Controlled scheduling delays around REAL futures/handles. This does not
// simulate a PostgreSQL transport timeout or shorten production deadlines.
thread_local! {static CLOSE_DELAYS:std::cell::Cell<(bool,bool)>=const{std::cell::Cell::new((false,false))};}
pub(crate) fn with_close_delays<T>(cancel: bool, collect: bool, run: impl FnOnce() -> T) -> T {
    struct Restore((bool, bool));
    impl Drop for Restore {
        fn drop(&mut self) {
            CLOSE_DELAYS.with(|s| s.set(self.0));
        }
    }
    let previous = CLOSE_DELAYS.with(|s| s.replace((cancel, collect)));
    let _restore = Restore(previous);
    run()
}
pub(super) async fn close_delay(phase: &str) {
    let delay = CLOSE_DELAYS.with(|s| {
        if phase == "cancel" {
            s.get().0
        } else {
            s.get().1
        }
    });
    if delay {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}
