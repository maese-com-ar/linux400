//! RPG source is lowered by build.rs and compiled by Rust, before execution.
pub mod records {
    include!(concat!(env!("OUT_DIR"), "/records.rs"));
}
pub mod arithmetic {
    include!(concat!(env!("OUT_DIR"), "/arithmetic.rs"));
}
pub mod conditions {
    include!(concat!(env!("OUT_DIR"), "/conditions.rs"));
}
pub mod overflow {
    include!(concat!(env!("OUT_DIR"), "/overflow.rs"));
}
pub mod precision_error {
    include!(concat!(env!("OUT_DIR"), "/precision_error.rs"));
}
pub mod arithmetic_error {
    include!(concat!(env!("OUT_DIR"), "/arithmetic_error.rs"));
}
pub mod text_error {
    include!(concat!(env!("OUT_DIR"), "/text_error.rs"));
}
pub mod empty {
    include!(concat!(env!("OUT_DIR"), "/empty.rs"));
}
pub mod smallint {
    include!(concat!(env!("OUT_DIR"), "/smallint.rs"));
}
