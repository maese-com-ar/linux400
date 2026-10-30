//! Concrete preliminary sources/builds and reviewed host embedding. No fixture
//! callback, synthetic pin, Approval minting, installation or runtime activation.
use super::{Program, ReviewedEmbedding, ReviewedServices, ScopedReviews};
use crate::{
    auth::L400Identity,
    compiler::service::{self as compiler, resources as build},
    service::activation::{
        Error,
        binder::{
            Arguments, Export, Mode, Parameter, Registry, Scalar,
            imports::{
                Import,
                resources::{self, mixed},
            },
        },
    },
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
mod catalog;
mod construction;
mod embedding;
mod step;
pub use construction::{Built, Prepared};
pub use embedding::{CobolScopeFailure, Declarations, HostSet, Reviews};
pub const STEP: &str = "PRELIM/STEP";
pub const C_ROOT: &str = "PRELIM/CFLOW";
pub const RPG_ROOT: &str = "PRELIM/RPGFLOW";
pub const COBOL_ROOT: &str = "PRELIM/CBLFLOW";
pub const C_SOURCE: &str = include_str!("preliminary/root.c");
pub const RPG_SOURCE: &str = include_str!("preliminary/root.rpgle");
pub const COBOL_SOURCE: &str = include_str!("preliminary/root.cob");
fn requirements() -> resources::Requirements {
    resources::Requirements {
        cl: false,
        sql: true,
        display: None,
    }
}
fn parameter(name: &str, mode: Mode, scalar: Scalar) -> Parameter {
    Parameter {
        name: name.into(),
        mode,
        scalar,
    }
}
fn step_export() -> Export {
    Export {
        name: "STEP".into(),
        native_symbol: "own_prelim_step_v1".into(),
        semantic_version: 1,
        parameters: vec![
            parameter("MODE", Mode::Value, Scalar::Int16),
            parameter(
                "AMOUNT",
                Mode::CopyInOut,
                Scalar::Decimal {
                    precision: 18,
                    scale: 2,
                },
            ),
        ],
        result: Some(Scalar::Int16),
        context: resources::CONTEXT.into(),
    }
}
fn root_exports() -> Vec<Export> {
    let mut run = step_export();
    run.name = "RUN".into();
    run.native_symbol = "own_prelim_run_v1".into();
    run.parameters.extend([
        parameter("FLAG", Mode::CopyInOut, Scalar::Indicator),
        parameter("NOTE", Mode::Value, Scalar::Character { length: 8 }),
    ]);
    let mut count = step_export();
    count.name = "COUNT".into();
    count.native_symbol = "own_prelim_count_v1".into();
    count.parameters.clear();
    vec![run, count]
}
/// Publication data for this compiled linked Rust leaf. Not native Approval,
/// object creation, admission or a session/connection. No caller-supplied source.
pub fn step_artifact() -> Result<Vec<u8>, Error> {
    step::registry()?.artifact()
}

#[cfg(test)]
mod tests;
