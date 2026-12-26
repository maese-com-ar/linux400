//! Concrete linked SQL leaf, independent of test-only drivers/catalogs.
use super::*;
use crate::service::activation::binder::imports::resources::Context;
use l400_rpg_frontend::sql::SqlProgram;
use std::collections::BTreeMap;
pub(super) struct State {
    program: SqlProgram,
    frame: l400_rpg_frontend::sql::HostFrame,
}
fn create() -> Result<State, String> {
    let program =
        SqlProgram::precompile("**free\ndcl-s N int(5) inz(0);\nexec sql select 37 into :N;")
            .map_err(|e| e.to_string())?;
    let frame = program
        .host_frame(&BTreeMap::new())
        .map_err(|e| e.to_string())?;
    Ok(State { program, frame })
}
fn run(
    state: &mut State,
    args: &mut Arguments<'_>,
    context: &mut Context<'_, '_, mixed::State>,
) -> Result<Option<String>, String> {
    let result = match args.get(0)? {
        "0" => {
            context
                .sql(state.program.statements()[0], &mut state.frame)
                .map_err(|e| e.to_string())?;
            args.set(
                1,
                format!("{}.00", state.frame.text("N").map_err(|e| e.to_string())?),
            )?;
            "0"
        }
        "1" | "2" => {
            context
                .transaction(if args.get(0)? == "1" {
                    l400_sql_session::Transaction::Commit
                } else {
                    l400_sql_session::Transaction::Rollback
                })
                .map_err(|e| e.to_string())?;
            "0"
        }
        _ => return Err("Preliminary MODE supports0 query,1 COMMIT or2 ROLLBACK only".into()),
    };
    Ok(Some(result.into()))
}
pub(super) fn registry() -> Result<Registry<mixed::State>, Error> {
    // Source identity and dependency lock affect metadata; they are not native
    // approval or authorization. Only this compiled Rust function is registered.
    let mut payload = include_bytes!("step.rs").to_vec();
    payload.extend(include_bytes!("../../../../../Cargo.lock"));
    mixed::rust_registry(
        resources::descriptor(
            "PRELIMSTEP".into(),
            "linux400-preliminary-step-v1".into(),
            vec![step_export()],
        ),
        resources::profile(vec![]),
        requirements(),
        payload,
        run,
        create,
    )
}
