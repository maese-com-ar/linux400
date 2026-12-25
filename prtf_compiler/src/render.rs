use crate::{DataType, PrinterFile, RecordFormat, RenderError, Values, decimal};
use std::collections::BTreeSet;

const MAX_ROWS: usize = 10000;
const MAX_PAGES: usize = 256;
const MAX_CELLS: usize = 1048576;

#[derive(Debug, Clone, Copy)]
pub struct PageSize {
    lines: usize,
    columns: usize,
}

impl PageSize {
    pub fn new(lines: usize, columns: usize) -> Result<Self, RenderError> {
        if !(1..=255).contains(&lines) || !(1..=255).contains(&columns) {
            return Err(RenderError(
                "Page size requires 1-255 lines and columns".into(),
            ));
        }
        Ok(Self { lines, columns })
    }
    pub fn lines(self) -> usize {
        self.lines
    }
    pub fn columns(self) -> usize {
        self.columns
    }
}

#[derive(Debug, Clone)]
pub struct SumBinding {
    pub source: String,
    pub target: String,
}

/// Linux/400 layout policy, separate from DDS keywords or IBM WRITE semantics.
#[derive(Debug, Clone)]
pub struct ReportPlan {
    pub size: PageSize,
    pub header: Option<String>,
    pub detail: String,
    pub total: Option<String>,
    pub sums: Vec<SumBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub number: usize,
    /// Exactly page-height lines, without trailing spaces. Blank lines are empty.
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub pages: Vec<Page>,
    pub totals: Values,
    pub row_count: usize,
}

impl Report {
    /// Each page ends in LF. Pages are separated by form-feed followed by LF.
    pub fn text(&self) -> String {
        self.pages
            .iter()
            .map(|p| p.lines.join("\n") + "\n")
            .collect::<Vec<_>>()
            .join("\x0c\n")
    }
}

fn fail(message: impl Into<String>) -> RenderError {
    RenderError(message.into())
}

fn format<'a>(definition: &'a PrinterFile, name: &str) -> Result<&'a RecordFormat, RenderError> {
    definition
        .formats
        .get(name)
        .ok_or_else(|| fail(format!("Unknown record format: {name}")))
}

fn named<'a>(record: &'a RecordFormat, name: &str) -> Result<&'a DataType, RenderError> {
    record
        .fields
        .iter()
        .find(|f| f.name.as_deref() == Some(name))
        .map(|f| &f.kind)
        .ok_or_else(|| fail(format!("Unknown named field: {name}")))
}

fn check_values(record: &RecordFormat, values: &Values, context: &str) -> Result<(), RenderError> {
    let required = record
        .fields
        .iter()
        .filter_map(|f| f.name.as_ref())
        .collect::<BTreeSet<_>>();
    if required != values.keys().collect::<BTreeSet<_>>() {
        return Err(fail(format!(
            "{context}: missing or extra field; values must match the format exactly"
        )));
    }
    for field in &record.fields {
        let Some(name) = &field.name else {
            continue;
        };
        let value = &values[name];
        field
            .validate_value(value)
            .map_err(|e| fail(format!("{context}.{name}: {e}")))?;
    }
    Ok(())
}

fn paint(
    canvas: &mut [Vec<u8>],
    origin: usize,
    record: &RecordFormat,
    values: &Values,
    page: usize,
) {
    for field in &record.fields {
        let width = field.kind.width();
        let value = match &field.kind {
            DataType::Character { .. } => format!(
                "{:<width$}",
                values[field.name.as_ref().expect("named character")]
            ),
            DataType::Decimal { .. } => format!(
                "{:>width$}",
                values[field.name.as_ref().expect("named decimal")]
            ),
            DataType::Constant(value) => value.clone(),
            DataType::PageNumber => format!("{page:>4}"),
        };
        let row = &mut canvas[origin + field.line - 1];
        row[field.column - 1..field.column - 1 + width].copy_from_slice(value.as_bytes());
    }
}

fn push_page(
    pages: &mut Vec<Vec<Vec<u8>>>,
    plan: &ReportPlan,
    header: Option<&RecordFormat>,
    values: &Values,
) -> Result<usize, RenderError> {
    let number = pages.len() + 1;
    if number > MAX_PAGES || number * plan.size.lines * plan.size.columns > MAX_CELLS {
        return Err(fail("Report exceeds 256 pages or 1048576 text cells"));
    }
    let mut page = vec![vec![b' '; plan.size.columns]; plan.size.lines];
    if let Some(header) = header {
        paint(&mut page, 0, header, values, number);
    }
    pages.push(page);
    Ok(header.map_or(0, RecordFormat::height))
}

