//! Disposable fixture program; reports actual inherited process limits.
fn main() {
    let mut cpu = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    let mut memory = cpu;
    assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_CPU, &mut cpu) }, 0);
    assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut memory) }, 0);
    println!("CPU={} AS={}", cpu.rlim_cur, memory.rlim_cur);
    if std::env::args().nth(1).as_deref() == Some("sleep") {
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
