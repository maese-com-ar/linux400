//! Single occurrence calendar: immutable UTC instant and reviewed local-zone
//! provenance. Finite daily series reuse this resolver. No global TZ, leap-second or POSIX
//! footer extrapolation. Dynamic zones reject dates beyond explicit TZif coverage.
use super::*;
use sha2::{Digest, Sha256};
/// Civil cadence; no fixed UTC duration or implicit arbitrary interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cadence {
    Daily,
    Weekly,
}
impl Cadence {
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Daily => "*DAILY",
            Self::Weekly => "*WEEKLY",
        }
    }
    pub(super) fn next_local(self, local: &str) -> io::Result<String> {
        let days = match self {
            Self::Daily => 1,
            Self::Weekly => 7,
        };
        (0..days).try_fold(local.to_string(), |day, _| next_local(&day))
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Recurrence {
    pub cadence: Cadence,
    pub count: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissedPolicy {
    RunOnce,
    Skip,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fold {
    Reject,
    First,
    Last,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    pub local: String,
    pub timezone: String,
    pub timezone_digest: String,
    pub offset_seconds: i32,
    pub due_utc: i64,
    pub grace_seconds: u32,
    pub missed: MissedPolicy,
}
impl Occurrence {
    pub fn validate(&self) -> io::Result<()> {
        zone_name(&self.timezone)?;
        if self.timezone_digest.len() != 64
            || !self
                .timezone_digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || !(-86400..=86400).contains(&self.offset_seconds)
            || self.grace_seconds > 86400
            || civil(&self.local)?.checked_sub(i64::from(self.offset_seconds)) != Some(self.due_utc)
        {
            return Err(invalid("Invalid captured calendar occurrence"));
        }
        Ok(())
    }
    pub fn missed_at(&self, now: i64) -> bool {
        self.missed == MissedPolicy::Skip && now > self.due_utc + i64::from(self.grace_seconds)
    }
}
/// Caller provides UTC seconds, avoiding sleeps and process-wide fake clocks.
pub fn utc_now() -> io::Result<i64> {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(invalid)?
            .as_secs(),
    )
    .map_err(invalid)
}
fn zone_name(s: &str) -> io::Result<()> {
    if s.is_empty()
        || s.len() > 128
        || s.split('/').any(|p| {
            p.is_empty()
                || p == "."
                || p == ".."
                || !p
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
        })
    {
        return Err(invalid("Invalid explicit timezone"));
    }
    Ok(())
}
fn civil(s: &str) -> io::Result<i64> {
    let b = s.as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return Err(invalid("Calendar requires YYYY-MM-DDTHH:MM:SS"));
    }
    let n = |a: usize, z: usize| -> io::Result<i64> {
        if !b[a..z].iter().all(u8::is_ascii_digit) {
            return Err(invalid("Invalid calendar digits"));
        }
        s[a..z].parse().map_err(invalid)
    };
    let (y, m, d, h, mi, se) = (
        n(0, 4)?,
        n(5, 7)?,
        n(8, 10)?,
        n(11, 13)?,
        n(14, 16)?,
        n(17, 19)?,
    );
    if !(1970..=2099).contains(&y) || !(1..=12).contains(&m) || h > 23 || mi > 59 || se > 59 {
        return Err(invalid("Calendar outside bounded civil contract"));
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let md = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if d < 1 || d > md[(m - 1) as usize] {
        return Err(invalid("Invalid calendar day"));
    }
    let days = (1970..y)
        .map(|v| {
            if v % 4 == 0 && (v % 100 != 0 || v % 400 == 0) {
                366
            } else {
                365
            }
        })
        .sum::<i64>()
        + md[..(m - 1) as usize].iter().sum::<i64>()
        + d
        - 1;
    Ok(days * 86400 + h * 3600 + mi * 60 + se)
}
struct Zone {
    transitions: Vec<(i64, usize)>,
    offsets: Vec<i32>,
    fixed_tail: Option<i32>,
}
// Only a complete fixed-offset POSIX footer, never extrapolated DST rules.
fn fixed_footer(bytes: &[u8]) -> Option<i32> {
    let s = std::str::from_utf8(bytes)
        .ok()?
        .strip_prefix('\n')?
        .strip_suffix('\n')?;
    let tail = if s.starts_with('<') {
        let end = s.find('>')?;
        if end < 4 {
            return None;
        }
        &s[end + 1..]
    } else {
        let n = s.bytes().take_while(u8::is_ascii_alphabetic).count();
        if n < 3 {
            return None;
        }
        &s[n..]
    };
    let (sign, tail) = if let Some(t) = tail.strip_prefix('-') {
        (-1, t)
    } else {
        (1, tail.strip_prefix('+').unwrap_or(tail))
    };
    let parts = tail.split(':').collect::<Vec<_>>();
    if parts.is_empty()
        || parts.len() > 3
        || parts
            .iter()
            .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let h = parts[0].parse::<i32>().ok()?;
    let m = parts.get(1).map_or(Some(0), |s| s.parse::<i32>().ok())?;
    let sec = parts.get(2).map_or(Some(0), |s| s.parse::<i32>().ok())?;
    if h > 24 || m > 59 || sec > 59 {
        return None;
    }
    let offset = -sign * (h * 3600 + m * 60 + sec);
    (-86400..=86400).contains(&offset).then_some(offset)
}
fn tzif(bytes: &[u8]) -> io::Result<Zone> {
    fn header(b: &[u8], p: usize) -> io::Result<[usize; 6]> {
        if b.get(p..p + 4) != Some(b"TZif") || b.get(p..p + 44).is_none() {
            return Err(invalid("Invalid TZif header"));
        }
        let mut c = [0; 6];
        for (i, v) in c.iter_mut().enumerate() {
            *v = u32::from_be_bytes(b[p + 20 + i * 4..p + 24 + i * 4].try_into().unwrap()) as usize;
        }
        if c[3] > 8192
            || c[4] == 0
            || c[4] > 256
            || c[5] > 65536
            || c[2] > 256
            || c[0] > 256
            || c[1] > 256
        {
            return Err(invalid("TZif counts exceed bounds"));
        }
        Ok(c)
    }
    let first = header(bytes, 0)?;
    let (p, w, c) = if matches!(bytes[4], b'2' | b'3' | b'4') {
        let p = 44 + first[3] * 5 + first[4] * 6 + first[5] + first[2] * 8 + first[0] + first[1];
        (p, 8, header(bytes, p)?)
    } else if bytes[4] == 0 {
        (0, 4, first)
    } else {
        return Err(invalid("Unsupported TZif version"));
    };
    if c[2] != 0 {
        return Err(invalid("Leap-second timezone files are unsupported"));
    }
    let start = p + 44;
    let types = start + c[3] * (w + 1);
    let end = types + c[4] * 6 + c[5] + c[2] * (w + 4) + c[0] + c[1];
    if end > bytes.len() {
        return Err(invalid("Truncated TZif"));
    }
    let mut offsets = Vec::new();
    for i in 0..c[4] {
        let p = types + i * 6;
        let o = i32::from_be_bytes(bytes[p..p + 4].try_into().unwrap());
        if !(-86400..=86400).contains(&o) || bytes[p + 4] > 1 || usize::from(bytes[p + 5]) >= c[5] {
            return Err(invalid("Invalid TZif type"));
        }
        offsets.push(o);
    }
    let mut transitions = Vec::new();
    for i in 0..c[3] {
        let p = start + i * w;
        let t = if w == 8 {
            i64::from_be_bytes(bytes[p..p + 8].try_into().unwrap())
        } else {
            i64::from(i32::from_be_bytes(bytes[p..p + 4].try_into().unwrap()))
        };
        let kind = usize::from(bytes[start + c[3] * w + i]);
        if kind >= offsets.len() || transitions.last().is_some_and(|(last, _)| *last >= t) {
            return Err(invalid("Invalid TZif transition"));
        }
        transitions.push((t, kind));
    }
    Ok(Zone {
        transitions,
        fixed_tail: if w == 8 {
            fixed_footer(&bytes[end..])
        } else {
            None
        },
        offsets,
    })
}
/// Parse bounded, explicit TZif transitions; fixed zones have no transition bound.
pub fn resolve_bytes(
    local: &str,
    timezone: &str,
    bytes: &[u8],
    fold: Fold,
    grace_seconds: u32,
    missed: MissedPolicy,
) -> io::Result<Occurrence> {
    zone_name(timezone)?;
    if bytes.len() > 1024 * 1024 {
        return Err(invalid("Oversized timezone"));
    }
    let wall = civil(local)?;
    let zone = tzif(bytes)?;
    let mut candidates = BTreeSet::new();
    for offset in &zone.offsets {
        let utc = wall - i64::from(*offset);
        let index = zone.transitions.partition_point(|(t, _)| *t <= utc);
        if !zone.transitions.is_empty()
            && (index == 0
                || (utc > zone.transitions.last().unwrap().0 && zone.fixed_tail != Some(*offset)))
        {
            continue;
        }
        let actual = if index == 0 {
            zone.offsets[0]
        } else {
            zone.offsets[zone.transitions[index - 1].1]
        };
        if actual == *offset {
            candidates.insert((utc, *offset));
        }
    }
    let chosen = match (candidates.len(), fold) {
        (0, _) => {
            return Err(invalid(
                "Nonexistent local time or outside explicit timezone coverage",
            ));
        }
        (1, _) => *candidates.first().unwrap(),
        (_, Fold::First) => *candidates.first().unwrap(),
        (_, Fold::Last) => *candidates.last().unwrap(),
        (_, Fold::Reject) => {
            return Err(invalid("Ambiguous local time requires FOLD(*FIRST|*LAST)"));
        }
    };
    let o = Occurrence {
        local: local.into(),
        timezone: timezone.into(),
        timezone_digest: Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
        offset_seconds: chosen.1,
        due_utc: chosen.0,
        grace_seconds,
        missed,
    };
    o.validate()?;
    Ok(o)
}
pub fn resolve(
    local: &str,
    timezone: &str,
    fold: Fold,
    grace_seconds: u32,
    missed: MissedPolicy,
) -> io::Result<Occurrence> {
    let b = load_zone(timezone)?;
    resolve_bytes(local, timezone, &b, fold, grace_seconds, missed)
}
fn load_zone(timezone: &str) -> io::Result<Vec<u8>> {
    zone_name(timezone)?;
    let root = Path::new("/usr/share/zoneinfo").canonicalize()?;
    let path = root.join(timezone).canonicalize()?;
    if !path.starts_with(&root) {
        return Err(invalid("Timezone alias escapes trusted root"));
    }
    read_zone_file(&path, fs::metadata("/")?.uid())
}
/// One protected timezone read for the entire finite series. A missing/ambiguous
/// date rejects the complete expansion; captured instants are never recomputed.
pub fn resolve_daily(
    local: &str,
    timezone: &str,
    fold: Fold,
    grace: u32,
    missed: MissedPolicy,
    count: u16,
) -> io::Result<Vec<Occurrence>> {
    resolve_recurrence(
        local,
        timezone,
        fold,
        grace,
        missed,
        Recurrence {
            cadence: Cadence::Daily,
            count,
        },
    )
}
pub fn resolve_daily_bytes(
    local: &str,
    timezone: &str,
    bytes: &[u8],
    fold: Fold,
    grace: u32,
    missed: MissedPolicy,
    count: u16,
) -> io::Result<Vec<Occurrence>> {
    resolve_recurrence_bytes(
        local,
        timezone,
        bytes,
        fold,
        grace,
        missed,
        Recurrence {
            cadence: Cadence::Daily,
            count,
        },
    )
}
pub fn resolve_recurrence(
    local: &str,
    timezone: &str,
    fold: Fold,
    grace: u32,
    missed: MissedPolicy,
    recurrence: Recurrence,
) -> io::Result<Vec<Occurrence>> {
    resolve_recurrence_bytes(
        local,
        timezone,
        &load_zone(timezone)?,
        fold,
        grace,
        missed,
        recurrence,
    )
}
pub fn resolve_recurrence_bytes(
    local: &str,
    timezone: &str,
    bytes: &[u8],
    fold: Fold,
    grace: u32,
    missed: MissedPolicy,
    recurrence: Recurrence,
) -> io::Result<Vec<Occurrence>> {
    if !(2..=32).contains(&recurrence.count) {
        return Err(invalid("Finite recurrence COUNT requires2..32"));
    }
    let mut next = local.to_string();
    let mut occurrences = Vec::new();
    for index in 0..recurrence.count {
        if index > 0 {
            next = recurrence.cadence.next_local(&next)?;
        }
        occurrences.push(resolve_bytes(&next, timezone, bytes, fold, grace, missed)?);
    }
    Ok(occurrences)
}
pub(super) fn next_local(local: &str) -> io::Result<String> {
    civil(local)?;
    let y = local[0..4].parse::<u32>().unwrap();
    let m = local[5..7].parse::<usize>().unwrap();
    let d = local[8..10].parse::<u32>().unwrap();
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let (y, m, d) = if d < days[m - 1] {
        (y, m, d + 1)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    };
    let s = format!("{y:04}-{m:02}-{d:02}{}", &local[10..]);
    civil(&s)?;
    Ok(s)
}
fn read_zone_file(path: &Path, expected_uid: u32) -> io::Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    if !m.is_file() || m.uid() != expected_uid || m.mode() & 0o022 != 0 || m.len() > 1024 * 1024 {
        return Err(invalid(format!(
            "Unsafe system timezone file: regular={} owner={} expected={} mode={:o} bytes={}",
            m.is_file(),
            m.uid(),
            expected_uid,
            m.mode(),
            m.len()
        )));
    }
    crate::persistence::read_bounded(f, 1024 * 1024)
}

/// Immutable original TZif data for a trusted durable cursor, never refreshed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapturedZone {
    name: String,
    digest: String,
    bytes: Vec<u8>,
}
impl CapturedZone {
    pub fn read(name: &str) -> io::Result<Self> {
        Self::from_bytes(name, &load_zone(name)?)
    }
    /// Trusted fixture/core input only; production adapters must use read().
    pub fn from_bytes(name: &str, bytes: &[u8]) -> io::Result<Self> {
        let zone = Self {
            name: name.into(),
            digest: Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
            bytes: bytes.to_vec(),
        };
        zone.validate()?;
        Ok(zone)
    }
    pub(super) fn validate(&self) -> io::Result<()> {
        zone_name(&self.name)?;
        if self.bytes.len() > 1024 * 1024
            || self.digest
                != Sha256::digest(&self.bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
        {
            return Err(invalid("Captured timezone integrity mismatch"));
        }
        tzif(&self.bytes)?;
        Ok(())
    }
    pub fn resolve(
        &self,
        local: &str,
        fold: Fold,
        grace: u32,
        missed: MissedPolicy,
    ) -> io::Result<Occurrence> {
        self.validate()?;
        resolve_bytes(local, &self.name, &self.bytes, fold, grace, missed)
    }
}
/// Trusted admission payload; service must authenticate all original dependencies.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admission {
    pub name: String,
    pub queue: String,
    pub command: String,
    pub context: JobContext,
    pub priority: u8,
    pub policy: Option<ExecutionPolicy>,
    #[serde(default = "execution::default_seconds")]
    pub host_execution_seconds: u64,
}
#[cfg(test)]
mod tests {
    use super::super::tests::{context, fixture};
    pub(super) fn fixture_resolve(
        local: &str,
        zone: &str,
        fold: Fold,
        grace: u32,
        missed: MissedPolicy,
    ) -> io::Result<Occurrence> {
        let bytes: &[u8] = match zone {
            "Etc/UTC" => include_bytes!("../../tests/fixtures/timezone/utc.tzif"),
            "America/New_York" => include_bytes!("../../tests/fixtures/timezone/new-york.tzif"),
            "America/Argentina/Buenos_Aires" => {
                include_bytes!("../../tests/fixtures/timezone/buenos-aires.tzif")
            }
            _ => return Err(invalid("Fixture timezone unavailable")),
        };
        resolve_bytes(local, zone, bytes, fold, grace, missed)
    }
    use super::*;
    fn bytes(dynamic: bool) -> Vec<u8> {
        let mut b = b"TZif\0".to_vec();
        b.resize(20, 0);
        for n in [
            0u32,
            0,
            0,
            if dynamic { 3 } else { 0 },
            if dynamic { 2 } else { 1 },
            2,
        ] {
            b.extend(n.to_be_bytes());
        }
        if dynamic {
            for t in [10000i32, 20000, 50000] {
                b.extend(t.to_be_bytes());
            }
            b.extend([1, 0, 0]);
        }
        b.extend(0i32.to_be_bytes());
        b.extend([0, 0]);
        if dynamic {
            b.extend(3600i32.to_be_bytes());
            b.extend([1, 0]);
        }
        b.extend(b"Z\0");
        b
    }
    fn occurrence(missed: MissedPolicy) -> Occurrence {
        resolve_bytes(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            &bytes(false),
            Fold::Reject,
            10,
            missed,
        )
        .unwrap()
    }
    fn admission() -> Admission {
        Admission {
            name: "TIMED".into(),
            queue: "QBATCH".into(),
            command: "CALL PGM(QGPL/TEST)".into(),
            context: context(),
            priority: 50,
            policy: None,
            host_execution_seconds: execution::DEFAULT_SECONDS,
        }
    }
    #[test]
    fn civil_validation_leap_days_and_no_process_global_timezone() {
        assert_eq!(civil("1970-01-01T00:00:00").unwrap(), 0);
        assert_eq!(civil("2000-03-01T00:00:00").unwrap(), 951868800);
        for s in [
            "2026-02-29T00:00:00",
            "2024-04-31T00:00:00",
            "2026-01-01T24:00:00",
            "2026-01-01T00:00:60",
            "2026-01-01t00:00:00",
            "2100-01-01T00:00:00",
        ] {
            assert!(civil(s).is_err());
        }
        assert!(civil("2024-02-29T00:00:00").is_ok());
    }
    #[test]
    fn synthetic_gap_fold_and_explicit_transition_coverage() {
        let b = bytes(true);
        assert!(
            resolve_bytes(
                "1970-01-01T03:00:00",
                "Test/Zone",
                &b,
                Fold::First,
                0,
                MissedPolicy::RunOnce
            )
            .is_err()
        );
        let local = "1970-01-01T06:00:00";
        assert!(
            resolve_bytes(
                local,
                "Test/Zone",
                &b,
                Fold::Reject,
                0,
                MissedPolicy::RunOnce
            )
            .is_err()
        );
        let a = resolve_bytes(
            local,
            "Test/Zone",
            &b,
            Fold::First,
            0,
            MissedPolicy::RunOnce,
        )
        .unwrap();
        let z =
            resolve_bytes(local, "Test/Zone", &b, Fold::Last, 0, MissedPolicy::RunOnce).unwrap();
        assert_eq!(z.due_utc - a.due_utc, 3600);
        assert_eq!(a.offset_seconds, 3600);
        assert_eq!(z.offset_seconds, 0);
        assert!(
            resolve_bytes(
                "2026-01-01T00:00:00",
                "Test/Zone",
                &b,
                Fold::Last,
                0,
                MissedPolicy::RunOnce
            )
            .is_err()
        );
    }
    #[test]
    fn captured_iana_transitions_and_zones() {
        let l = "2026-11-01T01:30:00";
        let a =
            fixture_resolve(l, "America/New_York", Fold::First, 0, MissedPolicy::RunOnce).unwrap();
        let z =
            fixture_resolve(l, "America/New_York", Fold::Last, 0, MissedPolicy::RunOnce).unwrap();
        assert_eq!(z.due_utc - a.due_utc, 3600);
        assert_eq!(a.offset_seconds, -14400);
        assert_eq!(z.offset_seconds, -18000);
        assert!(
            fixture_resolve(
                "2026-03-08T02:30:00",
                "America/New_York",
                Fold::Reject,
                0,
                MissedPolicy::RunOnce
            )
            .is_err()
        );
        let utc = fixture_resolve(l, "Etc/UTC", Fold::Reject, 0, MissedPolicy::RunOnce).unwrap();
        let ar = fixture_resolve(
            l,
            "America/Argentina/Buenos_Aires",
            Fold::Reject,
            0,
            MissedPolicy::RunOnce,
        )
        .unwrap();
        assert_eq!(ar.due_utc - utc.due_utc, 10800);
    }
    #[test]
    fn malformed_timezone_and_provenance_fail_closed() {
        let b = bytes(false);
        for name in ["../UTC", "Etc/../UTC", "/UTC", "Etc//UTC"] {
            assert!(
                resolve_bytes(
                    "2026-01-01T00:00:00",
                    name,
                    &b,
                    Fold::First,
                    0,
                    MissedPolicy::RunOnce
                )
                .is_err()
            );
        }
        for i in 0..b.len() {
            assert!(tzif(&b[..i]).is_err());
        }
        let mut o = occurrence(MissedPolicy::Skip);
        o.offset_seconds = i32::MIN;
        assert!(o.validate().is_err());
        o = occurrence(MissedPolicy::Skip);
        o.due_utc += 1;
        assert!(o.validate().is_err());
        assert!(
            resolve_bytes(
                "2026-01-01T00:00:00",
                "UTC",
                &b,
                Fold::Reject,
                86401,
                MissedPolicy::RunOnce
            )
            .is_err()
        );
    }
    #[test]
    fn due_restart_backward_clock_and_uncertain_attempt_never_duplicate() {
        let (r, mut s) = fixture(2);
        let o = occurrence(MissedPolicy::RunOnce);
        let due = o.due_utc;
        let n = s.submit_occurrence(admission(), Some(o.clone())).unwrap();
        assert!(s.claim_next_at(due - 1).unwrap().is_none());
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.snapshot().unwrap().jobs[&n].occurrence, Some(o));
        assert!(s.claim_next_at(due - 100).unwrap().is_none());
        assert_eq!(s.claim_next_at(due + 500).unwrap().unwrap().number, n);
        assert!(s.claim_next_at(due).unwrap().is_none());
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert!(s.claim_next_at(due + 1000).is_err());
        s.acknowledge_interrupted(n).unwrap();
        assert!(s.claim_next_at(due + 1000).unwrap().is_none());
        assert_eq!(s.snapshot().unwrap().next_number, n + 1);
    }
    #[test]
    fn skip_boundary_held_jobs_and_recovery_record_missed_without_launch() {
        let (r, mut s) = fixture(3);
        let o = occurrence(MissedPolicy::Skip);
        let due = o.due_utc;
        let a = s.submit_occurrence(admission(), Some(o.clone())).unwrap();
        let b = s.submit_occurrence(admission(), Some(o)).unwrap();
        s.hold_pending(a, true).unwrap();
        s.hold_pending(b, true).unwrap();
        assert!(s.claim_next_at(due + 10).unwrap().is_none());
        assert_eq!(s.snapshot().unwrap().jobs[&a].state, JobState::Held);
        assert!(s.claim_next_at(due + 11).unwrap().is_none());
        for n in [a, b] {
            assert_eq!(
                s.snapshot().unwrap().jobs[&n].result,
                Some(JobResult::Missed)
            );
            assert!(s.snapshot().unwrap().jobs[&n].process.is_none());
        }
        drop(s);
        let mut s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert!(s.claim_next_at(due).unwrap().is_none());
        assert!(s.hold_pending(a, false).is_err());
    }
    #[test]
    fn invalid_admission_atomic_and_v6_migration_preserves_state() {
        let (r, mut s) = fixture(1);
        let o = occurrence(MissedPolicy::RunOnce);
        let n = s.submit_occurrence(admission(), Some(o.clone())).unwrap();
        let before = fs::read(r.path().join("scheduler/state.json")).unwrap();
        let mut bad = o;
        bad.due_utc += 1;
        assert!(s.submit_occurrence(admission(), Some(bad)).is_err());
        assert_eq!(
            before,
            fs::read(r.path().join("scheduler/state.json")).unwrap()
        );
        assert_eq!(s.snapshot().unwrap().next_number, n + 1);
        let mut state = s.snapshot().unwrap().clone();
        drop(s);
        state.version = 6;
        fs::write(
            r.path().join("scheduler/state.json"),
            serde_json::to_vec(&state).unwrap(),
        )
        .unwrap();
        assert!(Scheduler::open(&r.path().join("scheduler")).is_err());
        state.jobs.get_mut(&n).unwrap().occurrence = None;
        fs::write(
            r.path().join("scheduler/state.json"),
            serde_json::to_vec(&state).unwrap(),
        )
        .unwrap();
        let s = Scheduler::open(&r.path().join("scheduler")).unwrap();
        assert_eq!(s.snapshot().unwrap().version, super::super::VERSION);
        assert_eq!(s.snapshot().unwrap().jobs[&n], state.jobs[&n]);
    }
}
#[cfg(test)]
mod integration_tests {
    use super::super::tests::{context, fixture};
    use super::tests::fixture_resolve;
    use super::*;
    #[test]
    fn fixed_footer_exact_complete_and_dynamic_rules_not_extrapolated() {
        assert_eq!(fixed_footer(b"\n<-03>3\n"), Some(-10800));
        assert_eq!(fixed_footer(b"\nUTC0\n"), Some(0));
        assert_eq!(fixed_footer(b"\nGMT-5:30\n"), Some(19800));
        for b in [
            b"\nEST5EDT,M3.2.0,M11.1.0\n".as_slice(),
            b"\nUTC25\n",
            b"\nUTC0\nextra",
            b"\nUTC1:60\n",
        ] {
            assert_eq!(fixed_footer(b), None);
        }
    }
    #[test]
    fn timed_claim_keeps_both_budgets_and_captured_class_policy() {
        let (_r, mut s) = fixture(4);
        s.bind_catalog_subsystem("QBATCH", "sbs-id").unwrap();
        s.bind_catalog_queue(
            "QBATCH",
            QueueBinding {
                queue: "QBATCH".into(),
                queue_id: "queue-id".into(),
                subsystem: "QBATCH".into(),
                subsystem_id: "sbs-id".into(),
            },
        )
        .unwrap();
        for scope in [resources::Scope::Queue, resources::Scope::Subsystem] {
            s.set_resource_budget(
                scope,
                "QBATCH",
                Some(resources::Budget { declared_as_mb: 64 }),
            )
            .unwrap();
        }
        let r = DefinitionRef {
            spec: "QGPL/DEF".into(),
            id: "id".into(),
            digest: "a".repeat(64),
        };
        let p = ExecutionPolicy {
            jobd: r.clone(),
            class: r,
            cpu_seconds: 1,
            memory_mb: 64,
            elapsed_seconds: 1,
            run_priority: None,
            aging_step: None,
            routing: None,
        };
        let o = fixture_resolve(
            "2026-10-09T12:00:00",
            "Etc/UTC",
            Fold::Reject,
            0,
            MissedPolicy::RunOnce,
        )
        .unwrap();
        let due = o.due_utc;
        let mut numbers = Vec::new();
        for _ in 0..2 {
            numbers.push(
                s.submit_occurrence(
                    Admission {
                        name: "TIMED".into(),
                        queue: "QBATCH".into(),
                        command: "CALL PGM(QGPL/TEST)".into(),
                        context: context(),
                        priority: 50,
                        policy: Some(p.clone()),
                        host_execution_seconds: execution::DEFAULT_SECONDS,
                    },
                    Some(o.clone()),
                )
                .unwrap(),
            );
        }
        assert!(s.claim_next_at(due - 1).unwrap().is_none());
        assert_eq!(s.claim_next_at(due).unwrap().unwrap().number, numbers[0]);
        assert!(s.claim_next_at(due + 1).unwrap().is_none());
        assert_eq!(
            resources::usage(s.snapshot().unwrap(), resources::Scope::Subsystem, "QBATCH")
                .unwrap()
                .declared_as_mb,
            64
        );
        s.finish(
            numbers[0],
            JobResult::LaunchError("controlled before effects".into()),
        )
        .unwrap();
        assert_eq!(
            s.claim_next_at(due + 2).unwrap().unwrap().number,
            numbers[1]
        );
        assert_eq!(s.snapshot().unwrap().jobs[&numbers[1]].policy, Some(p));
        assert_eq!(s.snapshot().unwrap().jobs[&numbers[1]].occurrence, Some(o));
    }
}
#[cfg(test)]
mod file_security_tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    #[test]
    fn unsafe_group_world_modes_wrong_owner_and_alias_are_rejected_without_change() {
        let r = tempfile::tempdir().unwrap();
        let path = r.path().join("zone");
        let bytes = include_bytes!("../../tests/fixtures/timezone/utc.tzif");
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let uid = fs::metadata(&path).unwrap().uid();
        assert_eq!(read_zone_file(&path, uid).unwrap(), bytes);
        assert!(read_zone_file(&path, uid.wrapping_add(1)).is_err());
        for mode in [0o620, 0o602, 0o777] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            assert!(read_zone_file(&path, uid).is_err());
            assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, mode);
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let alias = r.path().join("alias");
        symlink(&path, &alias).unwrap();
        assert!(read_zone_file(&alias, uid).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    #[test]
    fn directory_and_oversized_timezone_rejected_before_parse() {
        let r = tempfile::tempdir().unwrap();
        let uid = fs::metadata(r.path()).unwrap().uid();
        assert!(read_zone_file(r.path(), uid).is_err());
        let path = r.path().join("large");
        let f = File::create(&path).unwrap();
        f.set_len(1024 * 1024 + 1).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_zone_file(&path, uid).is_err());
        assert_eq!(fs::metadata(&path).unwrap().len(), 1024 * 1024 + 1);
    }
}
