//! Physical-controller configuration/readback contracts, without cgroup I/O.
//! Pool policies reuse bounded Linux/400 limits. A match is configuration only,
//! never evidence of delegation, job membership, measured usage or enforcement.
use super::{
    CgroupParams,
    limits::{Limits, MAX_MEMORY_MAX_BYTES, MIN_MEMORY_MAX_BYTES},
};
use std::{collections::BTreeMap, io};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn line(value: &str) -> io::Result<&str> {
    if value.len() > 4096 {
        return Err(invalid("Oversized pool attribute"));
    }
    Ok(value.strip_suffix('\n').unwrap_or(value))
}
fn number(value: &str) -> io::Result<u64> {
    let n = value
        .parse::<u64>()
        .map_err(|_| invalid("Invalid pool integer"))?;
    if n.to_string() != value {
        return Err(invalid("Noncanonical pool integer"));
    }
    Ok(n)
}
pub(super) fn validate_weight(value: u64) -> io::Result<()> {
    if !(1..=10000).contains(&value) {
        return Err(invalid("Pool weight requires1..10000"));
    }
    Ok(())
}
pub(super) fn validate_memory(high: u64, max: u64) -> io::Result<()> {
    if high == 0 || high > max || !(MIN_MEMORY_MAX_BYTES..=MAX_MEMORY_MAX_BYTES).contains(&max) {
        return Err(invalid(
            "Bounded pool requires0 < memory.high <= memory.max within16MiB..1TiB",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ceiling {
    Max,
    Value(u64),
}
impl Ceiling {
    fn parse(value: &str) -> io::Result<Self> {
        match value {
            "max" => Ok(Self::Max),
            _ => Ok(Self::Value(number(value)?)),
        }
    }
    fn text(self) -> String {
        match self {
            Self::Max => "max".into(),
            Self::Value(n) => n.to_string(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CpuMax {
    pub quota: Ceiling,
    pub period_us: u64,
}
impl CpuMax {
    fn parse(value: &str) -> io::Result<Self> {
        let (quota, period) = line(value)?
            .split_once(' ')
            .ok_or_else(|| invalid("cpu.max requires quota and period"))?;
        let quota = Ceiling::parse(quota)?;
        let period_us = number(period)?;
        if period_us == 0 || quota == Ceiling::Value(0) {
            return Err(invalid("cpu.max quota/period cannot be zero"));
        }
        Ok(Self { quota, period_us })
    }
    fn text(&self) -> String {
        format!("{} {}", self.quota.text(), self.period_us)
    }
}

/// Named, borrowed buffers from one group. No paths or ambient host fallback.
pub struct Attributes<'a> {
    pub cpu_weight: &'a str,
    pub cpu_max: &'a str,
    pub io_weight: &'a str,
    pub memory_high: &'a str,
    pub memory_max: &'a str,
    pub pids_max: &'a str,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolReadback {
    pub cpu_weight: u64,
    pub cpu_max: CpuMax,
    pub io_default_weight: u64,
    pub io_device_weights: BTreeMap<(u32, u32), u64>,
    pub memory_high: Ceiling,
    pub memory_max: Ceiling,
    pub pids_max: Ceiling,
}
impl PoolReadback {
    pub fn decode(attributes: Attributes<'_>) -> io::Result<Self> {
        let cpu_weight = number(line(attributes.cpu_weight)?)?;
        // Kernel SCHED_IDLE readback may be0; the bounded provisioning policy
        // below deliberately supports normal weights1..10000 only.
        if cpu_weight > 10000 {
            return Err(invalid("Invalid cpu.weight readback"));
        }
        let io = line(attributes.io_weight)?;
        let mut lines = io.split('\n');
        let default = lines
            .next()
            .and_then(|s| s.strip_prefix("default "))
            .ok_or_else(|| invalid("io.weight requires default row"))?;
        let io_default_weight = number(default)?;
        validate_weight(io_default_weight)?;
        let mut io_device_weights = BTreeMap::new();
        for row in lines {
            let (device, weight) = row
                .split_once(' ')
                .ok_or_else(|| invalid("Invalid io.weight device row"))?;
            let (major, minor) = device
                .split_once(':')
                .ok_or_else(|| invalid("Invalid IO device key"))?;
            let major = u32::try_from(number(major)?).map_err(|_| invalid("IO major overflow"))?;
            let minor = u32::try_from(number(minor)?).map_err(|_| invalid("IO minor overflow"))?;
            let weight = number(weight)?;
            validate_weight(weight)?;
            if io_device_weights.insert((major, minor), weight).is_some() {
                return Err(invalid("Duplicate io.weight device key"));
            }
        }
        Ok(Self {
            cpu_weight,
            cpu_max: CpuMax::parse(attributes.cpu_max)?,
            io_default_weight,
            io_device_weights,
            memory_high: Ceiling::parse(line(attributes.memory_high)?)?,
            memory_max: Ceiling::parse(line(attributes.memory_max)?)?,
            pids_max: Ceiling::parse(line(attributes.pids_max)?)?,
        })
    }
    /// Legacy API cannot represent per-device IO or unlimited PIDs. Reject that
    /// loss of information explicitly; never invent default weights/limits.
    pub fn legacy_params(&self) -> io::Result<CgroupParams> {
        if self.cpu_weight > 10000
            || self.cpu_max.period_us == 0
            || self.cpu_max.quota == Ceiling::Value(0)
        {
            return Err(invalid("Invalid pool readback scalars"));
        }
        validate_weight(self.io_default_weight)?;
        if !self.io_device_weights.is_empty() {
            return Err(invalid(
                "Legacy pool parameters cannot represent IO device overrides",
            ));
        }
        let Ceiling::Value(pids_max) = self.pids_max else {
            return Err(invalid(
                "Legacy pool parameters cannot represent unlimited pids.max",
            ));
        };
        Ok(CgroupParams {
            cpu_weight: self.cpu_weight,
            cpu_max: self.cpu_max.text(),
            io_weight: self.io_default_weight,
            memory_high: self.memory_high.text(),
            memory_max: self.memory_max.text(),
            pids_max,
        })
    }
}

/// Proposed finite pool policy. Not a physical-memory reservation or measured
/// capacity. CPU bandwidth, memory caps and task caps are distinct from AS sums.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolPolicy {
    pub limits: Limits,
    pub cpu_weight: u64,
    pub io_weight: u64,
    pub memory_high_bytes: u64,
}
impl PoolPolicy {
    pub fn validate(&self) -> io::Result<()> {
        self.limits.validate()?;
        validate_weight(self.cpu_weight)?;
        validate_weight(self.io_weight)?;
        validate_memory(self.memory_high_bytes, self.limits.memory_max_bytes)
    }
    pub fn params(&self) -> io::Result<CgroupParams> {
        self.validate()?;
        Ok(CgroupParams {
            cpu_weight: self.cpu_weight,
            cpu_max: self.limits.cpu_max()?,
            io_weight: self.io_weight,
            memory_high: self.memory_high_bytes.to_string(),
            memory_max: self.limits.memory_max_bytes.to_string(),
            pids_max: self.limits.pids_max,
        })
    }
    /// Exact local settings only. Ancestor limits, live usage, task membership,
    /// delegation and effective physical behavior require separate acceptance.
    pub fn matches_readback(&self, observed: &PoolReadback) -> bool {
        self.validate().is_ok()
            && observed.cpu_weight == self.cpu_weight
            && observed.io_default_weight == self.io_weight
            && observed.io_device_weights.is_empty()
            && observed.cpu_max.quota == Ceiling::Value(self.limits.cpu_quota_us)
            && observed.cpu_max.period_us == self.limits.cpu_period_us
            && observed.memory_high == Ceiling::Value(self.memory_high_bytes)
            && observed.memory_max == Ceiling::Value(self.limits.memory_max_bytes)
            && observed.pids_max == Ceiling::Value(self.limits.pids_max)
    }
}
impl TryFrom<&CgroupParams> for PoolPolicy {
    type Error = io::Error;
    fn try_from(params: &CgroupParams) -> io::Result<Self> {
        let cpu = CpuMax::parse(&params.cpu_max)?;
        let Ceiling::Value(cpu_quota_us) = cpu.quota else {
            return Err(invalid("Bounded pool requires finite cpu.max"));
        };
        let policy = Self {
            limits: Limits {
                cpu_quota_us,
                cpu_period_us: cpu.period_us,
                memory_max_bytes: number(&params.memory_max)?,
                pids_max: params.pids_max,
            },
            cpu_weight: params.cpu_weight,
            io_weight: params.io_weight,
            memory_high_bytes: number(&params.memory_high)?,
        };
        policy.validate()?;
        Ok(policy)
    }
}

#[cfg(test)]
mod tests;
