//! Logical PTF version transitions, with no I/O, scripts or maintenance effects.
//!
//! A scenario is caller-declared data, NOT an installed inventory. A projected
//! plan proves only consistency of explicit opaque version edges. It cannot
//! establish trust, destination compatibility, data rollback or authorization.
use super::{PtfPackage, validate_ptf_id};
use std::{collections::BTreeSet, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub id: String,
    pub origin: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Apply(Level),
    Remove(Level),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    InvalidToken,
    MissingOrigin,
    InconsistentTarget,
    UnchangedVersion,
    EmptyChain,
    AlreadyApplied(String),
    WrongOrigin { expected: String, supplied: String },
    NotLastApplied,
    StaleScenario,
    RevisionExhausted,
}
impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidToken => {
                write!(f, "PTF ID/version requires one ASCII token of1..128 bytes")
            }
            Self::MissingOrigin => {
                write!(f, "Version planning requires an explicit origin_version")
            }
            Self::InconsistentTarget => write!(f, "Package version and target_version differ"),
            Self::UnchangedVersion => write!(f, "PTF origin and target versions must differ"),
            Self::EmptyChain => write!(f, "At least one explicit PTF version edge required"),
            Self::AlreadyApplied(id) => write!(f, "PTF ID already present in declared chain: {id}"),
            Self::WrongOrigin { expected, supplied } => write!(
                f,
                "Declared origin mismatch: expected {expected}, supplied {supplied}"
            ),
            Self::NotLastApplied => write!(
                f,
                "Remove the last declared PTF first; no dependent levels may remain"
            ),
            Self::StaleScenario => write!(f, "Scenario changed since review; prepare a new plan"),
            Self::RevisionExhausted => write!(f, "Scenario revision exhausted"),
        }
    }
}
impl std::error::Error for PlanError {}

fn token(value: &str) -> Result<(), PlanError> {
    // Same opaque token rules as the existing staging creator, not SemVer.
    validate_ptf_id(value).map_err(|_| PlanError::InvalidToken)
}
impl Level {
    fn from_package(package: &PtfPackage) -> Result<Self, PlanError> {
        token(&package.id)?;
        if package.origin_version.is_empty() {
            return Err(PlanError::MissingOrigin);
        }
        token(&package.origin_version)?;
        token(&package.target_version)?;
        if package.version != package.target_version {
            return Err(PlanError::InconsistentTarget);
        }
        if package.origin_version == package.target_version {
            return Err(PlanError::UnchangedVersion);
        }
        Ok(Self {
            id: package.id.clone(),
            origin: package.origin_version.clone(),
            target: package.target_version.clone(),
        })
    }
}

/// A version-only scenario, deliberately without serialization or host discovery.
/// Does not describe files, migrations, signatures, authorities or installed state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scenario {
    base: String,
    levels: Vec<Level>,
    revision: u64,
}
impl Scenario {
    pub fn new(declared_base: &str) -> Result<Self, PlanError> {
        token(declared_base)?;
        Ok(Self {
            base: declared_base.into(),
            levels: Vec::new(),
            revision: 0,
        })
    }
    pub fn base_version(&self) -> &str {
        &self.base
    }
    pub fn current_version(&self) -> &str {
        self.levels.last().map_or(&self.base, |level| &level.target)
    }
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn preview_apply(&self, package: &PtfPackage) -> Result<Plan, PlanError> {
        self.preview_apply_chain(std::slice::from_ref(package))
    }
    /// Follow the supplied order. Never guess missing edges or silently reorder
    /// a dependency chain. All checks succeed before returning any projection.
    pub fn preview_apply_chain(&self, packages: &[PtfPackage]) -> Result<Plan, PlanError> {
        if packages.is_empty() {
            return Err(PlanError::EmptyChain);
        }
        let mut after = self.clone();
        let mut ids = self
            .levels
            .iter()
            .map(|level| level.id.as_str())
            .collect::<BTreeSet<_>>();
        let mut changes = Vec::with_capacity(packages.len());
        for package in packages {
            let level = Level::from_package(package)?;
            if !ids.insert(&package.id) {
                return Err(PlanError::AlreadyApplied(package.id.clone()));
            }
            if level.origin != after.current_version() {
                return Err(PlanError::WrongOrigin {
                    expected: after.current_version().into(),
                    supplied: level.origin,
                });
            }
            changes.push(Change::Apply(level.clone()));
            after.levels.push(level);
        }
        self.plan(after, changes)
    }
    /// Reverse exactly the top edge; this says nothing about reversibility of
    /// installed data or payload. Earlier levels cannot be removed underneath it.
    pub fn preview_remove(&self, id: &str) -> Result<Plan, PlanError> {
        token(id)?;
        let level = self
            .levels
            .last()
            .filter(|level| level.id == id)
            .ok_or(PlanError::NotLastApplied)?;
        let mut after = self.clone();
        after.levels.pop();
        self.plan(after, vec![Change::Remove(level.clone())])
    }
    fn plan(&self, mut after: Self, changes: Vec<Change>) -> Result<Plan, PlanError> {
        after.revision = self
            .revision
            .checked_add(1)
            .ok_or(PlanError::RevisionExhausted)?;
        Ok(Plan {
            before: self.clone(),
            after,
            changes,
        })
    }
}

/// Reviewable version-only value, not an execution or maintenance capability.
/// Private projections prevent a caller from editing an already-reviewed plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    before: Scenario,
    after: Scenario,
    changes: Vec<Change>,
}
impl Plan {
    pub fn before(&self) -> &Scenario {
        &self.before
    }
    pub fn after(&self) -> &Scenario {
        &self.after
    }
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }
    /// Return a new in-memory scenario only if the complete reviewed state still
    /// matches. The caller's scenario is never mutated, including on failure.
    pub fn project(self, current: &Scenario) -> Result<Scenario, PlanError> {
        if current != &self.before {
            return Err(PlanError::StaleScenario);
        }
        Ok(self.after)
    }
}

#[cfg(test)]
mod tests;
