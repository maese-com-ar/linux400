//! Report-program configuration and inherited-job entry. No installed activation.
use super::*;
pub use l400_format_file::program_config::{Config, Layout, MAX_CONFIG_BYTES, Rpg, Sum};
mod entry;
pub use entry::{Transport, run_inherited, run_with_transport};
#[cfg(test)]
mod tests;
