//! Concrete compiled own RPG application on the existing reviewed service path.
//! No dynamic source/Approval, installation or dispatcher. Finite example scope.
use super::*;
use crate::{
    rpg_records::{CallerRecords, Commands, Target},
    service::activation::binder::{Arguments, Export, Mode, Parameter, Registry, Scalar},
};
use l400_format_bindings::{Kind, RecordBinding};
use l400_rpg_frontend::{
    ExecutionLimits, io::port::combined::SqlRecordProgram, native::NativeSqlProgram,
    sql::SqlProgram,
};
use std::collections::BTreeMap;
pub const SOURCE: &str = include_str!("order_adjustment.rpgle");
mod generated {
    include!(concat!(env!("OUT_DIR"), "/order_adjustment.rs"));
}
pub(crate) struct Application {
    program: SqlRecordProgram,
    native: NativeSqlProgram,
}
impl Application {
    pub(crate) fn create() -> Result<Self, String> {
        let sql = SqlProgram::precompile_with_records(SOURCE).map_err(|e| e.to_string())?;
        let dds = include_str!("../../../../rpg_frontend/examples/record_input.dds")
            .replace("    8S 2", "   18S 2");
        let record =
            RecordBinding::compile(Kind::Printer, &dds, "LINE").map_err(|e| e.to_string())?;
        let binding = sql
            .bind_file("Orders", "Row", &record, &["DEPT", "ID"])
            .map_err(|e| e.to_string())?;
        Ok(Self {
            native: generated::program(&sql).map_err(|e| e.to_string())?,
            program: sql
                .bind_record_port(vec![binding])
                .map_err(|e| e.to_string())?,
        })
    }
    pub(crate) fn execute<C: Commands + ?Sized>(
        &self,
        caller: &mut C,
        inputs: &BTreeMap<String, String>,
    ) -> Result<(String, bool), String> {
        let mut frame = self.program.host_frame(inputs).map_err(|e| e.to_string())?;
        if !matches!(
            frame.text("Mode").map_err(|e| e.to_string())?.as_str(),
            "0" | "1" | "2"
        ) {
            return Err(
                "Mode0 retains caller transaction;1 explicit COMMIT;2 explicit ROLLBACK".into(),
            );
        }
        if caller.state().map_err(|e| e.to_string())? != l400_sql_session::TransactionState::Active
        {
            return Err(
                "Adjustment requires the caller's active transaction; no BEGIN or OPEN inferred"
                    .into(),
            );
        }
        let mut records = CallerRecords::new(caller);
        // Validate the full application/frame before OPEN. Target is the finite
        // sample contract QGPL/STORE M1; no client path or authority supplied here.
        records
            .open(
                &self.program.files()[0],
                Target {
                    cursor: "ORDADJ",
                    library: "QGPL",
                    file: "STORE",
                    member: "M1",
                },
            )
            .map_err(|e| e.to_string())?;
        self.program
            .execute_native(
                &self.native,
                &mut frame,
                &mut records,
                ExecutionLimits::default(),
            )
            .map_err(|e| e.to_string())?;
        // Explicit successful-path application CLOSE, not return/Drop cleanup.
        // Failure retains the acknowledged cursor and caller effects for handling.
        records.close("ORDERS").map_err(|e| e.to_string())?;
        Ok((
            frame.text("After").map_err(|e| e.to_string())?,
            frame.text("Found").map_err(|e| e.to_string())? == "*ON",
        ))
    }
}
fn run(
    state: &mut Application,
    args: &mut Arguments<'_>,
    context: &mut resources::Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let values = [
        ("MODE", args.get(0)?),
        ("DEPT", args.get(1)?),
        ("IDENT", args.get(2)?),
        ("DELTA", args.get(3)?),
        ("AFTER", args.get(4)?),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.to_string()))
    .collect();
    let (after, found) =
        context.with_rpg_record_commands(|caller| state.execute(caller, &values))?;
    args.set(4, after)?;
    Ok(Some(if found { "1" } else { "0" }.into()))
}
pub(crate) fn registry() -> Result<Registry<mixed::State>, Error> {
    let decimal = Scalar::Decimal {
        precision: 18,
        scale: 2,
    };
    let parameter = |name: &str, mode, scalar| Parameter {
        name: name.into(),
        mode,
        scalar,
    };
    let export = Export {
        name: "ADJUST".into(),
        native_symbol: "own_order_adjustment_v1".into(),
        semantic_version: 1,
        parameters: vec![
            parameter("MODE", Mode::Value, Scalar::Int16),
            parameter("DEPT", Mode::Value, Scalar::Character { length: 1 }),
            parameter(
                "IDENT",
                Mode::Value,
                Scalar::Decimal {
                    precision: 5,
                    scale: 0,
                },
            ),
            parameter("DELTA", Mode::Value, decimal.clone()),
            parameter("AFTER", Mode::CopyInOut, decimal),
        ],
        result: Some(Scalar::Int16),
        context: resources::CONTEXT.into(),
    };
    let mut payload = SOURCE.as_bytes().to_vec();
    payload.extend(include_bytes!("order_adjustment.rs"));
    payload.extend(include_bytes!("../../../../Cargo.lock"));
    payload.extend(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/order_adjustment.rs"
    )));
    mixed::rust_registry(
        resources::descriptor(
            "ORDERADJ".into(),
            "own-rpg-sql-records-v1".into(),
            vec![export],
        ),
        resources::profile(vec![]),
        resources::Requirements {
            cl: false,
            sql: true,
            display: None,
        },
        payload,
        run,
        Application::create,
    )
}
/// Linked reviewed Rust carrier with an actually generated/compiled RPG body.
/// Artifact identity is data, not approval/admission. Existing admin admission and
/// per-entry/per-operation authorities remain necessary before installed use.
pub fn candidate(object_id: String) -> Result<ReviewedService, Error> {
    // The trusted embedding supplies the actual catalog ID; binding/admission
    // revalidates it. A string cannot authorize or approve this compiled code.
    ReviewedService::rust("APP/ORDERADJ".into(), object_id, registry)
}
pub fn artifact() -> Result<Vec<u8>, Error> {
    registry()?.artifact()
}

/// Catalogable application metadata for the same linked reviewed candidate.
/// The caller must capture the actual object ID and perform existing admission;
/// producing bytes neither publishes an object nor approves/adopts authority.
pub fn declaration(object_id: String) -> Result<Program, Error> {
    Program::from_service("APP/ORDERADJ".into(), object_id, &artifact()?, "ADJUST")
}
