//! Compatibility entry points; parsing/orchestration lives in data::commands.
use super::{Job, Result};
pub(super) use crate::data::commands::target;
use crate::service::CommandOutput;
pub fn manages_authority(job: &Job, raw: &str) -> Result<bool> {
    crate::data::commands::manages_authority(job, raw)
}
pub fn execute(job: &mut Job, command: &str, raw: &str, library: &str) -> Result<CommandOutput> {
    crate::data::commands::execute(job, command, raw, library)
}
