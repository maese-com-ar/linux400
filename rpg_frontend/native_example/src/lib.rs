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

pub mod typed_procedures {
    include!(concat!(env!("OUT_DIR"), "/typed_procedures.rs"));
}

pub mod loops {
    include!(concat!(env!("OUT_DIR"), "/loops.rs"));
}

pub mod loop_limit {
    include!(concat!(env!("OUT_DIR"), "/loop_limit.rs"));
}

pub mod call_limit {
    include!(concat!(env!("OUT_DIR"), "/call_limit.rs"));
}

pub mod return_error {
    include!(concat!(env!("OUT_DIR"), "/return_error.rs"));
}

pub mod once_loops {
    include!(concat!(env!("OUT_DIR"), "/once_loops.rs"));
}

pub mod reference_expressions {
    include!(concat!(env!("OUT_DIR"), "/reference_expressions.rs"));
}
