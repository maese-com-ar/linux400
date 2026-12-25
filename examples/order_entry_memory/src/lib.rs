//! Synthetic in-memory application flow using the real DSPF and PRTF libraries.
//! No runtime, database, terminal, job, spool or persistent order is created.

use l400_dspf::{
    DataType, DisplayFile, DisplayPlan, Event, FieldError, Frame, Outcome, Record, ScreenSize,
    Session, SubfilePlan, Submission, Target, Usage, Values,
};
use l400_prtf::{PageSize, PrinterFile, Report, ReportPlan, SumBinding};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoError(pub String);
impl std::fmt::Display for DemoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DemoError {}
fn error(e: impl std::fmt::Display) -> DemoError {
    DemoError(e.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub id: String,
    pub name: String,
    pub price: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub id: String,
    pub name: String,
    pub price: String,
    pub quantity: String,
    pub amount: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub query: String,
    pub lines: Vec<Line>,
    pub report: Report,
    pub selected_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Query,
    Browse,
    Report,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Continue,
    Invalid(Vec<FieldError>),
    Help(String),
    Found(usize),
    Reported,
    Cancelled,
    Exited,
}

pub struct Program {
    display: DisplayFile,
    printer: PrinterFile,
}

fn screen_plan(format: &str) -> DisplayPlan {
    DisplayPlan {
        size: ScreenSize::new(27, 132).expect("supported screen"),
        format: format.into(),
        subfile: (format == "BROWSE").then(|| SubfilePlan {
            format: "ITEM".into(),
            first_line: 6,
            page_size: 3,
            capacity: 4096,
        }),
    }
}
fn report_plan() -> ReportPlan {
    ReportPlan {
        size: PageSize::new(6, 132).expect("supported page"),
        header: Some("HEADER".into()),
        detail: "DETAIL".into(),
        total: Some("TOTAL".into()),
        sums: vec![
            SumBinding {
                source: "AMOUNT".into(),
                target: "NETSUM".into(),
            },
            SumBinding {
                source: "QTY".into(),
                target: "QTYSUM".into(),
            },
        ],
    }
}
fn quantity_target(id: &str) -> Target {
    Target::Subfile {
        id: id.into(),
        field: "QTY".into(),
    }
}

impl Program {
    pub fn embedded() -> Result<Self, DemoError> {
        Self::parse(
            include_str!("../display.dds"),
            include_str!("../report.dds"),
        )
    }
    /// Parse and check component bindings before any editable form can close.
    pub fn parse(display: &str, printer: &str) -> Result<Self, DemoError> {
        let program = Self {
            display: l400_dspf::parse(display).map_err(error)?,
            printer: l400_prtf::parse(printer).map_err(error)?,
        };
        if program
            .display
            .formats()
            .values()
            .any(|f| !f.function_keys().is_empty())
        {
            return Err(error(
                "ORDAPP's fixed Enter/F1/F3/F12 workflow does not bind declared CF/CA actions",
            ));
        }
        for (format, name, kind, usage) in [
            (
                "QUERY",
                "NAME",
                DataType::Character { length: 64 },
                Usage::Both,
            ),
            (
                "BROWSE",
                "NAME",
                DataType::Character { length: 64 },
                Usage::Output,
            ),
            (
                "BROWSE",
                "COUNT",
                DataType::Character { length: 30 },
                Usage::Output,
            ),
            (
                "ITEM",
                "ID",
                DataType::Character { length: 10 },
                Usage::Output,
            ),
            (
                "ITEM",
                "NAME",
                DataType::Character { length: 64 },
                Usage::Output,
            ),
            (
                "ITEM",
                "PRICE",
                DataType::Decimal {
                    precision: 8,
                    scale: 2,
                },
                Usage::Output,
            ),
            (
                "ITEM",
                "QTY",
                DataType::Decimal {
                    precision: 10,
                    scale: 0,
                },
                Usage::Both,
            ),
            (
                "ITEM",
                "ACTIVE",
                DataType::Character { length: 1 },
                Usage::Output,
            ),
        ] {
            let field = program
                .display
                .formats()
                .get(format)
                .and_then(|r| r.fields().iter().find(|f| f.name() == Some(name)))
                .ok_or_else(|| error(format!("Missing DSPF binding {format}.{name}")))?;
            if field.kind() != &kind || field.usage() != usage {
                return Err(error(format!("DSPF binding mismatch: {format}.{name}")));
            }
        }
        for (format, name, kind) in [
            ("HEADER", "QUERY", DataType::Character { length: 64 }),
            ("DETAIL", "ID", DataType::Character { length: 10 }),
            ("DETAIL", "NAME", DataType::Character { length: 64 }),
            (
                "DETAIL",
                "PRICE",
                DataType::Decimal {
                    precision: 8,
                    scale: 2,
                },
            ),
            (
                "DETAIL",
                "QTY",
                DataType::Decimal {
                    precision: 10,
                    scale: 0,
                },
            ),
            (
                "DETAIL",
                "AMOUNT",
                DataType::Decimal {
                    precision: 18,
                    scale: 2,
                },
            ),
            (
                "TOTAL",
                "QTYSUM",
                DataType::Decimal {
                    precision: 15,
                    scale: 0,
                },
            ),
            (
                "TOTAL",
                "NETSUM",
                DataType::Decimal {
                    precision: 18,
                    scale: 2,
                },
            ),
        ] {
            if program.field(format, name)?.kind() != &kind {
                return Err(error(format!("PRTF binding mismatch: {format}.{name}")));
            }
        }
        for (format, names) in [
            ("QUERY", vec!["NAME"]),
            ("BROWSE", vec!["NAME", "COUNT"]),
            ("ITEM", vec!["ID", "NAME", "PRICE", "QTY", "ACTIVE"]),
        ] {
            let actual = program.display.formats()[format]
                .fields()
                .iter()
                .filter_map(|f| f.name())
                .collect::<BTreeSet<_>>();
            if actual != names.into_iter().collect() {
                return Err(error(format!("DSPF named field set mismatch: {format}")));
            }
        }
        for (format, names) in [
            ("HEADER", vec!["QUERY"]),
            ("DETAIL", vec!["ID", "NAME", "PRICE", "QTY", "AMOUNT"]),
            ("TOTAL", vec!["QTYSUM", "NETSUM"]),
        ] {
            let actual = program.printer.formats()[format]
                .fields()
                .iter()
                .filter_map(|f| f.name())
                .collect::<BTreeSet<_>>();
            if actual != names.into_iter().collect() {
                return Err(error(format!("PRTF named field set mismatch: {format}")));
            }
        }
        program.query("")?;
        program.browse("", Vec::new())?;
        program.print("", &[])?;
        Ok(program)
    }
    fn field(&self, format: &str, name: &str) -> Result<&l400_prtf::Field, DemoError> {
        self.printer
            .formats()
            .get(format)
            .and_then(|r| r.fields().iter().find(|f| f.name() == Some(name)))
            .ok_or_else(|| error(format!("Missing PRTF binding {format}.{name}")))
    }
    fn query(&self, name: &str) -> Result<Session<'_>, DemoError> {
        Session::new(
            &self.display,
            screen_plan("QUERY"),
            Values::from([("NAME".into(), name.into())]),
            Vec::new(),
        )
        .map_err(error)
    }
    fn browse(&self, name: &str, rows: Vec<Record>) -> Result<Session<'_>, DemoError> {
        let values = Values::from([
            ("NAME".into(), name.into()),
            ("COUNT".into(), format!("Resultados: {}", rows.len())),
        ]);
        Session::new(&self.display, screen_plan("BROWSE"), values, rows).map_err(error)
    }
    fn print(&self, query: &str, lines: &[Line]) -> Result<Report, DemoError> {
        let rows = lines
            .iter()
            .map(|line| {
                Values::from([
                    ("ID".into(), line.id.clone()),
                    ("NAME".into(), line.name.clone()),
                    ("PRICE".into(), line.price.clone()),
                    ("QTY".into(), line.quantity.clone()),
                    ("AMOUNT".into(), line.amount.clone()),
                ])
            })
            .collect::<Vec<_>>();
        l400_prtf::render(
            &self.printer,
            &report_plan(),
            &Values::from([("QUERY".into(), query.into())]),
            &rows,
        )
        .map_err(error)
    }
    fn selection(
        &self,
        query: &str,
        submission: &Submission,
        catalog: &BTreeMap<String, Article>,
    ) -> Result<Result<Selection, Vec<FieldError>>, DemoError> {
        let mut lines = Vec::new();
        let mut errors = Vec::new();
        let mut net = 0_i128;
        let mut quantities = 0_i128;
        let price_field = self.field("DETAIL", "PRICE")?;
        let qty_field = self.field("DETAIL", "QTY")?;
        let amount_field = self.field("DETAIL", "AMOUNT")?;
        for row in &submission.rows {
            let article = catalog
                .get(&row.id)
                .ok_or_else(|| error("Display row no longer belongs to the synthetic catalog"))?;
            if article.name != query
                || row.values["ID"] != article.id
                || row.values["NAME"] != article.name
                || row.values["PRICE"] != article.price
                || row.values["ACTIVE"] != if article.active { "Y" } else { "N" }
            {
                return Err(error(
                    "Read-only display values do not match the catalog snapshot",
                ));
            }
            let quantity = qty_field.decimal_value(&row.values["QTY"]).map_err(error)?;
            let reason = if !(0..=2147483647).contains(&quantity) {
                Some("QTY must be 0-2147483647; zero excludes the article")
            } else if quantity > 0 && !article.active {
                Some("Inactive article: set QTY to zero")
            } else if quantity > 0 && lines.len() == 8 {
                Some("Select at most 8 articles")
            } else {
                None
            };
            if let Some(message) = reason {
                errors.push(FieldError {
                    target: quantity_target(&row.id),
                    message: message.into(),
                });
                continue;
            }
            if quantity == 0 {
                continue;
            }
            let amount = price_field
                .decimal_value(&article.price)
                .map_err(error)?
                .checked_mul(quantity)
                .ok_or_else(|| error("Exact line multiplication overflow"))?;
            let text = amount_field.decimal_text(amount).map_err(error)?;
            net = net
                .checked_add(amount)
                .ok_or_else(|| error("Exact selection total overflow"))?;
            quantities = quantities
                .checked_add(quantity)
                .ok_or_else(|| error("Exact quantity total overflow"))?;
            lines.push(Line {
                id: article.id.clone(),
                name: article.name.clone(),
                price: article.price.clone(),
                quantity: row.values["QTY"].clone(),
                amount: text,
            });
        }
        if !errors.is_empty() {
            return Ok(Err(errors));
        }
        if self.field("TOTAL", "NETSUM")?.decimal_text(net).is_err() {
            return Ok(Err(vec![FieldError {
                target: quantity_target(&lines.last().expect("nonzero overflowing total").id),
                message: "Selection total exceeds DEC18:2; reduce quantities".into(),
            }]));
        }
        let report = self.print(query, &lines)?;
        if self
            .field("TOTAL", "NETSUM")?
            .decimal_value(&report.totals["NETSUM"])
            .map_err(error)?
            != net
            || self
                .field("TOTAL", "QTYSUM")?
                .decimal_value(&report.totals["QTYSUM"])
                .map_err(error)?
                != quantities
        {
            return Err(error("PRTF totals do not match the accepted selection"));
        }
        Ok(Ok(Selection {
            query: query.into(),
            lines,
            report,
            selected_id: submission.selected_id.clone(),
        }))
    }
}

