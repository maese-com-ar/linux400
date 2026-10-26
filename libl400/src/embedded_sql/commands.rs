//! Trusted handoff to commands on the same physical job. The explicit record
//! channel carries only bounded L400RCD; no engine selector, credential, new
//! physical scope, replay or cleanup API.
use super::wire::{Fault, Tx};
use crate::service::CommandOutput;

pub(crate) struct CommandReply {
    pub scope: u64,
    pub transaction: Tx,
    pub usable: bool,
    /// Complete snapshot of this scope's still-owned SQL aliases. Never adopts
    /// backend portals. Record handles remain owned by the existing job backend.
    pub cursors: Vec<String>,
    pub result: Result<CommandOutput, Fault>,
}
pub(crate) trait CommandTransport {
    fn command(&mut self, scope: u64, command: &str, raw: &str) -> Result<CommandReply, Fault>;
}
pub(crate) fn handles(command: &str) -> bool {
    matches!(
        command,
        "STRSQL"
            | "CRTPF"
            | "CRTLF"
            | "DSPPFM"
            | "DSPFFD"
            | "DSPFD"
            | "DSPDBR"
            | "WRTPFM"
            | "ADDPFM"
            | "CLRPFM"
            | "L400RCD"
            | "OVRDBF"
            | "DLTOVR"
            | "DSPOVR"
    )
}

/// Internal operation supplied by authenticated host routing, not deserializable.
pub(crate) struct Command<'a> {
    pub name: &'a str,
    pub raw: &'a str,
}
impl<'a, T: super::Transport + CommandTransport> l400_sql_session::CommandDriver<Command<'a>>
    for super::JobDriver<T>
{
    type Output = CommandOutput;
    fn command(&mut self, command: Command<'a>) -> Result<Self::Output, l400_sql_session::Failure> {
        self.command(command.name, command.raw)
    }
}
