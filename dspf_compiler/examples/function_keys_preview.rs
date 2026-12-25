use l400_dspf::{DisplayPlan, Event, Outcome, ScreenSize, Session, Values};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let definition = l400_dspf::parse(include_str!("function_keys.dds"))?;
    let plan = DisplayPlan {
        size: ScreenSize::new(24, 80)?,
        format: "FORM".into(),
        subfile: None,
    };
    let initial = Values::from([("NUMBER".into(), "bad".into())]);
    let mut session = Session::new(&definition, plan.clone(), initial.clone(), vec![])?;
    assert!(matches!(
        session.event(Event::Function(17))?,
        Outcome::ValidationErrors(_)
    ));
    session.event(Event::Replace("9007199254740992.03".into()))?;
    let Outcome::Function(result) = session.event(Event::Function(17))? else {
        panic!("CF response")
    };
    println!(
        "CF{} indicator91={} NUMBER={}",
        result.key.number,
        result.indicator(91)?,
        result.data.unwrap().values["NUMBER"]
    );
    let mut session = Session::new(&definition, plan, initial, vec![])?;
    let Outcome::Function(result) = session.event(Event::Function(12))? else {
        panic!("CA response")
    };
    println!(
        "CA{} indicator12={} input_data={}",
        result.key.number,
        result.indicator(12)?,
        result.data.is_some()
    );
    Ok(())
}