enum State<'a> {
    Query(Session<'a>),
    Browse { query: String, session: Session<'a> },
    Report(Selection),
    Closed,
}
pub struct App<'a> {
    program: &'a Program,
    catalog: BTreeMap<String, Article>,
    state: State<'a>,
}

impl<'a> App<'a> {
    pub fn new(program: &'a Program, articles: Vec<Article>) -> Result<Self, DemoError> {
        if articles.len() > 4096 {
            return Err(error("Synthetic catalog exceeds 4096 articles"));
        }
        let mut catalog = BTreeMap::new();
        for article in articles {
            if article.id.is_empty()
                || article.id.len() > 10
                || !article
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(error("Invalid synthetic article ID"));
            }
            program
                .field("DETAIL", "NAME")?
                .validate_value(&article.name)
                .map_err(error)?;
            if article.name.is_empty() || article.name.ends_with(' ') {
                return Err(error(
                    "Article names require 1-64 printable ASCII characters without trailing spaces",
                ));
            }
            if program
                .field("DETAIL", "PRICE")?
                .decimal_value(&article.price)
                .map_err(error)?
                < 0
            {
                return Err(error("Article prices must be nonnegative"));
            }
            if catalog.insert(article.id.clone(), article).is_some() {
                return Err(error("Duplicate synthetic article ID"));
            }
        }
        // Admission checks every catalog row against the actual display schema.
        program.browse("", catalog.values().map(display_row).collect())?;
        Ok(Self {
            program,
            catalog,
            state: State::Query(program.query("")?),
        })
    }
    pub fn stage(&self) -> Stage {
        match self.state {
            State::Query(_) => Stage::Query,
            State::Browse { .. } => Stage::Browse,
            State::Report(_) => Stage::Report,
            State::Closed => Stage::Closed,
        }
    }
    pub fn frame(&self) -> Option<Frame> {
        match &self.state {
            State::Query(s) | State::Browse { session: s, .. } => Some(s.render()),
            _ => None,
        }
    }
    pub fn selection(&self) -> Option<&Selection> {
        match &self.state {
            State::Report(selection) => Some(selection),
            _ => None,
        }
    }
    pub fn focus(&mut self, target: Target) -> Result<(), DemoError> {
        match &mut self.state {
            State::Query(s) | State::Browse { session: s, .. } => s.focus(target).map_err(error),
            _ => Err(error("No editable display is open")),
        }
    }
    pub fn event(&mut self, event: Event) -> Result<Step, DemoError> {
        let program = self.program;
        let catalog = &self.catalog;
        let (step, next) = match &mut self.state {
            State::Query(session) => {
                let mut browse = None;
                let outcome = if event == Event::Enter {
                    session.submit_with(|submission|{
                        let name=&submission.values["NAME"];
                        if name.is_empty()||name.ends_with(' '){return Ok(vec![FieldError{target:Target::Field("NAME".into()),message:"Enter an exact name of 1-64 characters without trailing spaces".into()}]);}
                        let rows=catalog.values().filter(|a|&a.name==name).map(display_row).collect::<Vec<_>>();
                        let count=rows.len();
                        browse=Some((name.clone(),program.browse(name,rows).map_err(|e|l400_dspf::DisplayError(e.0))?,count));
                        Ok(vec![])
                    }).map_err(error)?
                } else {
                    session.event(event).map_err(error)?
                };
                match outcome {
                    Outcome::Function(_) => {
                        return Err(error("No ORDAPP handler for declared CF/CA"));
                    }
                    Outcome::Submit(_) => {
                        let (query, session, count) =
                            browse.expect("search built before form closes");
                        (Step::Found(count), Some(State::Browse { query, session }))
                    }
                    Outcome::ValidationErrors(e) => (Step::Invalid(e), None),
                    Outcome::Help { message, .. } => (Step::Help(message), None),
                    Outcome::Exit => (Step::Exited, Some(State::Closed)),
                    Outcome::Cancel => (Step::Cancelled, Some(State::Closed)),
                    Outcome::Continue => (Step::Continue, None),
                }
            }
            State::Browse { query, session } => {
                let mut selection = None;
                let outcome = if event == Event::Enter {
                    session
                        .submit_with(|submission| {
                            match program
                                .selection(query, submission, catalog)
                                .map_err(|e| l400_dspf::DisplayError(e.0))?
                            {
                                Ok(value) => {
                                    selection = Some(value);
                                    Ok(vec![])
                                }
                                Err(errors) => Ok(errors),
                            }
                        })
                        .map_err(error)?
                } else {
                    session.event(event).map_err(error)?
                };
                match outcome {
                    Outcome::Function(_) => {
                        return Err(error("No ORDAPP handler for declared CF/CA"));
                    }
                    Outcome::Submit(_) => (
                        Step::Reported,
                        Some(State::Report(
                            selection.expect("report built before form closes"),
                        )),
                    ),
                    Outcome::ValidationErrors(e) => (Step::Invalid(e), None),
                    Outcome::Help { message, .. } => (Step::Help(message), None),
                    Outcome::Exit => (Step::Exited, Some(State::Closed)),
                    Outcome::Cancel => (Step::Cancelled, Some(State::Query(program.query(query)?))),
                    Outcome::Continue => (Step::Continue, None),
                }
            }
            State::Report(selection) => match event {
                Event::Function(12) => (
                    Step::Cancelled,
                    Some(State::Query(program.query(&selection.query)?)),
                ),
                Event::Function(3) => (Step::Exited, Some(State::Closed)),
                _ => {
                    return Err(error(
                        "Report view supports F12 for a new search or F3 to exit",
                    ));
                }
            },
            State::Closed => return Err(error("Memory application is closed")),
        };
        if let Some(next) = next {
            self.state = next;
        }
        Ok(step)
    }
}

