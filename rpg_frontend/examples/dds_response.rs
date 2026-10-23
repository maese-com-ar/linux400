#[path = "support/response_build.rs"]
mod demo;
#[path = "../../format_bindings/tests/response_native/model.rs"]
mod model;
use l400_rpg_frontend::{response::RowSelection, response_build::ResponseBuild};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (build, catalog) = demo::build(demo::SOURCE, demo::DISPLAY)?;
    let build = ResponseBuild::from_manifest(&build.manifest(), &catalog)?;
    for mode in [0, 1, 2, 3] {
        let wire = model::binding().encode(&model::reply(mode).unwrap())?;
        let result = build.base().program().execute_response(
            build.adapter(),
            &wire,
            RowSelection::Selected,
        )?;
        let bytes = result.encode_record(build.base().output_adapter())?;
        let values = build.base().output_adapter().binding().decode(&bytes)?;
        println!(
            "key={} indicator={} data={} rows={} selected={} row={} QTY={} VALUE={}",
            values["KEY"],
            values["INDICATOR"],
            values["HASDATA"],
            values["ROWCOUNT"],
            values["SELECTED"],
            values["ROWID"].trim_end(),
            values["QTY"],
            values["VALUE"]
        );
    }
    Ok(())
}
