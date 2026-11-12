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

/// Refresh only the current authenticated scope after the same job's library
/// transition. The enclosing with_context guard still restores its caller.
/// Identity/root/QTEMP changes cannot be smuggled in as a library transition.
pub(crate) fn update_scoped_context(
    previous: &ExecutionContext,
    next: &ExecutionContext,
) -> std::io::Result<()> {
    CURRENT.with(|slot| {
        let mut scope = slot.borrow_mut();
        let current = scope
            .as_mut()
            .ok_or_else(|| std::io::Error::other("Authenticated context scope absent"))?;
        if current.root != previous.root
            || current.identity != previous.identity
            || current.qtemp != previous.qtemp
            || current.current_library != previous.current_library
            || current.library_list != previous.library_list
            || next.root != previous.root
            || next.identity != previous.identity
            || next.qtemp != previous.qtemp
        {
            return Err(std::io::Error::other("Authenticated context scope changed"));
        }
        *current = next.clone();
        Ok(())
    })
}
