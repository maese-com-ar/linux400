use anyhow::Result;
use crossterm::{
    cursor::Show,
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use l400::{
    WorkloadType, assign_to_workload, cgroup::JobStatus, create_l400_slices, register_current_job,
    remove_job, update_job_status,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

fn main() -> Result<()> {
    // La TUI es un workload interactivo, pero la falla en cgroups no debe impedir el login.
    let _ = create_l400_slices();
    let _ = assign_to_workload(std::process::id() as u64, WorkloadType::Interactive);
    let _ = register_current_job(
        "OS400-TUI",
        WorkloadType::Interactive,
        JobStatus::Active,
        "os400-tui",
    );
    let pid = std::process::id() as u64;

    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore_terminal();
        previous_hook(info);
    }));
    let mut terminal = setup_terminal()?;
    let _terminal_guard = TerminalGuard;
    let result = run_app(&mut terminal);
    let _ = update_job_status(pid, JobStatus::Completed);
    let _ = remove_job(pid);
    result
}

struct TerminalGuard;
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = restore_terminal();
    }
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<std::io::Stdout>>> {
    use std::io::stdout;
    use std::os::fd::AsFd;
    // Match Crossterm's controlling-terminal lookup rather than relying on
    // an external stty applet or assuming stdin owns the same terminal.
    let controlling = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty");
    match controlling {
        Ok(tty) => {
            os400_tui::terminal_size::ensure_nonzero_size(tty.as_fd())?;
        }
        Err(_) => {
            os400_tui::terminal_size::ensure_nonzero_size(stdout().as_fd())?;
        }
    }

    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    if let Err(error) = enable_raw_mode() {
        let _ = restore_terminal();
        return Err(error.into());
    }

    let backend = CrosstermBackend::new(stdout());
    match Terminal::new(backend) {
        Ok(terminal) => Ok(terminal),
        Err(error) => {
            let _ = restore_terminal();
            Err(error.into())
        }
    }
}

fn restore_terminal() -> Result<()> {
    use std::io::stdout;

    execute!(stdout(), Show, DisableBracketedPaste, LeaveAlternateScreen)?;
    disable_raw_mode()?;
    Ok(())
}

fn run_app<T>(terminal: &mut Terminal<T>) -> Result<()>
where
    T: ratatui::backend::Backend,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let mut app = match std::env::args_os().skip(1).collect::<Vec<_>>().as_slice() {
        [] => os400_tui::App::new(),
        [flag] if flag == "--account-terminal" => os400_tui::App::installed_account()?,
        _ => anyhow::bail!("Invalid terminal arguments."),
    };
    app.run(terminal)?;
    Ok(())
}
