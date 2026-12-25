//! ORDAPP's terminal driver. Both DDS exchanges, native calculations and the
//! final CL transaction use one authenticated job. No SQL write is issued by
//! the terminal and no transaction is held while waiting for the keyboard.
pub mod kit;

use crate::{
    display_exchange::{CatalogedExchange, Completion, DisplayTransport, ProgramData},
    service::{Response, RuntimeSession},
};
use l400_dspf::{
    DisplayError, DisplayPlan, FieldError, Record, ScreenSize, SubfilePlan, Submission, Target,
    Values,
};

const FILE: &str = "ORDAPP/ORDDSP";
const MAX_ITEMS: usize = 128;
const MAX_LINES: usize = 8;
const MAX_NET: u64 = 999_999_999_999_999_999;
const SOURCE: &str = include_str!("../../examples/order_entry/entry.dds");
const INVENTORY: &str = "SELECT trim(a.sku),trim(a.name),a.price,s.qty FROM ordapp.articles a JOIN ordapp.stock s ON s.sku=a.sku WHERE a.active='Y' ORDER BY a.sku LIMIT 129";

#[derive(Clone, Copy)]
enum Form {
    Entry,
    Review,
}

fn layout(form: Form, wide: bool) -> DisplayPlan {
    let (format, detail, first_line, page_size, capacity) = match (form, wide) {
        (Form::Entry, false) => ("ENTER", "ITEM", 6, 13, MAX_ITEMS),
        (Form::Entry, true) => ("ENTERW", "ITEMW", 6, 16, MAX_ITEMS),
        (Form::Review, _) => ("REVIEW", "LINE", 6, MAX_LINES, MAX_LINES),
    };
    DisplayPlan {
        size: if wide {
            ScreenSize::new(27, 132)
        } else {
            ScreenSize::new(24, 80)
        }
        .expect("standard terminal"),
        format: format.into(),
        subfile: Some(SubfilePlan {
            format: detail.into(),
            first_line,
            page_size,
            capacity,
        }),
    }
}

fn exchange(
    session: &mut RuntimeSession,
    form: Form,
    wide: bool,
) -> Result<CatalogedExchange, String> {
    let prepared = CatalogedExchange::prepare(session, FILE, layout(form, wide), 4096)
        .map_err(|e| e.to_string())?;
    // Keep the review labels and protected fields paired with this version
    // of the application. Identity and *USE are rechecked by the exchange.
    if prepared.model().source() != SOURCE {
        return Err(
            "ORDDSP differs from the installed order format. Review its source before use.".into(),
        );
    }
    Ok(prepared)
}

