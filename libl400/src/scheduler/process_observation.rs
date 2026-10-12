//! Read-only process measurements bound to boot/start identity; no quota enforcement.
use super::ProcessIdentity;
use std::{fs, io};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSample {
    pub state: String,
    pub cpu_ms: u64,
    pub rss_kib: u64,
    pub virtual_kib: u64,
}
impl ProcessSample {
    pub fn read(expected: &ProcessIdentity) -> io::Result<Option<Self>> {
        let stat = match fs::read_to_string(format!("/proc/{}/stat", expected.pid)) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if ticks <= 0 || page <= 0 {
            return Err(io::Error::other("Process measurement units unavailable"));
        }
        Self::from_stat(expected, boot.trim(), &stat, ticks as u64, page as u64)
    }
    fn from_stat(
        expected: &ProcessIdentity,
        boot: &str,
        stat: &str,
        ticks: u64,
        page: u64,
    ) -> io::Result<Option<Self>> {
        let invalid = || io::Error::other("Invalid process measurement");
        if ticks == 0 || page == 0 {
            return Err(invalid());
        }
        let identity = ProcessIdentity::from_stat(expected.pid, boot.into(), stat)?;
        if &identity != expected {
            return Ok(None);
        }
        let close = stat.rfind(')').ok_or_else(invalid)?;
        let fields: Vec<_> = stat[close + 1..].split_whitespace().collect();
        let state = *fields.first().ok_or_else(invalid)?;
        if state.len() != 1 || !b"RSDZTWtXxIKP".contains(&state.as_bytes()[0]) {
            return Err(invalid());
        }
        let number = |n: usize| {
            fields
                .get(n)
                .ok_or_else(invalid)?
                .parse::<u64>()
                .map_err(|_| invalid())
        };
        let cpu_ms = number(11)?
            .checked_add(number(12)?)
            .and_then(|v| v.checked_mul(1000))
            .ok_or_else(invalid)?
            / ticks;
        let virtual_kib = number(20)? / 1024;
        let rss_kib = number(21)?.checked_mul(page).ok_or_else(invalid)? / 1024;
        Ok(Some(Self {
            state: state.into(),
            cpu_ms,
            rss_kib,
            virtual_kib,
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn stat() -> String {
        let mut fields = vec!["0"; 22];
        fields[0] = "S";
        fields[11] = "400";
        fields[12] = "40";
        fields[19] = "999";
        fields[20] = "131072";
        fields[21] = "10";
        format!("42 (name (with spaces)) {}", fields.join(" "))
    }
    fn identity() -> ProcessIdentity {
        ProcessIdentity {
            pid: 42,
            boot_id: "test-boot".into(),
            start_ticks: 999,
        }
    }
    #[test]
    fn sampled_units_and_complex_comm_bind_to_exact_process() {
        let s = ProcessSample::from_stat(&identity(), "test-boot", &stat(), 100, 4096)
            .unwrap()
            .unwrap();
        assert_eq!((s.cpu_ms, s.rss_kib, s.virtual_kib), (4400, 40, 128));
        assert_eq!(s.state, "S");
    }
    #[test]
    fn reused_pid_changed_boot_and_invalid_stats_never_become_measurements() {
        let mut expected = identity();
        expected.start_ticks += 1;
        assert!(
            ProcessSample::from_stat(&expected, "test-boot", &stat(), 100, 4096)
                .unwrap()
                .is_none()
        );
        assert!(
            ProcessSample::from_stat(&identity(), "other-boot", &stat(), 100, 4096)
                .unwrap()
                .is_none()
        );
        for bad in [
            "42 (x) S 0".into(),
            stat().replace("400 40", "-1 40"),
            stat().replace("131072 10", "131072 -1"),
            stat().replace("400 40", "18446744073709551615 40"),
        ] {
            assert!(ProcessSample::from_stat(&identity(), "test-boot", &bad, 100, 4096).is_err());
        }
    }
    #[test]
    fn current_process_is_observed_without_signalling_or_changing_identity() {
        let id = ProcessIdentity::read(std::process::id()).unwrap();
        let sample = ProcessSample::read(&id).unwrap().unwrap();
        assert!(sample.virtual_kib > 0);
        let mut stale = id.clone();
        stale.start_ticks += 1;
        assert!(ProcessSample::read(&stale).unwrap().is_none());
        assert_eq!(ProcessIdentity::read(id.pid).unwrap(), id);
    }
}