struct Layout<'a> {
    detail: &'a RecordFormat,
    header: Option<&'a RecordFormat>,
    total: Option<&'a RecordFormat>,
}
impl ReportPlan {
    /// Validate the existing structural layout and sum contract before a producer
    /// runs. Values, row counts, accumulated precision and output size still need
    /// validation after production; this does not manufacture placeholder data.
    pub fn validate(&self, definition: &PrinterFile) -> Result<(), RenderError> {
        layout(definition, self).map(|_| ())
    }
}
fn layout<'a>(definition: &'a PrinterFile, plan: &ReportPlan) -> Result<Layout<'a>, RenderError> {
    let detail = format(definition, &plan.detail)?;
    let header = plan
        .header
        .as_deref()
        .map(|name| format(definition, name))
        .transpose()?;
    let total = plan
        .total
        .as_deref()
        .map(|name| format(definition, name))
        .transpose()?;
    let roles = [
        plan.header.as_ref(),
        Some(&plan.detail),
        plan.total.as_ref(),
    ];
    let selected = roles.into_iter().flatten().collect::<Vec<_>>();
    if selected.iter().copied().collect::<BTreeSet<_>>().len() != selected.len() {
        return Err(fail("Header, detail and total must use distinct formats"));
    }
    let header_height = header.map_or(0, RecordFormat::height);
    for record in [Some(detail), header, total].into_iter().flatten() {
        if record.width() > plan.size.columns {
            return Err(fail("Record extends beyond page width"));
        }
    }
    if header_height + detail.height() > plan.size.lines
        || total.is_some_and(|t| header_height + t.height() > plan.size.lines)
    {
        return Err(fail(
            "A complete detail/total block must fit below the repeated header",
        ));
    }
    if total.is_none() && !plan.sums.is_empty() {
        return Err(fail("Sums require a total format"));
    }
    let mut targets = BTreeSet::new();
    for sum in &plan.sums {
        if !targets.insert(sum.target.clone()) {
            return Err(fail("Duplicate total target"));
        }
        let source = named(detail, &sum.source)?;
        let target = named(total.expect("sum total validated"), &sum.target)?;
        match (source, target) {
            (DataType::Decimal { scale: left, .. }, DataType::Decimal { scale: right, .. })
                if left == right => {}
            _ => {
                return Err(fail(
                    "Sum source and target must be decimals with identical scale",
                ));
            }
        }
    }
    if let Some(total) = total {
        let required = total
            .fields
            .iter()
            .filter_map(|field| field.name.clone())
            .collect::<BTreeSet<_>>();
        if targets != required {
            return Err(fail(
                "Every named total field requires exactly one sum target",
            ));
        }
    }
    Ok(Layout {
        detail,
        header,
        total,
    })
}

/// Validate all rows, calculate grand totals, then build complete pages in memory.
/// The header repeats; detail/total blocks never split across pages.
pub fn render(
    definition: &PrinterFile,
    plan: &ReportPlan,
    header_values: &Values,
    rows: &[Values],
) -> Result<Report, RenderError> {
    if rows.len() > MAX_ROWS {
        return Err(fail("Report exceeds 10000 input rows"));
    }
    let Layout {
        detail,
        header,
        total,
    } = layout(definition, plan)?;
    if let Some(header) = header {
        check_values(header, header_values, "header")?;
    } else if !header_values.is_empty() {
        return Err(fail("Header values supplied without a header format"));
    }
    let mut sums = vec![0_i128; plan.sums.len()];
    for (index, row) in rows.iter().enumerate() {
        check_values(detail, row, &format!("row {}", index + 1))?;
        for (sum, accumulated) in plan.sums.iter().zip(&mut sums) {
            let DataType::Decimal { precision, scale } = named(detail, &sum.source)? else {
                unreachable!()
            };
            let value = decimal::decode(&row[&sum.source], *precision, *scale)?;
            *accumulated = accumulated
                .checked_add(value)
                .ok_or_else(|| fail("Exact sum exceeds integer capacity"))?;
        }
    }
    let mut totals = Values::new();
    for (sum, value) in plan.sums.iter().zip(sums) {
        let DataType::Decimal { precision, scale } =
            named(total.expect("sum total validated"), &sum.target)?
        else {
            unreachable!()
        };
        let text = decimal::encode(value, *scale);
        decimal::decode(&text, *precision, *scale).map_err(|_| {
            fail(format!(
                "Total {} exceeds precision {precision}; no rounding",
                sum.target
            ))
        })?;
        totals.insert(sum.target.clone(), text);
    }
    if let Some(total) = total {
        check_values(total, &totals, "total")?;
    }
    let mut pages = Vec::new();
    let mut cursor = push_page(&mut pages, plan, header, header_values)?;
    let blocks = rows
        .iter()
        .map(|values| (detail, values))
        .chain(total.map(|record| (record, &totals)));
    for (record, values) in blocks {
        if cursor + record.height() > plan.size.lines {
            cursor = push_page(&mut pages, plan, header, header_values)?;
        }
        let number = pages.len();
        paint(
            pages.last_mut().expect("first page allocated"),
            cursor,
            record,
            values,
            number,
        );
        cursor += record.height();
    }
    let pages = pages
        .into_iter()
        .enumerate()
        .map(|(index, canvas)| Page {
            number: index + 1,
            lines: canvas
                .into_iter()
                .map(|line| {
                    String::from_utf8(line)
                        .expect("validated ASCII")
                        .trim_end_matches(' ')
                        .to_owned()
                })
                .collect(),
        })
        .collect();
    Ok(Report {
        pages,
        totals,
        row_count: rows.len(),
    })
}
