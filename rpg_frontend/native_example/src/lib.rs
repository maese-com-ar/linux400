//! RPG source is lowered by build.rs and compiled by Rust, before execution.
pub mod local_record_buffers {
    include!(concat!(env!("OUT_DIR"), "/local_record_buffers.rs"));
}
pub mod local_record_sql {
    include!(concat!(env!("OUT_DIR"), "/local_record_sql.rs"));
}
pub mod local_structures {
    include!(concat!(env!("OUT_DIR"), "/local_structures.rs"));
}
pub mod local_structure_sql {
    include!(concat!(env!("OUT_DIR"), "/local_structure_sql.rs"));
}
pub mod dds_response {
    include!(concat!(env!("OUT_DIR"), "/dds_response.rs"));
}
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

pub mod sql_local_hosts {
    include!(concat!(env!("OUT_DIR"), "/sql_local_hosts.rs"));
}

pub mod sql_body {
    include!(concat!(env!("OUT_DIR"), "/sql_body.rs"));
}

pub mod sql_procedures {
    include!(concat!(env!("OUT_DIR"), "/sql_procedures.rs"));
}

pub mod sql_effects {
    include!(concat!(env!("OUT_DIR"), "/sql_effects.rs"));
}

pub mod sql_alias_outputs {
    include!(concat!(env!("OUT_DIR"), "/sql_alias_outputs.rs"));
}

pub mod sql_expression {
    include!(concat!(env!("OUT_DIR"), "/sql_expression.rs"));
}

pub mod record_input {
    include!(concat!(env!("OUT_DIR"), "/record_input.rs"));
}
pub mod record_mutations {
    include!(concat!(env!("OUT_DIR"), "/record_mutations.rs"));
}
pub mod record_edges {
    include!(concat!(env!("OUT_DIR"), "/record_edges.rs"));
}

pub mod record_files {
    include!(concat!(env!("OUT_DIR"), "/record_files.rs"));
}

pub mod sql_records {
    include!(concat!(env!("OUT_DIR"), "/sql_records.rs"));
}

pub mod column_records {
    include!(concat!(env!("OUT_DIR"), "/column_records.rs"));
}
pub mod column_invoice {
    include!(concat!(env!("OUT_DIR"), "/column_invoice.rs"));
}
pub mod column_control {
    include!(concat!(env!("OUT_DIR"), "/column_control.rs"));
}

pub mod debug_values {
    include!(concat!(env!("OUT_DIR"), "/debug_values.rs"));
}

pub mod record_port {
    include!(concat!(env!("OUT_DIR"), "/record_port.rs"));
}
