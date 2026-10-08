//! Server-owned execution context. Never populated from wire credentials.

use crate::auth::L400Identity;
use std::cell::RefCell;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) struct ExecutionContext {
    pub identity: L400Identity,
    pub root: PathBuf,
    pub qtemp: PathBuf,
    pub current_library: String,
    pub library_list: Vec<String>,
}

thread_local! {
    static CURRENT: RefCell<Option<ExecutionContext>> = const { RefCell::new(None) };
}

pub(crate) fn current() -> Option<ExecutionContext> {
    CURRENT.with(|current| current.borrow().clone())
}

pub(crate) fn with_context<T>(context: &ExecutionContext, operation: impl FnOnce() -> T) -> T {
    struct Restore(Option<ExecutionContext>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|current| *current.borrow_mut() = self.0.take());
        }
    }
    let previous = CURRENT.with(|current| current.replace(Some(context.clone())));
    let _restore = Restore(previous);
    operation()
}
