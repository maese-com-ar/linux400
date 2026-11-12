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
