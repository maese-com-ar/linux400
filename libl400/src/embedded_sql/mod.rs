//! Parameterized SQL over the existing authenticated job channel. No connection setup.
pub(crate) mod commands;
mod driver;
mod entry;
mod record_channel;
pub use record_channel::RecordChannel;
mod server;
pub mod wire;
pub use driver::{InheritedJob, JobDriver, Transport};
pub use entry::{Context, Entry, run_with_transport};
pub use l400_rpg_frontend::cobol_sql::CobolSqlProgram;
pub use l400_sql_session as session;
pub use server::{Backend, Server};

#[cfg(test)]
mod tests;

pub(crate) use driver::ParkedDriver;
