//! Shared invocation budget. Extracted without changing existing charge rules.
use super::{Error, Limits, invalid};

pub(super) struct Budget {
    pub(super) work: u64,
    pub(super) calls: u32,
    pub(super) depth: usize,
    pub(super) stack: Vec<usize>,
    pub(super) local_depth: usize,
    pub(super) rejected: bool,
}

#[cfg(test)]
#[path = "budget/tests.rs"]
mod tests;
impl Budget {
    /// A local CL invocation borrows this exact invocation's work/call/depth.
    /// No new limits, stack root, refund or independent Budget is constructed.
    pub(super) fn enter_cl(&mut self) -> Result<(), Error> {
        self.check()?;
        if self.calls == 0 || self.stack.len() + self.local_depth >= self.depth {
            self.rejected = true;
            return Err(invalid("Shared CL calls/depth exhausted"));
        }
        self.work(1)?;
        self.calls -= 1;
        self.local_depth += 1;
        Ok(())
    }
    pub(super) fn new(l: Limits) -> Result<Self, Error> {
        if !(1..=1_000_000).contains(&l.work)
            || !(1..=4096).contains(&l.calls)
            || !(1..=8).contains(&l.depth)
        {
            return Err(invalid("Shared work1..1000000/calls1..4096/depth1..8"));
        }
        Ok(Self {
            work: l.work,
            calls: l.calls,
            depth: l.depth,
            stack: vec![],
            local_depth: 0,
            rejected: false,
        })
    }
    pub(super) fn check(&self) -> Result<(), Error> {
        if self.rejected {
            Err(invalid("Shared invocation rejected; no acceptance"))
        } else {
            Ok(())
        }
    }
    pub(super) fn work(&mut self, units: u64) -> Result<(), Error> {
        self.check()?;
        if units == 0 || units > self.work {
            self.rejected = true;
            return Err(invalid("Shared work budget exhausted/invalid charge"));
        }
        self.work -= units;
        Ok(())
    }
    pub(super) fn enter(&mut self, node: usize) -> Result<(), Error> {
        self.check()?;
        if self.calls == 0
            || self.stack.len() + self.local_depth >= self.depth
            || self.stack.contains(&node)
        {
            self.rejected = true;
            return Err(invalid("Shared calls/depth/reentry rejected"));
        }
        self.work(1)?;
        self.calls -= 1;
        self.stack.push(node);
        Ok(())
    }
}
