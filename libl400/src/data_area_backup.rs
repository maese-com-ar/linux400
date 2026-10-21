//! Cold typed data-area backup through the shared current data-area contract.
pub use crate::service::data_area::backup::{
    Summary, capture, restore, restore_with_library, verify,
};
