//! Real in-memory configuration backend for isolated component fixtures only.
use super::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct FixtureBackend {
    state: Arc<Mutex<State>>,
}
impl Backend for FixtureBackend {
    fn load(&self) -> io::Result<State> {
        Ok(self
            .state
            .lock()
            .map_err(|_| io::Error::other("Pool fixture lock poisoned"))?
            .clone())
    }
    fn compare_exchange(&mut self, expected_revision: u64, next: State) -> io::Result<()> {
        next.validate()?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| io::Error::other("Pool fixture lock poisoned"))?;
        if state.revision != expected_revision {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Pool fixture revision changed; no retry",
            ));
        }
        if expected_revision.checked_add(1) != Some(next.revision)
            || (state.domain.is_some() && state.domain != next.domain)
        {
            return Err(invalid("Invalid pool fixture domain/revision transition"));
        }
        *state = next;
        Ok(())
    }
}
