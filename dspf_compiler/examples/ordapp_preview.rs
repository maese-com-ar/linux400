use l400_dspf::{
    DisplayPlan, Event, Outcome, Record, ScreenSize, Session, SubfilePlan, Values, parse,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let definition = parse(include_str!("ordapp.dds"))?;
    let plan = DisplayPlan {
        size: ScreenSize::new(24, 80)?,
        format: "SEARCH".into(),
        subfile: Some(SubfilePlan {
            format: "ITEM".into(),
            first_line: 6,
            page_size: 5,
            capacity: 20,
        }),
    };
    let rows = (1..=7)
        .map(|n| Record {
            id: format!("A{n}"),
            values: Values::from([
                ("ID".into(), format!("A{n}")),
                ("NAME".into(), "Same".into()),
                ("PRICE".into(), "0.10".into()),
                ("OPT".into(), String::new()),
            ]),
        })
        .collect();
    let mut session = Session::new(
        &definition,
        plan,
        Values::from([("NAME".into(), "Same".into())]),
        rows,
    )?;
    session.event(Event::PageDown)?;
    session.event(Event::Tab)?;
    session.event(Event::Replace("5".into()))?;
    let frame = session.render();
    for line in &frame.lines {
        println!("{line}");
    }
    println!(
        "Pagina {}/{}; seleccionado {}",
        frame.page,
        frame.pages,
        frame.selected_id.as_deref().unwrap_or("-")
    );
    let Outcome::Submit(submission) = session.event(Event::Enter)? else {
        return Err("Expected a valid in-memory submission".into());
    };
    println!(
        "Datos devueltos al programa: {} filas, A6 OPT={}; ninguna accion ejecutada",
        submission.rows.len(),
        submission.rows[5].values["OPT"]
    );
    Ok(())
}