fn display_row(article: &Article) -> Record {
    Record {
        id: article.id.clone(),
        values: Values::from([
            ("ID".into(), article.id.clone()),
            ("NAME".into(), article.name.clone()),
            ("PRICE".into(), article.price.clone()),
            ("QTY".into(), "0".into()),
            (
                "ACTIVE".into(),
                if article.active {
                    "Y".into()
                } else {
                    "N".into()
                },
            ),
        ]),
    }
}

pub fn fixture() -> Vec<Article> {
    let prices = ["0.10", "0.20", "1.25", "2.35", "999999.99", "0.30", "0.40"];
    let mut rows = prices
        .into_iter()
        .enumerate()
        .map(|(i, p)| Article {
            id: format!("A{}", i + 1),
            name: "Same".into(),
            price: p.into(),
            active: i != 5,
        })
        .collect::<Vec<_>>();
    rows.push(Article {
        id: "B1".into(),
        name: "Other".into(),
        price: "9.99".into(),
        active: true,
    });
    rows
}

pub struct Demonstration {
    pub search: Frame,
    pub rejected: Frame,
    pub edited: Frame,
    pub selection: Selection,
}

/// Reproducible ordinary UI workflow; all operations remain in this process.
pub fn demonstrate() -> Result<Demonstration, DemoError> {
    let program = Program::embedded()?;
    let mut app = App::new(&program, fixture())?;
    app.event(Event::Replace("Same".into()))?;
    if app.event(Event::Enter)? != Step::Found(7) {
        return Err(error("Expected seven exact-name matches"));
    }
    let search = app.frame().expect("browse screen");
    app.event(Event::Replace("2".into()))?;
    app.event(Event::Down)?;
    app.event(Event::Replace("1".into()))?;
    app.event(Event::Down)?;
    app.event(Event::Replace("3".into()))?;
    app.event(Event::Down)?;
    app.event(Event::Replace("-1".into()))?;
    if !matches!(app.event(Event::Enter)?, Step::Invalid(_)) {
        return Err(error("Expected quantity validation"));
    }
    let rejected = app.frame().expect("validation keeps form open");
    app.event(Event::Replace("4".into()))?;
    app.event(Event::End)?;
    app.event(Event::Replace("5".into()))?;
    let edited = app.frame().expect("browse screen");
    if app.event(Event::Enter)? != Step::Reported {
        return Err(error("Expected a generated report"));
    }
    let selection = app.selection().expect("report accepted").clone();
    Ok(Demonstration {
        search,
        rejected,
        edited,
        selection,
    })
}
