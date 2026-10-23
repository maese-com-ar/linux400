use l400_rpg_frontend::sql::SqlProgram;
use std::collections::BTreeMap;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = SqlProgram::precompile(include_str!("sql_hosts.rpgle"))?;
    let mut frame = program.host_frame(&BTreeMap::new())?;
    let plans = program.statements();
    let insert = plans[0].bind(&frame)?;
    assert_eq!(insert.parameters[1].text, None);
    println!(
        "BINDING ONLY: {} statements, nullable PRICE bound as typed NULL; no database execution",
        plans.len()
    );
    // Explicit synthetic row tests result binding; it is not a SQL query result.
    plans[1].apply_row(&mut frame, &[Some("A2".into()), Some("New".into()), None])?;
    assert_eq!(frame.text("Row.PRICE")?, "12.50");
    assert_eq!(frame.text("PriceNull")?, "-1");
    println!(
        "Synthetic row applied: ID={:?}, NULL indicator={}, preserved PRICE={}",
        frame.text("Row.ID")?,
        frame.text("PriceNull")?,
        frame.text("Row.PRICE")?
    );
    Ok(())
}
