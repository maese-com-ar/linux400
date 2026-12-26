use l400::{
    WorkloadType, assign_to_workload, cgroup::JobStatus, list_jobs, register_current_job,
    register_job, remove_job, update_job_status,
};
use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn current_user() -> String {
    std::env::var("SUDO_USER")
        .ok()
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| "l400".to_string())
}

fn report_assignment(pid: u64, workload: WorkloadType, subsystem: &str) {
    match assign_to_workload(pid, workload) {
        Ok(()) => println!("CGROUP {subsystem} ASSIGNED"),
        Err(error) => println!("CGROUP {subsystem} DEGRADED ({error})"),
    }
}

fn snapshot() -> Result<()> {
    println!("== Workload snapshot ==");
    for job in list_jobs()? {
        println!(
            "{} {} {} {} {}",
            job.pid, job.name, job.user, job.status, job.subsystem
        );
    }
    Ok(())
}

fn batch_output(output: Output) -> io::Result<Vec<u8>> {
    if !output.status.success() {
        return Err(io::Error::other(format!("BATCHDEMO {}", output.status)));
    }
    Ok(output.stdout)
}

fn finish(pid: u64, name: &str, result: Result<()>) -> Result<()> {
    let status = if result.is_ok() {
        JobStatus::Completed
    } else {
        JobStatus::Failed
    };
    let updated = update_job_status(pid, status);
    let removed = remove_job(pid);
    updated?;
    println!("{name} {status}");
    result?;
    removed?;
    Ok(())
}

fn run_batch() -> Result<()> {
    // Keep the child alive until the snapshot, even under a slow scheduler.
    let mut child = Command::new("/bin/sh")
        .args([
            "-c",
            "read -r start || exit 1; printf 'Linux/400 batch demo\\n'",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let pid = u64::from(child.id());
    report_assignment(pid, WorkloadType::Batch, "QBATCH");
    if let Err(error) = register_job(
        pid,
        "BATCHDEMO",
        &current_user(),
        WorkloadType::Batch,
        JobStatus::Active,
        "printf 'Linux/400 batch demo'",
    ) {
        // wait_with_output closes stdin. EOF cancels the batch before printf.
        child.wait_with_output()?;
        return Err(error.into());
    }
    let start = snapshot().and_then(|()| {
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(b"go\n")?;
        Ok(())
    });
    let output = child.wait_with_output().and_then(batch_output);
    finish(
        pid,
        "BATCHDEMO",
        start.and_then(|()| {
            println!("== Batch output ==");
            io::stdout().write_all(&output?)?;
            Ok(())
        }),
    )
}

fn main() -> Result<()> {
    report_assignment(
        u64::from(std::process::id()),
        WorkloadType::Interactive,
        "QINTER",
    );
    let pid = register_current_job(
        "WORKLOADDEMO",
        WorkloadType::Interactive,
        JobStatus::Active,
        "workload_demo",
    )?;
    finish(pid, "WORKLOADDEMO", run_batch())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_banner_does_not_hide_a_batch_failure() {
        let child = Command::new("/bin/sh")
            .args(["-c", "printf 'Linux/400 batch demo\\n'; exit 17"])
            .output()
            .unwrap();
        assert_eq!(child.stdout, b"Linux/400 batch demo\n");
        assert!(batch_output(child).unwrap_err().to_string().contains("17"));
    }
}
