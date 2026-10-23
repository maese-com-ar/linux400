//! Session dispatch for typed SQL plans. No installed job/catalog/authority context.
mod state;
pub use state::{Effect, Failure, Origin, SqlState, StateError};
#[cfg(feature = "postgres-libpq")]
pub mod libpq;
use l400_rpg_frontend::sql::{HostFrame, HostType, Mode, Parameter, QueryPart, SqlPlan};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub columns: usize,
    pub cell_bytes: usize,
    pub result_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            columns: 256,
            cell_bytes: 4096,
            result_bytes: 131072,
        }
    }
}
pub struct Request<'a> {
    pub query: &'a str,
    pub parameters: &'a [Parameter],
    pub mode: Mode,
    pub expected_columns: usize,
    pub limits: Limits,
}
#[derive(Debug, Clone)]
pub enum Reply {
    Command {
        affected_rows: u64,
    },
    Rows {
        columns: usize,
        rows: Vec<Vec<Option<String>>>,
    },
}
/// Implementations retain one caller-supplied physical session. No reconnect,
/// replay, implicit transaction control, or identity/authority inference.
pub trait Driver {
    fn backend(&self) -> &str;
    fn placeholder(&self, ordinal: usize, kind: HostType) -> Result<String, Failure>;
    fn execute(&mut self, request: Request<'_>) -> Result<Reply, Failure>;
    fn is_usable(&self) -> bool {
        true
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub state: SqlState,
    pub affected_rows: u64,
    pub rows_assigned: usize,
    pub backend: String,
}
pub struct Session<D> {
    driver: D,
    limits: Limits,
    usable: bool,
}
impl<D: Driver> Session<D> {
    pub fn new(driver: D) -> Self {
        Self {
            driver,
            limits: Limits::default(),
            usable: true,
        }
    }
    pub fn with_limits(driver: D, limits: Limits) -> Result<Self, Failure> {
        if limits.columns == 0
            || limits.columns > 256
            || limits.cell_bytes == 0
            || limits.cell_bytes > 65536
            || limits.result_bytes == 0
            || limits.result_bytes > 1048576
        {
            return Err(Failure::new(
                Some(SqlState::ARGUMENT),
                Origin::Session,
                Effect::NotSent,
                "Invalid bounded session limits",
            ));
        }
        Ok(Self {
            driver,
            limits,
            usable: true,
        })
    }
    pub fn backend(&self) -> &str {
        self.driver.backend()
    }
    pub fn is_usable(&self) -> bool {
        self.usable && self.driver.is_usable()
    }
    pub fn into_driver(self) -> D {
        self.driver
    }
    pub fn run(&mut self, plan: &SqlPlan, frame: &mut HostFrame) -> Result<Completion, Failure> {
        let result = self.run_inner(plan, frame);
        result.map_err(|mut e| {
            if e.effect == Effect::Unknown || !self.driver.is_usable() {
                self.usable = false;
            }
            e.backend = Some(self.driver.backend().to_string());
            e
        })
    }
    fn run_inner(&mut self, plan: &SqlPlan, frame: &mut HostFrame) -> Result<Completion, Failure> {
        if !self.is_usable() {
            return Err(Failure::new(
                Some(SqlState::CLOSED),
                Origin::Session,
                Effect::NotSent,
                "Session unavailable; no new request or replay was sent",
            ));
        }
        plan.validate_frame(frame).map_err(|e| {
            Failure::new(
                Some(SqlState::DATA),
                Origin::HostBinding,
                Effect::NotSent,
                e.to_string(),
            )
        })?;
        if plan.targets().len() > self.limits.columns {
            return Err(Failure::new(
                Some(SqlState::LIMIT),
                Origin::Session,
                Effect::NotSent,
                "Too many target columns",
            ));
        }
        let bound = plan.bind(frame).map_err(|e| {
            Failure::new(
                Some(SqlState::DATA),
                Origin::HostBinding,
                Effect::NotSent,
                e.to_string(),
            )
        })?;
        let mut query = String::new();
        for part in bound.parts() {
            match part {
                QueryPart::Text(text) => query.push_str(text),
                QueryPart::Parameter(index) => {
                    let p = bound.parameters.get(*index).ok_or_else(|| {
                        Failure::new(
                            Some(SqlState::ARGUMENT),
                            Origin::Session,
                            Effect::NotSent,
                            "Invalid parameter slot",
                        )
                    })?;
                    let placeholder = self.driver.placeholder(index + 1, p.kind)?;
                    if placeholder.is_empty() || placeholder.len() > 256 {
                        return Err(Failure::new(
                            Some(SqlState::ARGUMENT),
                            Origin::Dialect,
                            Effect::NotSent,
                            "Invalid parameter rendering",
                        ));
                    }
                    query.push_str(&placeholder);
                }
            }
            if query.len() > 131072 {
                return Err(Failure::new(
                    Some(SqlState::LIMIT),
                    Origin::Session,
                    Effect::NotSent,
                    "Rendered query exceeds 128 KiB",
                ));
            }
        }
        let reply = self.driver.execute(Request {
            query: query.trim(),
            parameters: &bound.parameters,
            mode: plan.mode(),
            expected_columns: plan.targets().len(),
            limits: self.limits,
        })?;
        let (state, affected, assigned) = match (plan.mode(), reply) {
            (Mode::SelectInto, Reply::Rows { columns, rows }) => {
                if columns != plan.targets().len() || rows.iter().any(|r| r.len() != columns) {
                    return Err(Failure::new(
                        Some(SqlState::COUNT),
                        Origin::Session,
                        Effect::Completed,
                        "Result column count does not match INTO targets",
                    ));
                }
                if rows.len() > 1 {
                    return Err(Failure::new(
                        Some(SqlState::CARDINALITY),
                        Origin::Session,
                        Effect::Completed,
                        "SELECT INTO returned more than one row; hosts unchanged",
                    ));
                }
                let mut bytes = 0_usize;
                for cell in rows.iter().flatten().flatten() {
                    bytes = bytes.checked_add(cell.len()).ok_or_else(|| {
                        Failure::new(
                            Some(SqlState::LIMIT),
                            Origin::Session,
                            Effect::Completed,
                            "Result size overflow",
                        )
                    })?;
                    if cell.len() > self.limits.cell_bytes || bytes > self.limits.result_bytes {
                        return Err(Failure::new(
                            Some(SqlState::LIMIT),
                            Origin::Session,
                            Effect::Completed,
                            "Result exceeds session limits",
                        ));
                    }
                }
                if let Some(row) = rows.first() {
                    if row
                        .iter()
                        .zip(plan.targets())
                        .any(|(cell, host)| cell.is_none() && host.indicator.is_none())
                    {
                        return Err(Failure::new(
                            Some(SqlState::NULL_INDICATOR),
                            Origin::HostBinding,
                            Effect::Completed,
                            "NULL output requires an indicator; hosts unchanged",
                        ));
                    }
                    plan.apply_row(frame, row).map_err(|e| {
                        Failure::new(
                            Some(SqlState::DATA),
                            Origin::HostBinding,
                            Effect::Completed,
                            e.to_string(),
                        )
                    })?;
                    (SqlState::SUCCESS, 1, 1)
                } else {
                    (SqlState::NO_DATA, 0, 0)
                }
            }
            (Mode::Insert | Mode::Update | Mode::Delete, Reply::Command { affected_rows }) => {
                (SqlState::SUCCESS, affected_rows, 0)
            }
            _ => {
                return Err(Failure::new(
                    Some(SqlState::PROTOCOL),
                    Origin::Session,
                    Effect::Unknown,
                    "Driver returned an incompatible result shape",
                ));
            }
        };
        Ok(Completion {
            state,
            affected_rows: affected,
            rows_assigned: assigned,
            backend: self.driver.backend().into(),
        })
    }
}