fn request(session: &mut RuntimeSession, name: &str, args: &[String]) -> Result<Response, String> {
    let reply = session.structured(name, args).map_err(|e| {
        format!("{name} response unavailable. Check the order before retrying. {e}")
    })?;
    if !reply.succeeded() {
        return Err(format!("{} {}", reply.code, reply.message));
    }
    Ok(reply)
}
fn identifier(value: &str) -> bool {
    (1..=10).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn cents(value: &str) -> Option<u64> {
    let (integer, fraction) = value.split_once('.')?;
    if integer.is_empty()
        || (integer.len() > 1 && integer.starts_with('0'))
        || fraction.len() != 2
        || !integer
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    integer
        .parse::<u64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(fraction.parse().ok()?)
}
fn money(amount: u64) -> String {
    format!("{}.{:02}", amount / 100, amount % 100)
}

fn inventory(response: Response, wide: bool) -> Result<ProgramData, String> {
    let [table] = response.tables.as_slice() else {
        return Err("Missing ORDAPP inventory".into());
    };
    if table.rows.is_empty() || table.rows.len() > MAX_ITEMS {
        return Err("ORDAPP needs between 1 and 128 active, stocked items.".into());
    }
    let mut rows = Vec::new();
    for row in &table.rows {
        let [Some(sku), Some(name), Some(price), Some(stock)] = row.as_slice() else {
            return Err("Invalid ORDAPP inventory record".into());
        };
        if !identifier(sku)
            || !name.bytes().all(|c| (32..=126).contains(&c))
            || name.len() > 64
            || !cents(price).is_some_and(|x| x <= 99_999_999)
            || !stock.parse::<i32>().is_ok_and(|x| x >= 0)
        {
            return Err(format!(
                "Check the article, price and stock for item {}.",
                rows.len() + 1
            ));
        }
        let label = if !wide && name.len() > 24 {
            format!("{}...", &name[..21])
        } else {
            name.clone()
        };
        rows.push(Record {
            id: sku.clone(),
            values: Values::from([
                ("SKU".into(), sku.clone()),
                ("ITEM".into(), label),
                ("PRICE".into(), price.clone()),
                ("STOCK".into(), stock.clone()),
                ("QTY".into(), String::new()),
            ]),
        });
    }
    Ok(ProgramData {
        values: Values::from([("OID".into(), String::new()), ("CID".into(), String::new())]),
        rows,
    })
}

fn quantity(text: &str) -> Option<i32> {
    if text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}
fn qty_error(row: &Record, message: &str) -> FieldError {
    FieldError {
        target: Target::Subfile {
            id: row.id.clone(),
            field: "QTY".into(),
        },
        message: message.into(),
    }
}
fn validate(data: &Submission) -> Result<Vec<FieldError>, DisplayError> {
    let mut errors = Vec::new();
    for field in ["OID", "CID"] {
        if !identifier(data.values[field].trim()) {
            errors.push(FieldError {
                target: Target::Field(field.into()),
                message: "Use 1 to 10 uppercase letters, digits or underscore.".into(),
            });
        }
    }
    let mut selected = 0;
    for row in &data.rows {
        let input = row.values["QTY"].trim();
        if input.is_empty() {
            continue;
        }
        selected += 1;
        if selected > MAX_LINES {
            errors.push(qty_error(row, "Select at most eight items."));
        } else if let Some(qty) = quantity(input) {
            if qty
                > row.values["STOCK"]
                    .parse::<i32>()
                    .map_err(|_| DisplayError("Invalid available quantity".into()))?
            {
                errors.push(qty_error(row, "Quantity exceeds the displayed stock."));
            }
        } else {
            errors.push(qty_error(
                row,
                "Enter a positive whole number or leave the field blank.",
            ));
        }
    }
    if selected == 0
        && let Some(row) = data.rows.first()
    {
        errors.push(qty_error(row, "Enter a quantity for at least one item."));
    }
    Ok(errors)
}

fn confirm(data: &Submission) -> Result<Vec<FieldError>, DisplayError> {
    Ok(if data.values["CONFIRM"].eq_ignore_ascii_case("Y") {
        vec![]
    } else {
        vec![FieldError {
            target: Target::Field("CONFIRM".into()),
            message: "Enter Y to save or F12 to cancel.".into(),
        }]
    })
}

fn review(
    session: &mut RuntimeSession,
    order: &Submission,
) -> Result<(ProgramData, String), String> {
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    let mut total = 0u64;
    for row in &order.rows {
        let input = row.values["QTY"].trim();
        if input.is_empty() {
            continue;
        }
        let qty = quantity(input).ok_or("Invalid order quantity")?;
        let price = &row.values["PRICE"];
        let reply = request(
            session,
            "CALL",
            &["PGM(ORDAPP/ORDAMT)".into(), format!("PARM({price} {qty})")],
        )?;
        let amounts = reply
            .message
            .lines()
            .filter_map(|line| line.strip_prefix("[L400 SNDPGMMSG] TOTAL="))
            .collect::<Vec<_>>();
        let [text] = amounts.as_slice() else {
            return Err("Expected one line amount from ORDAMT.".into());
        };
        let amount = cents(text).ok_or("Invalid line amount from ORDAMT.")?;
        if cents(price).and_then(|n| n.checked_mul(qty as u64)) != Some(amount) {
            return Err("ORDAMT does not match quantity times price. Check the program.".into());
        }
        total = total
            .checked_add(amount)
            .filter(|n| *n <= MAX_NET)
            .ok_or("Net exceeds the order limit.")?;
        rows.push(Record {
            id: row.id.clone(),
            values: Values::from([
                ("SKU".into(), row.id.clone()),
                ("PRICE".into(), price.clone()),
                ("QTY".into(), qty.to_string()),
                ("AMOUNT".into(), money(amount)),
            ]),
        });
        lines.push(format!("{}:{qty}@{price}", row.id));
    }
    let values = Values::from([
        ("OID".into(), order.values["OID"].trim().to_string()),
        ("CID".into(), order.values["CID"].trim().to_string()),
        ("NET".into(), money(total)),
        ("CONFIRM".into(), String::new()),
    ]);
    Ok((ProgramData { values, rows }, lines.join(",")))
}

/// One order. The caller supplies its existing authenticated session and the
/// terminal driver. Cancelling either exchange leaves inventory unchanged.
pub fn enter(
    session: &mut RuntimeSession,
    wide: bool,
    terminal: &mut impl DisplayTransport,
) -> Result<String, String> {
    let entry = exchange(session, Form::Entry, wide)?;
    let identity = (
        entry.owner().clone(),
        entry.identity().0.to_owned(),
        entry.identity().1.to_owned(),
    );
    let mut data = inventory(request(session, "STRSQL", &[INVENTORY.into()])?, wide)?;
    let Completion::Enter(order) = entry
        .run(session, &mut data, terminal, validate)
        .map_err(|e| e.to_string())?
    else {
        return Ok("Order cancelled.".into());
    };
    let (mut data, items) = review(session, &order)?;
    let verify = exchange(session, Form::Review, wide)?;
    if verify.owner() != &identity.0
        || verify.identity() != (identity.1.as_str(), identity.2.as_str())
    {
        return Err("Job or order format changed. Start again.".into());
    }
    if !matches!(
        verify
            .run(session, &mut data, terminal, confirm)
            .map_err(|e| e.to_string())?,
        Completion::Enter(_)
    ) {
        return Ok("Order cancelled.".into());
    }
    let oid = &data.values["OID"];
    let cid = &data.values["CID"];
    let net = &data.values["NET"];
    let result = request(
        session,
        "CALL",
        &[
            "PGM(ORDAPP/ORDRUN)".into(),
            format!("PARM({oid} {cid} 0 '{items}')"),
        ],
    )
    .map_err(|error| format!("Check order {oid} before retrying. {error}"))?;
    let expected = format!(
        "ORDER_ENTRY_COMMITTED OID({oid}) REV(1) NET({net}) LINES({})",
        data.rows.len()
    );
    if !result
        .message
        .lines()
        .any(|line| line.trim_end() == expected)
    {
        return Err(format!(
            "Check order {oid}. Missing or inconsistent commit confirmation."
        ));
    }
    Ok(format!("Order {oid} saved. Net {net}"))
}

#[cfg(test)]
mod tests;
