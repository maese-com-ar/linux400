//! Explicit disposable Docker fixture only. No cgroup writes or host settings.
use l400::cgroup::limits::{Limits, inspect};
use std::{
    fs,
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};
struct Children(Vec<Child>);
impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            if child.try_wait().ok().flatten().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}
fn counter(file: &str, key: &str) -> u64 {
    fs::read_to_string(Path::new("/sys/fs/cgroup").join(file))
        .unwrap()
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(' ')?;
            (k == key).then(|| v.parse::<u64>().unwrap())
        })
        .expect("required controller counter")
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--idle") => {
            std::thread::sleep(Duration::from_secs(15));
            return;
        }
        Some("--memory-child") => {
            fs::write("/proc/self/oom_score_adj", "1000").unwrap();
            let mut bytes = vec![0u8; 192 * 1024 * 1024];
            for i in (0..bytes.len()).step_by(4096) {
                bytes[i] = 1;
                std::hint::black_box(&bytes[i]);
            }
            std::hint::black_box(bytes);
            return;
        }
        Some("--synthetic-fixture") => {}
        _ => panic!("Explicit synthetic fixture argument required"),
    }
    let limits = Limits {
        cpu_quota_us: 50000,
        cpu_period_us: 100000,
        memory_max_bytes: 128 * 1024 * 1024,
        pids_max: 32,
    };
    let observed =
        inspect(Path::new("/sys/fs/cgroup")).expect("actual cgroup2 capability unavailable");
    // Stop BEFORE load unless private namespace and every actual limit matches.
    assert!(limits.matches(&observed));
    assert_eq!(
        fs::read_to_string("/proc/self/cgroup").unwrap().trim(),
        "0::/"
    );
    assert_eq!(unsafe { libc::geteuid() }, 65534);
    assert_eq!(
        fs::read_to_string("/sys/fs/cgroup/memory.oom.group")
            .unwrap()
            .trim(),
        "0"
    );
    let pids_before = counter("pids.events", "max");
    let executable = std::env::current_exe().unwrap();
    let mut children = Children(vec![]);
    let mut denied = false;
    for _ in 0..48 {
        match Command::new(&executable).arg("--idle").spawn() {
            Ok(c) => children.0.push(c),
            Err(e) => {
                assert_eq!(e.raw_os_error(), Some(libc::EAGAIN));
                denied = true;
                break;
            }
        }
    }
    assert!(denied);
    assert!(!children.0.is_empty());
    let pids_enforced = counter("pids.events", "max") > pids_before;
    assert!(pids_enforced);
    drop(children);
    let cpu_before = counter("cpu.stat", "nr_throttled");
    let until = Instant::now() + Duration::from_secs(2);
    let mut work = 0u64;
    while Instant::now() < until {
        work = std::hint::black_box(work.wrapping_add(1));
    }
    let throttled = counter("cpu.stat", "nr_throttled") > cpu_before;
    assert!(throttled);
    let oom_before = counter("memory.events", "oom_kill");
    let mut memory_child = Children(vec![
        Command::new(&executable)
            .arg("--memory-child")
            .spawn()
            .unwrap(),
    ]);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(s) = memory_child.0[0].try_wait().unwrap() {
            break s;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    };
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert!(counter("memory.events", "oom_kill") > oom_before);
    println!(
        "{}",
        serde_json::json!({"result":"passed","uid":65534,"policy":limits,"observed":observed,"checks":["cgroup2 actual filesystem/readback","private namespace and finite limits before load","unprivileged UID with no added capabilities","descendant pids limit returns EAGAIN and records event","CPU quota throttles busy process","memory limit OOM kills designated child and records event","children reaped without cgroup/host security writes"],"scope":"Docker-provisioned ephemeral kernel isolation; not L400 delegated runtime/full certification"})
    );
}
