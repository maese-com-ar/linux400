/// Funciones C públicas del runtime Linux/400.
/// Estas son invocadas por los programas CL compilados por `clc`.
/// Cada función implementa la semántica del comando OS/400 correspondiente
/// delegando a los módulos internos de `libl400`.
use std::ffi::CStr;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn c_str_to_string(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
}

fn now_epoch_string() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

fn parse_command_fields(input: &str) -> Option<std::collections::HashMap<String, String>> {
    match crate::cl::parse_fields(input) {
        Ok(fields) => Some(fields.into_iter().collect()),
        Err(error) => {
            emit_status("CPF0006", None, &error.to_string());
            None
        }
    }
}

fn resolve_object_spec(
    root: &Path,
    object_spec: &str,
    library_override: Option<&str>,
) -> Option<(String, String, PathBuf)> {
    match crate::object::resolve_object_path(root, object_spec, library_override) {
        Ok(path) => {
            let object = path.file_name()?.to_string_lossy().into_owned();
            let library = path.parent()?.file_name()?.to_string_lossy().into_owned();
            Some((library, object, path))
        }
        Err(error) => {
            emit_status("CPF0006", None, &error.to_string());
            None
        }
    }
}

fn field_or_raw<'a>(
    fields: &'a std::collections::HashMap<String, String>,
    keys: &[&str],
    raw: &'a str,
) -> String {
    keys.iter()
        .find_map(|key| fields.get(*key))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| raw.trim().to_string())
}

fn object_path_from_fields(
    root: &Path,
    fields: &std::collections::HashMap<String, String>,
    raw: &str,
) -> Result<PathBuf, crate::object::ObjectError> {
    let object = field_or_raw(fields, &["OBJ", "FILE", "DTAQ"], raw);
    let library = fields.get("LIB").map(String::as_str);
    match fields.get("OBJTYPE").map(|v| v.trim().to_ascii_uppercase()) {
        Some(kind) if kind != "*ALL" => {
            crate::object::resolve_typed_object_path(root, &object, library, &kind)
        }
        _ => crate::object::resolve_object_path(root, &object, library),
    }
}

fn objtype_matches(path: &Path, requested: Option<&String>) -> bool {
    let requested = requested
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "*ALL".to_string());
    requested == "*ALL"
        || crate::zfs::get_objtype(path)
            .map(|objtype| objtype == requested)
            .unwrap_or(false)
}

fn update_liblist_env(library: &str, make_current: bool) -> String {
    let library = library.trim().to_uppercase();
    let mut libraries = crate::object::library_list_from_env();
    libraries.retain(|entry| !entry.eq_ignore_ascii_case(&library));
    libraries.insert(0, library.clone());
    unsafe {
        std::env::set_var("L400_LIBLIST", libraries.join(":"));
        if make_current {
            std::env::set_var("L400_CURLIB", &library);
        }
    }
    let session_id = crate::runtime::current_session_id();
    let mut state = crate::runtime::read_session_state(&session_id)
        .unwrap_or_else(|_| crate::runtime::default_session_state(session_id));
    if make_current {
        state.current_library = library.clone();
    }
    state.library_list = libraries.clone();
    state.last_message = Some(if make_current {
        format!("Current library changed to {library}")
    } else {
        format!("{library} added to library list")
    });
    let _ = crate::runtime::write_session_state(&state);
    libraries.join(":")
}

fn matches_pattern(value: &str, pattern: &str) -> bool {
    let pattern = pattern.trim().to_uppercase();
    if pattern.is_empty() || pattern == "*ALL" || pattern == "*" {
        return true;
    }
    let value = value.to_uppercase();
    if let Some(prefix) = pattern.strip_suffix('*') {
        return value.starts_with(prefix);
    }
    value == pattern
}

fn audit_runtime(event: &str, object: &Path, message: &str) {
    let user = crate::audit::current_l400_user();
    let _ = crate::audit::audit_event(event, &user, object, message);
}

fn runtime_user() -> String {
    crate::audit::current_l400_user()
}

fn clear_status() {
    crate::ffi::clear_last_cpf();
}

fn set_status(code: &str) {
    crate::ffi::set_last_cpf(code);
}

fn emit_status(code: &str, object: Option<&Path>, detail: &str) {
    set_status(code);
    let status = crate::status::command_status(code);
    let object_text = object
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "-".to_string());
    println!(
        "{} SEV({}) {} OBJ({}) - {}",
        status.code, status.severity, status.message, object_text, detail
    );
    if let Some(path) = object {
        audit_runtime(
            "COMMAND_STATUS",
            path,
            &format!(
                "cpf={} severity={} detail={}",
                status.code, status.severity, detail
            ),
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum PowerDownAction {
    ControlledPowerOff,
    ImmediatePowerOff,
    Restart,
}

#[allow(dead_code)]
impl PowerDownAction {
    fn from_option(option: &str) -> Option<Self> {
        match option.trim().to_uppercase().as_str() {
            "" | "*CNTRLD" | "CNTRLD" | "*CONTROLLED" | "CONTROLLED" => {
                Some(Self::ControlledPowerOff)
            }
            "*IMMED" | "IMMED" | "*IMMEDIATE" | "IMMEDIATE" => Some(Self::ImmediatePowerOff),
            "*RESTART" | "RESTART" | "*REBOOT" | "REBOOT" => Some(Self::Restart),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::ControlledPowerOff => "*CNTRLD",
            Self::ImmediatePowerOff => "*IMMED",
            Self::Restart => "*RESTART",
        }
    }

    fn command_plan(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            Self::ControlledPowerOff => &[
                ("shutdown", &["-h", "now"]),
                ("poweroff", &[]),
                ("halt", &[]),
            ],
            Self::ImmediatePowerOff => &[
                ("poweroff", &["-f"]),
                ("halt", &["-f"]),
                ("shutdown", &["-h", "now"]),
            ],
            Self::Restart => &[("reboot", &["-f"]), ("shutdown", &["-r", "now"])],
        }
    }
}

#[allow(dead_code)]
fn confirmed_yes(value: Option<&String>) -> bool {
    value
        .map(|value| matches!(value.trim().to_uppercase().as_str(), "*YES" | "YES"))
        .unwrap_or(false)
}

#[allow(dead_code)]
fn power_down_dry_run_enabled() -> bool {
    std::env::var("L400_PWRDWNSYS_DRY_RUN")
        .map(|value| matches!(value.trim(), "1" | "true" | "TRUE" | "yes" | "YES"))
        .unwrap_or(false)
}

#[allow(dead_code)]
fn run_power_down_action(action: PowerDownAction) -> std::io::Result<()> {
    if power_down_dry_run_enabled() {
        println!("[PWRDWNSYS] Dry-run activo; no se ejecuta apagado real.");
        return Ok(());
    }

    let _ = Command::new("sync").status();
    let mut last_error = None;
    for (program, args) in action.command_plan() {
        match Command::new(program).args(*args).status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => {
                last_error = Some(std::io::Error::other(format!(
                    "{program} exited with status {status}"
                )));
            }
            Err(error) => last_error = Some(error),
        }
    }

    Err(last_error.unwrap_or_else(|| std::io::Error::other("no power command available")))
}

// l400_sndpgmmsg está definida en ffi.rs — no se duplica aquí.

// Gestión de sistema
// ---------------------------------------------------------------------------

/// WRKSYSSTS — Muestra estado del sistema (CPU, jobs, memoria)
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrksyssts() {
    if crate::ffi::l400_runtime_configured() {
        let source = b"WRKSYSSTS";
        unsafe {
            crate::ffi::l400_command_buffer(source.as_ptr(), source.len() as u32);
        }
        crate::ffi_result::print_message();
        return;
    }
    println!("=== WRKSYSSTS - Estado del Sistema Linux/400 ===");

    // CPU load via /proc/loadavg
    if let Ok(loadavg) = std::fs::read_to_string("/proc/loadavg") {
        let parts: Vec<&str> = loadavg.split_whitespace().collect();
        if parts.len() >= 3 {
            println!(
                "  Carga CPU (1m/5m/15m): {} {} {}",
                parts[0], parts[1], parts[2]
            );
        }
    }

    // Uptime
    if let Ok(uptime) = std::fs::read_to_string("/proc/uptime") {
        let secs: f64 = uptime
            .split_whitespace()
            .next()
            .unwrap_or("0")
            .parse()
            .unwrap_or(0.0);
        let hours = (secs / 3600.0) as u64;
        let mins = ((secs % 3600.0) / 60.0) as u64;
        println!("  Uptime: {}h {}m", hours, mins);
    }

    // Memory
    if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
        for line in meminfo.lines() {
            if line.starts_with("MemTotal:") || line.starts_with("MemAvailable:") {
                println!("  {}", line.trim());
            }
        }
    }

    if let Ok(jobs) = crate::cgroup::list_jobs() {
        println!("  Jobs registrados: {}", jobs.len());
    }
    println!("  Subsistemas:");
    for (name, text) in crate::cgroup::subsystem_descriptions() {
        println!("    {:8} {}", name, text);
    }
    match crate::cgroup::get_workload_params(crate::WorkloadType::Interactive) {
        Ok(params) => println!(
            "  QINTER cgroup: cpu.weight={} memory.max={} pids.max={}",
            params.cpu_weight, params.memory_max, params.pids_max
        ),
        Err(_) => println!("  QINTER cgroup: modo degradado/no disponible"),
    }
    match crate::cgroup::get_workload_params(crate::WorkloadType::Batch) {
        Ok(params) => println!(
            "  QBATCH cgroup: cpu.weight={} memory.max={} pids.max={}",
            params.cpu_weight, params.memory_max, params.pids_max
        ),
        Err(_) => println!("  QBATCH cgroup: modo degradado/no disponible"),
    }

    println!("================================================");
}

// Bound runtime owns spool operations too, including errors; never read or
// mutate local paths/metadata after a configured transport failure.
fn forward_spool_command(command: &str, spec: &str) -> bool {
    if !crate::ffi::l400_runtime_configured() {
        return false;
    }
    let source = format!("{command} {spec}");
    unsafe {
        crate::ffi::l400_command_buffer(source.as_ptr(), source.len() as u32);
    }
    true
}

// A configured runtime is authoritative: never reinterpret a durable JOB as a
// local PID, including after protocol/transport failures.
fn forward_job_command(command: &str, spec: &str) -> bool {
    if !crate::ffi::l400_runtime_configured() {
        return false;
    }
    let request = job_service_request(command, spec);
    match request {
        Ok(source) => unsafe {
            crate::ffi::l400_command_buffer(source.as_ptr(), source.len() as u32);
        },
        Err(error) => {
            crate::ffi::set_last_cpf("CPF0006");
            crate::ffi_result::store(crate::service::Response {
                version: crate::service::PROTOCOL_VERSION,
                code: "CPF0006".into(),
                message: error,
                session: None,
                tables: vec![],
            });
        }
    }
    true
}
fn job_service_request(command: &str, spec: &str) -> Result<String, String> {
    let mut fields = crate::cl::parse_fields(spec).map_err(|error| error.to_string())?;
    if command == "ENDJOB"
        && fields.remove("CONFIRM").is_none_or(|value| {
            !["*YES", "YES"]
                .iter()
                .any(|accepted| value.eq_ignore_ascii_case(accepted))
        })
    {
        return Err("ENDJOB requires CONFIRM(*YES)".into());
    }
    let mut fields: Vec<_> = fields.into_iter().collect();
    fields.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(format!(
        "{command} {}",
        fields
            .into_iter()
            .map(|(key, value)| { format!("{key}({})", crate::cl::quote_value(&value)) })
            .collect::<Vec<_>>()
            .join(" ")
    ))
}

/// WRKACTJOB — Lista jobs activos del job registry
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkactjob() {
    l400_wrkactjob_spec(std::ptr::null());
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkactjob_spec(spec: *const c_char) {
    let spec = c_str_to_string(spec);
    if forward_job_command("WRKACTJOB", &spec) {
        return;
    }
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let subsystem_filter = fields
        .get("SBS")
        .or_else(|| fields.get("SUBSYSTEM"))
        .map(|value| value.to_uppercase());
    let status_filter = fields.get("STATUS").map(|value| value.to_uppercase());
    let option = fields
        .get("OPTION")
        .map(|value| value.to_uppercase())
        .unwrap_or_else(|| "*LIST".to_string());
    let target_pid = fields
        .get("PID")
        .and_then(|value| value.parse::<u64>().ok());
    let target_job = fields.get("JOB").map(|value| value.to_uppercase());

    println!("=== WRKACTJOB - Trabajos Activos ===");
    match crate::cgroup::list_jobs() {
        Ok(jobs) if jobs.is_empty() => println!("  No hay trabajos activos."),
        Ok(jobs) => {
            let jobs = jobs
                .into_iter()
                .filter(|job| {
                    subsystem_filter
                        .as_deref()
                        .map(|filter| job.subsystem.eq_ignore_ascii_case(filter))
                        .unwrap_or(true)
                })
                .filter(|job| {
                    status_filter
                        .as_deref()
                        .map(|filter| job.status.to_string().eq_ignore_ascii_case(filter))
                        .unwrap_or(true)
                })
                .filter(|job| {
                    target_pid.map(|pid| job.pid == pid).unwrap_or(true)
                        && target_job
                            .as_deref()
                            .map(|name| job.name.eq_ignore_ascii_case(name))
                            .unwrap_or(true)
                })
                .collect::<Vec<_>>();

            if option == "*END" || option == "END" {
                match jobs.first() {
                    Some(job) => match crate::cgroup::end_job(job.pid) {
                        Ok(_) => println!("  Job {} PID={} terminado.", job.name, job.pid),
                        Err(error) => println!("  Error terminando job: {}", error),
                    },
                    None => println!("  No se encontro job para terminar."),
                }
                println!("====================================");
                return;
            }

            if option == "*DETAIL" || option == "DETAIL" || option == "5" {
                match jobs.first() {
                    Some(job) => {
                        println!("  Job . . . . . . . . . : {}", job.name);
                        println!("  User  . . . . . . . . : {}", job.user);
                        println!("  PID . . . . . . . . . : {}", job.pid);
                        println!("  Status  . . . . . . . : {}", job.status);
                        println!("  Subsystem . . . . . . : {}", job.subsystem);
                        println!("  Command . . . . . . . : {}", job.command);
                        println!(
                            "  Submitted . . . . . . : {}",
                            job.submitted_at.as_deref().unwrap_or("-")
                        );
                        println!(
                            "  Started . . . . . . . : {}",
                            job.started_at.as_deref().unwrap_or("-")
                        );
                        println!(
                            "  Ended . . . . . . . . : {}",
                            job.ended_at.as_deref().unwrap_or("-")
                        );
                        println!(
                            "  Log . . . . . . . . . : {}",
                            job.log_path
                                .as_ref()
                                .map(|path| path.display().to_string())
                                .unwrap_or_else(|| "-".to_string())
                        );
                    }
                    None => println!("  No se encontro job para mostrar."),
                }
                println!("====================================");
                return;
            }

            println!(
                "  {:20} {:10} {:8} {:8} {:10} COMMAND",
                "JOB", "ESTADO", "PID", "SBS", "USER"
            );
            println!("  {}", "-".repeat(86));
            for j in &jobs {
                println!(
                    "  {:20} {:10} {:8} {:8} {:10} {}",
                    j.name, j.status, j.pid, j.subsystem, j.user, j.command
                );
            }
            if jobs.is_empty() {
                println!("  No hay trabajos para el filtro indicado.");
            }
        }
        Err(e) => println!("  Error al listar jobs: {}", e),
    }
    println!("====================================");
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkjobq() {
    println!("=== WRKJOBQ - Job Queues ===");
    println!("  {:10} {:10} {:8} COMMAND", "JOBQ", "STATUS", "PID");
    println!("  {}", "-".repeat(72));
    match crate::cgroup::list_jobs() {
        Ok(jobs) => {
            let mut count = 0usize;
            for job in jobs.into_iter().filter(|job| {
                matches!(
                    job.status,
                    crate::cgroup::JobStatus::JobQ | crate::cgroup::JobStatus::Held
                )
            }) {
                count += 1;
                println!(
                    "  {:10} {:10} {:8} {}",
                    job.subsystem, job.status, job.pid, job.command
                );
            }
            if count == 0 {
                println!("  No hay trabajos en cola.");
            }
        }
        Err(error) => println!("  Error al listar job queues: {}", error),
    }
    println!("============================");
}

fn job_pid_from_fields(fields: &std::collections::HashMap<String, String>) -> Option<u64> {
    fields
        .get("PID")
        .and_then(|value| value.parse::<u64>().ok())
        .or_else(|| {
            let job_name = fields.get("JOB")?;
            crate::cgroup::list_jobs()
                .ok()?
                .into_iter()
                .find_map(|job| job.name.eq_ignore_ascii_case(job_name).then_some(job.pid))
        })
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkjob(spec: *const c_char) {
    if forward_job_command("WRKJOB", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    let Some(pid) = job_pid_from_fields(&fields) else {
        emit_status("CPF0006", None, "WRKJOB requiere JOB o PID");
        println!("[WRKJOB] Uso: WRKJOB JOB(MYJOB) o WRKJOB PID(123)");
        return;
    };
    match crate::cgroup::list_jobs() {
        Ok(jobs) => match jobs.into_iter().find(|job| job.pid == pid) {
            Some(job) => {
                println!("=== WRKJOB - Job Detail ===");
                println!("  Job . . . . . . . . . : {}", job.name);
                println!("  User  . . . . . . . . : {}", job.user);
                println!("  PID . . . . . . . . . : {}", job.pid);
                println!("  Status  . . . . . . . : {}", job.status);
                println!("  Subsystem . . . . . . : {}", job.subsystem);
                println!("  Command . . . . . . . : {}", job.command);
                println!(
                    "  Submitted . . . . . . : {}",
                    job.submitted_at.as_deref().unwrap_or("-")
                );
                println!(
                    "  Started . . . . . . . : {}",
                    job.started_at.as_deref().unwrap_or("-")
                );
                println!(
                    "  Ended . . . . . . . . : {}",
                    job.ended_at.as_deref().unwrap_or("-")
                );
                let log_path = job
                    .log_path
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "-".to_string());
                println!("  Log . . . . . . . . . : {}", log_path);
                if let Some(path) = job.log_path.as_ref().filter(|path| path.exists()) {
                    println!("  Log tail:");
                    if let Ok(content) = std::fs::read_to_string(path) {
                        for line in content
                            .lines()
                            .rev()
                            .take(10)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                        {
                            println!("    {}", line);
                        }
                    }
                }
                println!("===========================");
            }
            None => {
                emit_status("CPF9801", None, "WRKJOB no encontro el PID solicitado");
                println!("[WRKJOB] PID({pid}) no encontrado.");
            }
        },
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            println!("[WRKJOB] Error: {}", error);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_hldjob(spec: *const c_char) {
    if forward_job_command("HLDJOB", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    match job_pid_from_fields(&fields) {
        Some(pid) => match crate::cgroup::hold_job(pid) {
            Ok(_) => println!("[HLDJOB] PID({pid}) retenido."),
            Err(error) => println!("[HLDJOB] Error: {}", error),
        },
        None => {
            emit_status("CPF0006", None, "HLDJOB requiere JOB o PID");
            println!("[HLDJOB] Uso: HLDJOB JOB(MYJOB) o HLDJOB PID(123)");
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_rlsjob(spec: *const c_char) {
    if forward_job_command("RLSJOB", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    match job_pid_from_fields(&fields) {
        Some(pid) => match crate::cgroup::release_job(pid) {
            Ok(_) => println!("[RLSJOB] PID({pid}) liberado."),
            Err(error) => println!("[RLSJOB] Error: {}", error),
        },
        None => {
            emit_status("CPF0006", None, "RLSJOB requiere JOB o PID");
            println!("[RLSJOB] Uso: RLSJOB JOB(MYJOB) o RLSJOB PID(123)");
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_endjob(spec: *const c_char) {
    if forward_job_command("ENDJOB", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    let immediate = fields
        .get("OPTION")
        .map(|value| matches!(value.to_uppercase().as_str(), "*IMMED" | "IMMED"))
        .unwrap_or(false);
    let confirmed = fields
        .get("CONFIRM")
        .map(|value| matches!(value.to_uppercase().as_str(), "*YES" | "YES"))
        .unwrap_or(false);
    if !confirmed {
        emit_status("CPF0006", None, "ENDJOB requiere CONFIRM(*YES)");
        println!("[ENDJOB] Requiere CONFIRM(*YES).");
        return;
    }
    match job_pid_from_fields(&fields) {
        Some(pid) => match if immediate {
            crate::cgroup::kill_job(pid)
        } else {
            crate::cgroup::end_job(pid)
        } {
            Ok(_) => println!(
                "[ENDJOB] PID({pid}) {}.",
                if immediate {
                    "terminado inmediato"
                } else {
                    "terminado"
                }
            ),
            Err(error) => println!("[ENDJOB] Error: {}", error),
        },
        None => {
            emit_status("CPF0006", None, "ENDJOB requiere JOB o PID");
            println!("[ENDJOB] Uso: ENDJOB JOB(MYJOB) CONFIRM(*YES)");
        }
    }
}

/// WRKSYSVAL — Muestra valores de configuración del sistema
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrksysval() {
    println!("=== WRKSYSVAL - Valores del Sistema ===");
    let root = crate::object::resolve_l400_root();
    println!("  L400_ROOT    = {}", root.display());
    println!("  PLATFORM     = {}", std::env::consts::ARCH);
    println!("  OS           = Linux/400");
    if let Ok(hostname) = std::fs::read_to_string("/etc/hostname") {
        println!("  HOSTNAME     = {}", hostname.trim());
    }
    println!("=======================================");
}

/// DSPLOG — Muestra entradas del log del sistema
#[unsafe(no_mangle)]
pub extern "C" fn l400_dsplog() {
    println!("=== DSPLOG - Historial del Sistema (QHST) ===");
    // Intentar leer /var/log/syslog o /var/log/messages
    for candidate in ["/var/log/syslog", "/var/log/messages", "/var/log/kern.log"] {
        if let Ok(content) = std::fs::read_to_string(candidate) {
            let lines: Vec<&str> = content.lines().collect();
            let tail = lines.iter().rev().take(10).collect::<Vec<_>>();
            for line in tail.into_iter().rev() {
                println!("  {}", line);
            }
            println!("==============================================");
            return;
        }
    }
    println!("  Log del sistema no disponible.");
    println!("==============================================");
}

/// WRKSPLF — Lista spool files si existe un directorio de spool configurado.
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrksplf() {
    if forward_spool_command("WRKSPLF", "") {
        return;
    }
    println!("=== WRKSPLF - Spool Files ===");
    let root = crate::object::resolve_l400_root();
    let candidates = [
        std::env::var("L400_SPOOL_DIR").ok().map(PathBuf::from),
        Some(root.join("QUSRSYS").join("QSPL")),
        Some(root.join("spool")),
    ];
    for dir in candidates.into_iter().flatten() {
        if !dir.exists() {
            continue;
        }
        println!("  Directory: {}", dir.display());
        println!(
            "  {:20} {:>10} {:8} {:10} {:10} OUTQ",
            "FILE", "SIZE", "STATUS", "JOB", "USER"
        );
        println!("  {}", "-".repeat(78));
        let mut count = 0usize;
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if let Ok(metadata) = entry.metadata() {
                    let path = entry.path();
                    ensure_spool_metadata(&path);
                    count += 1;
                    let status =
                        crate::storage::read_string_attr(&path, crate::L400_SPOOL_STATUS_ATTR)
                            .ok()
                            .flatten()
                            .or_else(|| spool_file_status(&path))
                            .unwrap_or_else(|| "READY".to_string());
                    let job = crate::storage::read_string_attr(&path, crate::L400_SPOOL_JOB_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    let owner =
                        crate::storage::read_string_attr(&path, crate::L400_SPOOL_OWNER_ATTR)
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                    let outq = crate::storage::read_string_attr(&path, crate::L400_SPOOL_OUTQ_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    println!(
                        "  {:20} {:>10} {:8} {:10} {:10} {}",
                        entry.file_name().to_string_lossy(),
                        metadata.len(),
                        status,
                        job,
                        owner,
                        outq
                    );
                }
            }
        }
        if count == 0 {
            println!("  Sin spool files.");
        }
        println!("=============================");
        return;
    }
    println!("  Sin spool/outq runtime. Configure L400_SPOOL_DIR o cree QUSRSYS/QSPL.");
    println!("=============================");
}

/// WRKOUTQ — Lista output queues catalogadas como *OUTQ y el spool base.
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkoutq() {
    if forward_spool_command("WRKOUTQ", "") {
        return;
    }
    println!("=== WRKOUTQ - Output Queues ===");
    let root = crate::object::resolve_l400_root();
    println!(
        "  {:10} {:20} {:8} {:8} {:10} TEXT",
        "LIB", "OUTQ", "STATUS", "RETAIN", "ROUTING"
    );
    println!("  {}", "-".repeat(78));

    let mut count = 0usize;
    if let Ok(libraries) = crate::object::list_libraries(&root) {
        for library in libraries {
            let lib_path = root.join(&library);
            let Ok(objects) = crate::object::list_objects(&lib_path) else {
                continue;
            };
            for object in objects
                .into_iter()
                .filter(|object| object.objtype == "*OUTQ")
            {
                let path = lib_path.join(&object.name);
                let status =
                    crate::storage::read_string_attr(&path, crate::L400_OUTQ_DEFAULT_STATUS_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "READY".to_string());
                let retain =
                    crate::storage::read_string_attr(&path, crate::L400_OUTQ_RETENTION_DAYS_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "7".to_string());
                let routing =
                    crate::storage::read_string_attr(&path, crate::L400_OUTQ_ROUTING_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "QBATCH".to_string());
                count += 1;
                println!(
                    "  {:10} {:20} {:8} {:8} {:10} {}",
                    library,
                    object.name,
                    status,
                    retain,
                    routing,
                    object.text.unwrap_or_default()
                );
            }
        }
    }

    let spool_dir = std::env::var("L400_SPOOL_DIR")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("QUSRSYS").join("QSPL"));
    if spool_dir.exists() {
        count += 1;
        println!(
            "  {:10} {:20} {:8} {:8} {:10} {}",
            "QUSRSYS",
            "QSPL",
            "READY",
            "-",
            "DIR",
            spool_dir.display()
        );
    }

    if count == 0 {
        println!("  Sin output queues. Cree un objeto *OUTQ o configure L400_SPOOL_DIR.");
    }
    println!("===============================");
}

fn spool_dir() -> PathBuf {
    std::env::var("L400_SPOOL_DIR")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            crate::object::resolve_l400_root()
                .join("QUSRSYS")
                .join("QSPL")
        })
}

fn spool_content_field(content: &str, key: &str) -> Option<String> {
    content
        .lines()
        .rev()
        .flat_map(|line| line.split_whitespace())
        .find_map(|field| field.strip_prefix(&format!("{key}=")))
        .map(|value| value.trim().trim_matches('"').to_string())
}

fn ensure_spool_metadata(path: &Path) {
    if !path.is_file() {
        return;
    }
    let content = std::fs::read_to_string(path).unwrap_or_default();
    let status = crate::storage::read_string_attr(path, crate::L400_SPOOL_STATUS_ATTR)
        .ok()
        .flatten()
        .or_else(|| spool_content_field(&content, "status"))
        .unwrap_or_else(|| "READY".to_string())
        .trim_start_matches('*')
        .to_uppercase();
    let job = crate::storage::read_string_attr(path, crate::L400_SPOOL_JOB_ATTR)
        .ok()
        .flatten()
        .or_else(|| spool_content_field(&content, "job"))
        .unwrap_or_else(|| "QPRINT".to_string());
    let owner = crate::storage::read_string_attr(path, crate::L400_SPOOL_OWNER_ATTR)
        .ok()
        .flatten()
        .or_else(|| spool_content_field(&content, "user"))
        .unwrap_or_else(runtime_user);
    let outq = crate::storage::read_string_attr(path, crate::L400_SPOOL_OUTQ_ATTR)
        .ok()
        .flatten()
        .or_else(|| spool_content_field(&content, "outq"))
        .unwrap_or_else(|| "QUSRSYS/QPRINT".to_string());
    let created = crate::storage::read_string_attr(path, crate::L400_SPOOL_CREATED_ATTR)
        .ok()
        .flatten()
        .or_else(|| spool_content_field(&content, "created"))
        .unwrap_or_else(now_epoch_string);
    let pages = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count()
        .div_ceil(60)
        .max(1)
        .to_string();

    let _ =
        crate::object::catalog_object(path, "*SPLF", Some("SPLF"), Some("Linux/400 spool file"));
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_STATUS_ATTR, &status);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_JOB_ATTR, &job);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_OWNER_ATTR, &owner);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_OUTQ_ATTR, &outq);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_CREATED_ATTR, &created);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_PAGES_ATTR, &pages);
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_RETAINED_ATTR, "0");
    let _ = crate::storage::write_string_attr(path, crate::L400_SPOOL_FORMTYPE_ATTR, "*STD");
    if let Ok(metadata) = std::fs::metadata(path) {
        let _ = crate::storage::write_string_attr(
            path,
            crate::L400_SPOOL_SIZE_ATTR,
            &metadata.len().to_string(),
        );
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_crtoutq(spec: *const c_char) {
    if forward_spool_command("CRTOUTQ", &c_str_to_string(spec)) {
        return;
    }
    let spec = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let outq = fields
        .get("OUTQ")
        .cloned()
        .unwrap_or_else(|| "QUSRSYS/QPRINT".to_string());
    let root = crate::object::resolve_l400_root();
    let Some((library, name, _path)) =
        resolve_object_spec(&root, &outq, fields.get("LIB").map(String::as_str))
    else {
        return;
    };
    let lib_path = root.join(&library);
    let user = runtime_user();
    match crate::auth::check_authority(&lib_path, &user, crate::auth::L400Authority::Change) {
        Ok(true) => {}
        Ok(false) => {
            emit_status(
                "CPF2204",
                Some(&lib_path),
                "authority insufficient for create",
            );
            println!(
                "[CRTOUTQ] Denegado por autoridad: usuario {} no tiene *CHANGE sobre {}.",
                user,
                lib_path.display()
            );
            return;
        }
        Err(error) => {
            emit_status("CPF0001", Some(&lib_path), &error.to_string());
            println!("[CRTOUTQ] Error verificando autoridad: {}", error);
            return;
        }
    }
    let text = fields
        .get("TEXT")
        .map(String::as_str)
        .unwrap_or("Output queue");
    let retention_days = fields
        .get("RETAIN")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(7);
    let routing = fields
        .get("ROUTING")
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "QBATCH".to_string());
    let default_status = fields
        .get("STATUS")
        .map(|value| value.trim().trim_start_matches('*').to_uppercase())
        .filter(|value| matches!(value.as_str(), "READY" | "HELD" | "SAVED"))
        .unwrap_or_else(|| "READY".to_string());
    match crate::object::create_object_with_metadata(
        &lib_path,
        &name,
        "*OUTQ",
        Some("OUTQ"),
        Some(text),
    ) {
        Ok(_) => {
            let path = lib_path.join(&name);
            let _ = crate::storage::write_u32_attr(
                &path,
                crate::L400_DATA_FORMAT_VERSION_ATTR,
                crate::L400_DATA_FORMAT_VERSION,
            );
            let _ = crate::storage::write_u32_attr(
                &path,
                crate::L400_OUTQ_RETENTION_DAYS_ATTR,
                retention_days,
            );
            let _ =
                crate::storage::write_string_attr(&path, crate::L400_OUTQ_ROUTING_ATTR, &routing);
            let _ = crate::storage::write_string_attr(
                &path,
                crate::L400_OUTQ_DEFAULT_STATUS_ATTR,
                &default_status,
            );
            let _ = std::fs::create_dir_all(spool_dir());
            println!(
                "[CRTOUTQ] {}/{} creado RETAIN({}) ROUTING({}) STATUS(*{}).",
                library, name, retention_days, routing, default_status
            );
        }
        Err(error) => {
            emit_status("CPF0001", Some(&lib_path.join(&name)), &error.to_string());
            println!("[CRTOUTQ] Error: {}", error);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_dltoutq(spec: *const c_char) {
    if forward_spool_command("DLTOUTQ", &c_str_to_string(spec)) {
        return;
    }
    let spec = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let outq = fields
        .get("OUTQ")
        .cloned()
        .unwrap_or_else(|| "QUSRSYS/QPRINT".to_string());
    let confirmed = fields
        .get("CONFIRM")
        .map(|value| matches!(value.to_uppercase().as_str(), "*YES" | "YES"))
        .unwrap_or(false);
    if !confirmed {
        emit_status("CPF0006", None, "DLTOUTQ requiere CONFIRM(*YES)");
        println!("[DLTOUTQ] Requiere CONFIRM(*YES).");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let Some((_library, _name, path)) =
        resolve_object_spec(&root, &outq, fields.get("LIB").map(String::as_str))
    else {
        return;
    };

    // Check if object exists; if not, emit CPF9801 (idempotent delete scenario)
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found for delete");
        println!("[DLTOUTQ] Objeto no encontrado: {}", path.display());
        return;
    }

    let user = runtime_user();
    match crate::auth::check_authority(&path, &user, crate::auth::L400Authority::All) {
        Ok(true) => {}
        Ok(false) => {
            emit_status("CPF2204", Some(&path), "authority insufficient for delete");
            println!(
                "[DLTOUTQ] Denegado por autoridad: usuario {} no tiene *ALL sobre {}.",
                user,
                path.display()
            );
            return;
        }
        Err(error) => {
            emit_status("CPF0001", Some(&path), &error.to_string());
            println!("[DLTOUTQ] Error verificando autoridad: {}", error);
            return;
        }
    }
    match crate::object::delete_object(&path) {
        Ok(_) => println!("[DLTOUTQ] {} eliminado.", outq),
        Err(error) => {
            emit_status("CPF9801", Some(&path), &error.to_string());
            println!("[DLTOUTQ] Error: {}", error);
        }
    }
}

fn resolve_spool_file(fields: &std::collections::HashMap<String, String>) -> PathBuf {
    fields
        .get("SPLF")
        .or_else(|| fields.get("FILE"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            let name = fields
                .get("SPLF")
                .or_else(|| fields.get("FILE"))
                .cloned()
                .unwrap_or_else(|| "LAST".to_string());
            if name == "LAST" {
                first_spool_file().unwrap_or_else(|| spool_dir().join("LAST"))
            } else {
                spool_dir().join(name)
            }
        })
}

fn first_spool_file() -> Option<PathBuf> {
    std::fs::read_dir(spool_dir())
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .max_by_key(|path| path.metadata().and_then(|m| m.modified()).ok())
}

fn spool_file_status(path: &Path) -> Option<String> {
    if let Ok(Some(status)) = crate::storage::read_string_attr(path, crate::L400_SPOOL_STATUS_ATTR)
    {
        return Some(status.trim_start_matches('*').to_uppercase());
    }
    let content = std::fs::read_to_string(path).ok()?;
    content
        .lines()
        .filter_map(|line| {
            line.split_whitespace()
                .find_map(|field| field.strip_prefix("status="))
        })
        .next_back()
        .map(|status| status.trim_start_matches('*').to_uppercase())
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_dspsplf(spec: *const c_char) {
    if forward_spool_command("DSPSPLF", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    let path = resolve_spool_file(&fields);
    ensure_spool_metadata(&path);
    println!("=== DSPSPLF - {} ===", path.display());
    if path.exists() {
        println!(
            "Object type . . . . . . : {}",
            crate::zfs::get_objtype(&path).unwrap_or_else(|_| "*UNKNOWN".to_string())
        );
        for (label, attr) in [
            ("Job", crate::L400_SPOOL_JOB_ATTR),
            ("User", crate::L400_SPOOL_OWNER_ATTR),
            ("Outq", crate::L400_SPOOL_OUTQ_ATTR),
            ("Status", crate::L400_SPOOL_STATUS_ATTR),
            ("Pages", crate::L400_SPOOL_PAGES_ATTR),
            ("Created", crate::L400_SPOOL_CREATED_ATTR),
            ("Retained", crate::L400_SPOOL_RETAINED_ATTR),
            ("Form type", crate::L400_SPOOL_FORMTYPE_ATTR),
        ] {
            if let Ok(Some(value)) = crate::storage::read_string_attr(&path, attr) {
                println!("{label:12} . . . . . . : {value}");
            }
        }
        println!("--- Data ---");
    }
    match std::fs::read_to_string(&path) {
        Ok(content) => {
            for line in content.lines() {
                println!("{}", line);
            }
        }
        Err(error) => {
            emit_status("CPF9801", Some(&path), &error.to_string());
            println!("[DSPSPLF] Error: {}", error);
        }
    }
    println!("==============================");
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_dltsplf(spec: *const c_char) {
    if forward_spool_command("DLTSPLF", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    let confirmed = fields
        .get("CONFIRM")
        .map(|value| matches!(value.to_uppercase().as_str(), "*YES" | "YES"))
        .unwrap_or(false);
    if !confirmed {
        emit_status("CPF0006", None, "DLTSPLF requiere CONFIRM(*YES)");
        println!("[DLTSPLF] Requiere CONFIRM(*YES).");
        return;
    }
    let path = resolve_spool_file(&fields);
    ensure_spool_metadata(&path);
    match std::fs::remove_file(&path) {
        Ok(_) => println!("[DLTSPLF] {} eliminado.", path.display()),
        Err(error) => {
            emit_status("CPF9801", Some(&path), &error.to_string());
            println!("[DLTSPLF] Error: {}", error);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_chgsplfa(spec: *const c_char) {
    if forward_spool_command("CHGSPLFA", &c_str_to_string(spec)) {
        return;
    }
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    if fields.contains_key("OUTQ") {
        emit_status(
            "CPF0006",
            None,
            "CHGSPLFA OUTQ requires the authenticated spool service; local routing unavailable",
        );
        return;
    }
    let status = fields
        .get("STATUS")
        .or_else(|| fields.get("STATE"))
        .map(|value| value.trim().trim_start_matches('*').to_uppercase())
        .unwrap_or_else(|| "READY".to_string());
    if !matches!(status.as_str(), "READY" | "HELD" | "SAVED") {
        emit_status(
            "CPF0006",
            None,
            "CHGSPLFA STATUS requiere *READY, *HELD o *SAVED",
        );
        println!("[CHGSPLFA] STATUS no soportado: {}", status);
        return;
    }
    let path = resolve_spool_file(&fields);
    ensure_spool_metadata(&path);
    match OpenOptions::new().append(true).open(&path) {
        Ok(mut file) => {
            let _ = writeln!(file, "status={} changed_at={}", status, now_epoch_string());
            let _ = crate::storage::write_string_attr(
                &path,
                crate::L400_SPOOL_STATUS_ATTR,
                &format!("*{status}"),
            );
            clear_status();
            println!("[CHGSPLFA] {} status={}.", path.display(), status);
        }
        Err(error) => {
            emit_status("CPF9801", Some(&path), &error.to_string());
            println!("[CHGSPLFA] Error: {}", error);
        }
    }
}

/// WRKCMD — Lista comandos catalogados como *CMD.
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkcmd() {
    l400_wrkcmd_spec(std::ptr::null());
}

#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkcmd_spec(spec: *const c_char) {
    let Some(fields) = parse_command_fields(&c_str_to_string(spec)) else {
        return;
    };
    let cmd_filter = fields
        .get("CMD")
        .map(String::as_str)
        .unwrap_or("*ALL")
        .trim()
        .to_uppercase();
    let auth_filter = fields
        .get("AUTH")
        .map(String::as_str)
        .unwrap_or("*ALL")
        .trim()
        .to_uppercase();
    let status_filter = fields
        .get("STATUS")
        .map(String::as_str)
        .unwrap_or("*ALL")
        .trim()
        .to_lowercase();
    println!("=== WRKCMD - Command Objects ===");
    println!(
        "  Filters: CMD={} AUTH={} STATUS={}",
        cmd_filter, auth_filter, status_filter
    );
    let root = crate::object::resolve_l400_root();
    println!(
        "  {:10} {:20} {:10} {:5} {:14} TEXT",
        "LIB", "CMD", "AUT", "LEVEL", "STATUS"
    );
    println!("  {}", "-".repeat(82));
    let mut count = 0usize;
    if let Ok(libraries) = crate::object::list_libraries(&root) {
        for library in libraries {
            let lib_path = root.join(&library);
            let Ok(objects) = crate::object::list_objects(&lib_path) else {
                continue;
            };
            for object in objects
                .into_iter()
                .filter(|object| object.objtype == "*CMD")
            {
                let path = lib_path.join(&object.name);
                let authority = crate::storage::read_string_attr(&path, "user.l400.cmd.authority")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "*USE".to_string());
                let metadata = crate::command_metadata(&object.name);
                let level = metadata
                    .map(|metadata| metadata.linux400_level())
                    .unwrap_or("user");
                let status = metadata.map(|metadata| metadata.status()).unwrap_or("user");
                if !matches_pattern(&object.name, &cmd_filter) {
                    continue;
                }
                if auth_filter != "*ALL" && authority.to_uppercase() != auth_filter {
                    continue;
                }
                if status_filter != "*all"
                    && status_filter != status
                    && status_filter != level.to_lowercase()
                {
                    continue;
                }
                count += 1;
                println!(
                    "  {:10} {:20} {:10} {:5} {:14} {}",
                    library,
                    object.name,
                    authority,
                    level,
                    status,
                    object.text.unwrap_or_default()
                );
            }
        }
    }
    if count == 0 {
        println!("  No hay comandos catalogados.");
    }
    println!("===============================");
}

/// DSPCMD — Muestra metadata promptable de un objeto *CMD.
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspcmd(spec: *const c_char) {
    let spec = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let command = fields
        .get("CMD")
        .cloned()
        .unwrap_or_else(|| spec.trim().to_string())
        .trim()
        .to_uppercase();
    if command.is_empty() {
        println!("[DSPCMD] Uso: DSPCMD CMD(WRKOBJ)");
        return;
    }

    let root = crate::object::resolve_l400_root();
    let path = root.join("QSYS").join(&command);
    println!("=== DSPCMD - {} ===", command);
    match crate::object::describe_object(&path) {
        Ok(object) => {
            let metadata = crate::command_metadata(&command);
            println!("  Command . . . . . . . . : {}", object.name);
            println!("  Type  . . . . . . . . . : {}", object.objtype);
            println!(
                "  Metadata schema . . . . : v{}",
                crate::COMMAND_METADATA_SCHEMA_VERSION
            );
            println!(
                "  Text  . . . . . . . . . : {}",
                object.text.unwrap_or_default()
            );
            let authority = crate::storage::read_string_attr(&path, "user.l400.cmd.authority")
                .ok()
                .flatten()
                .unwrap_or_else(|| "*USE".to_string());
            println!("  Authority required . . : {}", authority);
            println!(
                "  Status  . . . . . . . . : {}",
                metadata.map(|metadata| metadata.status()).unwrap_or("user")
            );
            println!(
                "  Linux/400 level . . . . : {}",
                metadata
                    .map(|metadata| metadata.linux400_level())
                    .unwrap_or("user")
            );
            let params = crate::storage::read_string_attr(&path, "user.l400.cmd.params")
                .ok()
                .flatten()
                .unwrap_or_default();
            if params.is_empty() {
                println!("  No prompt metadata registered.");
            } else {
                println!("  Parameters:");
                println!(
                    "    {:12} {:8} {:10} {:24} DEFAULT",
                    "Name", "Type", "Use", "Values"
                );
                for param in params.split('|') {
                    let parts = param.split(':').collect::<Vec<_>>();
                    let name = parts.first().copied().unwrap_or("");
                    let type_ = parts.get(1).copied().unwrap_or("");
                    let use_ = parts.get(2).copied().unwrap_or("");
                    let values = parts.get(3).copied().unwrap_or("");
                    let default = parts.get(4).copied().unwrap_or("");
                    println!(
                        "    {:12} {:8} {:10} {:24} {}",
                        name, type_, use_, values, default
                    );
                }
            }
            if let Some(metadata) = metadata {
                let examples = metadata.examples();
                if !examples.is_empty() {
                    println!("  Examples:");
                    for example in examples {
                        println!("    {}", example);
                    }
                }
            }
        }
        Err(error) => println!("[DSPCMD] Error: {}", error),
    }
    println!("===============================");
}

/// CRTCMD — Registra un comando interno minimo como objeto *CMD.
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtcmd(spec: *const c_char) {
    let spec = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let Some(command) = fields.get("CMD") else {
        println!("[CRTCMD] Uso: CRTCMD CMD(QSYS/MYCMD) TEXT(Description)");
        return;
    };
    let root = crate::object::resolve_l400_root();
    let Some((library, name, _path)) =
        resolve_object_spec(&root, command, fields.get("LIB").map(String::as_str))
    else {
        return;
    };
    let text = fields
        .get("TEXT")
        .map(String::as_str)
        .unwrap_or("User command");
    let lib_path = root.join(&library);
    let user = runtime_user();
    match crate::auth::check_authority(&lib_path, &user, crate::auth::L400Authority::Change) {
        Ok(true) => {}
        Ok(false) => {
            emit_status(
                "CPF2204",
                Some(&lib_path),
                "authority insufficient for create",
            );
            println!(
                "[CRTCMD] Denegado por autoridad: usuario {} no tiene *CHANGE sobre {}.",
                user,
                lib_path.display()
            );
            return;
        }
        Err(error) => {
            emit_status("CPF0001", Some(&lib_path), &error.to_string());
            println!("[CRTCMD] Error verificando autoridad: {}", error);
            return;
        }
    }
    match crate::object::create_object_with_metadata(
        &lib_path,
        &name,
        "*CMD",
        Some("CMD"),
        Some(text),
    ) {
        Ok(path) => {
            let _ = crate::storage::write_string_attr(&path, "user.l400.cmd.text", text);
            let _ = crate::storage::write_string_attr(&path, "user.l400.cmd.authority", "*USE");
            println!("[CRTCMD] {}/{} creado.", library, name);
        }
        Err(error) => println!("[CRTCMD] Error: {}", error),
    }
}
/// DLTLIB - Delete Library
#[unsafe(no_mangle)]
pub extern "C" fn l400_dltlib(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB", "NAME"], &spec_str)
        .trim()
        .to_uppercase();
    if library.is_empty() {
        emit_status("CPF0006", None, "DLTLIB requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let lib_path = root.join(&library);
    if !lib_path.exists() {
        emit_status("CPF9801", None, &format!("Library {} not found", library));
        return;
    }
    // Check authorization
    let user = runtime_user();
    match crate::auth::check_authority(&lib_path, &user, crate::auth::L400Authority::All) {
        Ok(true) => match crate::object::delete_object(&lib_path) {
            Ok(_) => {
                audit_runtime("LIBRARY_DELETE", &lib_path, "DLTLIB completed");
                emit_status("CPF0000", None, &format!("Library {} deleted", library));
            }
            Err(e) => {
                emit_status("CPF0001", None, &format!("DLTLIB failed: {}", e));
            }
        },
        Ok(false) => {
            emit_status(
                "CPF2204",
                None,
                &format!("Not authorized to delete library {}", library),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// ADDLIBLE - Add Library List Entry
#[unsafe(no_mangle)]
pub extern "C" fn l400_addlible(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB"], &raw).trim().to_uppercase();
    if library.is_empty() {
        emit_status("CPF0006", None, "ADDLIBLE requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let path = root.join(&library);
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Library not found");
        return;
    }
    let liblist = update_liblist_env(&library, false);
    println!("Library list . . . . . . : {}", liblist);
    emit_status(
        "CPF0000",
        Some(&path),
        &format!("{library} added to library list"),
    );
}

/// RMVLIBLE - Remove Library List Entry
#[unsafe(no_mangle)]
pub extern "C" fn l400_rmvlible(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB"], &raw).trim().to_uppercase();
    if library.is_empty() {
        emit_status("CPF0006", None, "RMVLIBLE requires LIB parameter");
        return;
    }
    let mut libraries = crate::object::library_list_from_env();
    let before = libraries.len();
    libraries.retain(|entry| !entry.eq_ignore_ascii_case(&library));
    unsafe {
        std::env::set_var("L400_LIBLIST", libraries.join(":"));
    }
    let session_id = crate::runtime::current_session_id();
    let mut state = crate::runtime::read_session_state(&session_id)
        .unwrap_or_else(|_| crate::runtime::default_session_state(session_id));
    state.library_list = libraries.clone();
    if state.current_library.eq_ignore_ascii_case(&library) {
        state.current_library = libraries
            .first()
            .cloned()
            .unwrap_or_else(|| "QGPL".to_string());
    }
    state.last_message = Some(format!("{library} removed from library list"));
    let _ = crate::runtime::write_session_state(&state);
    println!("Library list . . . . . . : {}", libraries.join(":"));
    if libraries.len() == before {
        emit_status("CPF9801", None, &format!("{library} not in library list"));
    } else {
        emit_status(
            "CPF0000",
            None,
            &format!("{library} removed from library list"),
        );
    }
}

/// CHGLIBL - Change Library List
#[unsafe(no_mangle)]
pub extern "C" fn l400_chglibl(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let raw_list = fields
        .get("LIB")
        .map(String::as_str)
        .unwrap_or(raw.as_str())
        .trim();
    if raw_list.is_empty() {
        emit_status("CPF0006", None, "CHGLIBL requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let mut libraries = Vec::new();
    for library in raw_list.split([':', ',', ' ']) {
        let library = library
            .trim()
            .trim_matches('(')
            .trim_matches(')')
            .to_uppercase();
        if library.is_empty() || libraries.iter().any(|entry| entry == &library) {
            continue;
        }
        let path = root.join(&library);
        if !path.exists() {
            emit_status("CPF9801", Some(&path), "Library not found");
            return;
        }
        libraries.push(library);
    }
    if !libraries.iter().any(|entry| entry == "QSYS") {
        libraries.push("QSYS".to_string());
    }
    unsafe {
        std::env::set_var("L400_LIBLIST", libraries.join(":"));
    }
    let session_id = crate::runtime::current_session_id();
    let mut state = crate::runtime::read_session_state(&session_id)
        .unwrap_or_else(|_| crate::runtime::default_session_state(session_id));
    state.library_list = libraries.clone();
    if !state
        .library_list
        .iter()
        .any(|entry| entry.eq_ignore_ascii_case(&state.current_library))
    {
        state.current_library = state
            .library_list
            .first()
            .cloned()
            .unwrap_or_else(|| "QGPL".to_string());
    }
    state.last_message = Some("Library list changed".to_string());
    let _ = crate::runtime::write_session_state(&state);
    println!("Library list . . . . . . : {}", libraries.join(":"));
    emit_status("CPF0000", None, "Library list changed");
}

/// DSPLIBL - Display Library List
#[unsafe(no_mangle)]
pub extern "C" fn l400_dsplibl() {
    let session = (!std::env::var_os("L400_CURLIB").is_some()
        && !std::env::var_os("L400_LIBLIST").is_some())
    .then(|| crate::runtime::read_session_state(&crate::runtime::current_session_id()).ok())
    .flatten();
    println!("=== DSPLIBL - Display Library List ===");
    println!(
        "  Current library . . . . : {}",
        session
            .as_ref()
            .map(|state| state.current_library.clone())
            .or_else(|| std::env::var("L400_CURLIB").ok())
            .unwrap_or_else(|| "QGPL".to_string())
    );
    println!("  Library list:");
    let libraries = session
        .map(|state| state.library_list)
        .unwrap_or_else(crate::object::library_list_from_env);
    for (index, library) in libraries.iter().enumerate() {
        println!("    {:>2}. {}", index + 1, library);
    }
    clear_status();
}

/// CHGCURLIB - Change Current Library
#[unsafe(no_mangle)]
pub extern "C" fn l400_chgcurlib(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB", "CURLIB"], &spec_str)
        .trim()
        .to_uppercase();
    if library.is_empty() {
        emit_status("CPF0006", None, "CHGCURLIB requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let lib_path = root.join(&library);
    if !lib_path.exists() {
        emit_status("CPF9801", None, &format!("Library {} not found", library));
        return;
    }
    let liblist = update_liblist_env(&library, true);
    println!("Current library . . . . : {}", library);
    println!("Library list . . . . . : {}", liblist);
    emit_status(
        "CPF0000",
        Some(&lib_path),
        &format!("Current library changed to {}", library),
    );
}

/// CRTPGM - Create Program
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtpgm(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };
    let pgm = fields.get("PGM").map(|s| s.as_str()).unwrap_or("");
    if pgm.is_empty() {
        emit_status("CPF0006", None, "CRTPGM requires PGM parameter");
        return;
    }
    // Parse PGM(lib/pgm)
    let (library, name) = if let Some(pos) = pgm.find('/') {
        (&pgm[..pos], &pgm[pos + 1..])
    } else {
        ("QGPL", pgm)
    };
    let root = crate::object::resolve_l400_root();
    let lib_path = root.join(library.to_uppercase());
    if !lib_path.exists() {
        emit_status("CPF9801", None, &format!("Library {} not found", library));
        return;
    }
    let user = runtime_user();
    match crate::auth::check_authority(&lib_path, &user, crate::auth::L400Authority::Change) {
        Ok(true) => {
            emit_status(
                "CPF9898",
                None,
                &format!(
                    "CRTPGM cannot create {}/{} without a compiler-backed path",
                    library, name
                ),
            );
        }
        Ok(false) => {
            emit_status(
                "CPF2204",
                None,
                &format!("Not authorized to create in {}", library),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// CALL - Call Program
#[unsafe(no_mangle)]
pub extern "C" fn l400_call(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    if crate::ffi::l400_runtime_configured() {
        let source = format!("CALL {spec_str}");
        unsafe {
            crate::ffi::l400_command_buffer(source.as_ptr(), source.len() as u32);
        }
        return;
    }
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };
    let pgm = fields.get("PGM").map(|s| s.as_str()).unwrap_or("");
    if pgm.is_empty() {
        emit_status("CPF0006", None, "CALL requires PGM parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let pgm_path = match crate::object::resolve_typed_object_path(
        &root,
        pgm,
        fields.get("LIB").map(String::as_str),
        "*PGM",
    ) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    let library = pgm_path
        .parent()
        .and_then(|path| path.file_name())
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "QGPL".to_string());
    let name = pgm_path
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| pgm.to_string());
    if !pgm_path.exists() {
        emit_status(
            "CPF9801",
            None,
            &format!("Program {}/{} not found", library, name),
        );
        return;
    }
    match crate::auth::check_authority(&pgm_path, &runtime_user(), crate::auth::L400Authority::Use)
    {
        Ok(false) => {
            emit_status(
                "CPF2204",
                Some(&pgm_path),
                &format!("Not authorized to call {}/{}", library, name),
            );
        }
        Err(error) => {
            emit_status(
                "CPF0001",
                Some(&pgm_path),
                &format!("Authorization check failed: {}", error),
            );
        }
        Ok(true) => match Command::new(&pgm_path).status() {
            Ok(status) if status.success() => {
                clear_status();
                println!("[CALL] Program {}/{} completed.", library, name);
            }
            Ok(status) => emit_status(
                "CPF0001",
                Some(&pgm_path),
                &format!("Program ended with status {}", status),
            ),
            Err(error) => emit_status(
                "CPF9898",
                Some(&pgm_path),
                &format!("Program exists but is not executable: {}", error),
            ),
        },
    }
}

/// STRPDM - Start PDM (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_strpdm() {
    emit_status(
        "CPF9898",
        None,
        "STRPDM backend unavailable / not implemented",
    );
}

/// WRKMBRPDM - Work with Members (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkmbrpdm(spec: *const c_char) {
    let _ = c_str_to_string(spec);
    emit_status(
        "CPF9898",
        None,
        "WRKMBRPDM backend unavailable / not implemented",
    );
}

/// DLTMBR - Delete Member (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_dltmbr(spec: *const c_char) {
    let _ = c_str_to_string(spec);
    emit_status(
        "CPF9898",
        None,
        "DLTMBR backend unavailable / not implemented",
    );
}

/// CPYMBR - Copy Member (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_cpymbr(spec: *const c_char) {
    let _ = c_str_to_string(spec);
    emit_status(
        "CPF9898",
        None,
        "CPYMBR backend unavailable / not implemented",
    );
}

/// CHGMBRD - Change Member Description (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_chgmbrd(spec: *const c_char) {
    let _ = c_str_to_string(spec);
    emit_status(
        "CPF9898",
        None,
        "CHGMBRD backend unavailable / not implemented",
    );
}

/// CRTPF - Create Physical File
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtpf(spec: *const c_char) {
    match crate::data_commands::execute("CRTPF", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// CRTLF - Create Logical File
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtlf(spec: *const c_char) {
    match crate::data_commands::execute("CRTLF", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// DSPPFM - Display Physical File Member
#[unsafe(no_mangle)]
pub extern "C" fn l400_dsppfm(spec: *const c_char) {
    match crate::data_commands::execute("DSPPFM", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// CLRPFM - Clear Physical File Member
#[unsafe(no_mangle)]
pub extern "C" fn l400_clrpfm(spec: *const c_char) {
    match crate::data_commands::execute("CLRPFM", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

// ============================================================================
// Additional member and queue command adapters
// ============================================================================

/// ADDPFM - Add Physical File Member
#[unsafe(no_mangle)]
pub extern "C" fn l400_addpfm(spec: *const c_char) {
    match crate::data_commands::execute("ADDPFM", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// WRTPFM - Write to Physical File Member
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrtpfm(spec: *const c_char) {
    match crate::data_commands::execute("WRTPFM", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// CRTDTAQ - Create Data Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtdtaq(spec: *const c_char) {
    match crate::data_commands::execute("CRTDTAQ", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// SNDDTAQ - Send Data Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_snddtaq_cmd(spec: *const c_char) {
    match crate::data_commands::execute("SNDDTAQ", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// RCVDTAQ - Receive Data Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_rcvdtaq(spec: *const c_char) {
    match crate::data_commands::execute("RCVDTAQ", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// DSPDTAQ - Display Data Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspdtaq(spec: *const c_char) {
    match crate::data_commands::execute("DSPDTAQ", &c_str_to_string(spec)) {
        Ok(message) => emit_status("CPF0000", None, &message),
        Err(error) => emit_status(error.code, None, &error.detail),
    }
}

/// RNMOBJ - Rename Object
#[unsafe(no_mangle)]
pub extern "C" fn l400_rnmobj(arg1: *const c_char, arg2: *const c_char) {
    let current = c_str_to_string(arg1);
    let new_name = c_str_to_string(arg2).trim().to_uppercase();
    if current.trim().is_empty() || new_name.is_empty() {
        emit_status("CPF0006", None, "RNMOBJ requires OBJ and NEWNAME");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let src = match crate::object::resolve_object_path(&root, &current, None) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    if !src.exists() {
        emit_status("CPF9801", Some(&src), "Object not found");
        return;
    }
    if let Err(error) = crate::object::validate_object_name(&new_name) {
        emit_status("CPF0006", None, &error.to_string());
        return;
    }
    let dst = src.with_file_name(new_name);
    let user = runtime_user();
    match crate::auth::check_authority(&src, &user, crate::auth::L400Authority::All) {
        Ok(true) => match std::fs::rename(&src, &dst) {
            Ok(()) => {
                let _ = crate::storage::write_string_attr(
                    &dst,
                    crate::object::L400_CHANGED_ATTR,
                    &now_epoch_string(),
                );
                audit_runtime("OBJECT_RENAME", &dst, &format!("source={}", src.display()));
                emit_status("CPF0000", Some(&dst), "Object renamed");
            }
            Err(error) => emit_status("CPF0001", Some(&src), &error.to_string()),
        },
        Ok(false) => emit_status("CPF2204", Some(&src), "authority insufficient for rename"),
        Err(error) => emit_status("CPF0001", Some(&src), &error.to_string()),
    }
}

/// SIGNOFF - Sign Off (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_signoff() {
    emit_status(
        "CPF9898",
        None,
        "SIGNOFF backend unavailable / not implemented",
    );
}
/// GO - Go to Menu (corrected - one string argument)
#[unsafe(no_mangle)]
pub extern "C" fn l400_go(target: *const c_char) {
    let _ = c_str_to_string(target);
    emit_status("CPF9898", None, "GO backend unavailable / not implemented");
}

// ============================================================================

// ============================================================================
// Phase 5: User Profile Commands
// ============================================================================

/// CRTUSRPRF - Create User Profile
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtusrprf(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let usrprf_name = fields.get("USRPRF").map(|s| s.as_str()).unwrap_or("");
    let text = fields.get("TEXT").map(|s| s.as_str()).unwrap_or("");

    if usrprf_name.is_empty() {
        emit_status("CPF0001", None, "USRPRF parameter required");
        return;
    }

    // Check authorization
    let path = crate::usrprf::get_usrprf_path(usrprf_name);
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&path, &current_user, "CRTUSRPRF") {
        Ok(true) => match crate::usrprf::create_user_profile(usrprf_name, Some(text)) {
            Ok(_) => {
                emit_status(
                    "CPF0000",
                    None,
                    &format!("User profile {} created", usrprf_name),
                );
            }
            Err(e) => {
                emit_status("CPF0001", None, &format!("Create failed: {}", e));
            }
        },
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to create user profile {}", usrprf_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// CHGUSRPRF - Change User Profile
#[unsafe(no_mangle)]
pub extern "C" fn l400_chgusrprf(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let usrprf_name = fields.get("USRPRF").map(|s| s.as_str()).unwrap_or("");
    let text = fields.get("TEXT").map(|s| s.as_str());
    let status = fields.get("STATUS").map(|s| s.as_str());
    let password = fields.get("PASSWORD").map(|s| s.as_str());
    let home_library = fields.get("HOMELIB").map(|s| s.as_str());
    let current_library = fields.get("CURRLIB").map(|s| s.as_str());
    let group_profiles = fields.get("GRPPRF").map(|s| s.as_str());

    if usrprf_name.is_empty() {
        emit_status("CPF0001", None, "USRPRF parameter required");
        return;
    }

    // Check authorization
    let path = crate::usrprf::get_usrprf_path(usrprf_name);
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&path, &current_user, "CHGUSRPRF") {
        Ok(true) => {
            match crate::usrprf::change_user_profile(
                usrprf_name,
                text,
                status,
                password,
                home_library,
                current_library,
                group_profiles,
            ) {
                Ok(_) => {
                    emit_status(
                        "CPF0000",
                        None,
                        &format!("User profile {} changed", usrprf_name),
                    );
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Change failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to change user profile {}", usrprf_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// DLTUSRPRF - Delete User Profile
#[unsafe(no_mangle)]
pub extern "C" fn l400_dltusrprf(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let usrprf_name = fields.get("USRPRF").map(|s| s.as_str()).unwrap_or("");

    if usrprf_name.is_empty() {
        emit_status("CPF0001", None, "USRPRF parameter required");
        return;
    }

    // Check authorization
    let path = crate::usrprf::get_usrprf_path(usrprf_name);
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&path, &current_user, "DLTUSRPRF") {
        Ok(true) => {
            // Check if we should keep the system user
            let keep_system = fields.get("OWNSOBJ").map(|s| s == "*KEEP").unwrap_or(false);

            match crate::usrprf::delete_user_profile(usrprf_name, keep_system) {
                Ok(_) => {
                    emit_status(
                        "CPF0000",
                        None,
                        &format!("User profile {} deleted", usrprf_name),
                    );
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Delete failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to delete user profile {}", usrprf_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// DSPUSRPRF - Display User Profile
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspusrprf(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let usrprf_name = fields.get("USRPRF").map(|s| s.as_str()).unwrap_or("");

    if usrprf_name.is_empty() {
        emit_status("CPF0001", None, "USRPRF parameter required");
        return;
    }

    // Check authorization
    let path = crate::usrprf::get_usrprf_path(usrprf_name);
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&path, &current_user, "DSPUSRPRF") {
        Ok(true) => match crate::usrprf::display_user_profile(usrprf_name) {
            Ok(info) => {
                let mut output = String::new();
                output.push_str(&format!("User profile . . . . . . . . . : {}\n", info.name));
                output.push_str(&format!(
                    "Description . . . . . . . . . : {}\n",
                    info.description
                ));
                output.push_str(&format!("Status . . . . . . . . . . . : {}\n", info.status));
                output.push_str(&format!("User ID  . . . . . . . . . . : {}\n", info.uid));
                output.push_str(&format!("Owner . . . . . . . . . . . : {}\n", info.owner));
                output.push_str(&format!(
                    "Creation date . . . . . . . . : {}\n",
                    info.creation_date
                ));

                if let Some(ref lib) = info.home_library {
                    output.push_str(&format!("Home library  . . . . . . . : {}\n", lib));
                }
                if let Some(ref lib) = info.current_library {
                    output.push_str(&format!("Current library . . . . . . : {}\n", lib));
                }
                if !info.group_profiles.is_empty() {
                    output.push_str(&format!(
                        "Group profiles . . . . . . .: {}\n",
                        info.group_profiles.join(", ")
                    ));
                }

                emit_status("CPF0000", None, &output);
            }
            Err(e) => {
                emit_status("CPF0001", None, &format!("Display failed: {}", e));
            }
        },
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to display user profile {}", usrprf_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// USRPRF_CHANGE - Change own user profile (wrapper for CHGUSRPRF)
#[unsafe(no_mangle)]
pub extern "C" fn l400_usrprf_change(spec: *const c_char) {
    l400_chgusrprf(spec);
}

/// CRTCLPGM - Create CL Program (wrapper for l400_crtpgm with 3 args)
/// This function is called by compiled CL programs
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtclpgm(pgm: *const c_char, srcfile: *const c_char, srcmbr: *const c_char) {
    // Combine the three arguments into a single spec string for l400_crtpgm
    let pgm_str = c_str_to_string(pgm);
    let srcfile_str = c_str_to_string(srcfile);
    let srcmbr_str = c_str_to_string(srcmbr);

    let spec = format!(
        "PGM({}) SRCFILE({}) SRCMBR({})",
        pgm_str, srcfile_str, srcmbr_str
    );
    l400_crtpgm(spec.as_ptr() as *const c_char);
}

/// STRSEU - Start SEU (2 args: file, member)
#[unsafe(no_mangle)]
pub extern "C" fn l400_strseu(arg1: *const c_char, arg2: *const c_char) {
    let _ = c_str_to_string(arg1);
    let _ = c_str_to_string(arg2);
    emit_status(
        "CPF9898",
        None,
        "STRSEU backend unavailable / not implemented",
    );
}

/// STRSQL - Start SQL (no arguments)
#[unsafe(no_mangle)]
pub extern "C" fn l400_strsql() {
    println!("=== STRSQL - Start SQL ===");
    println!("SQL started (stub)");
}

// ============================================================================
// Phase 6: Job Queue Commands (CRTJOBQ, DLTJOBQ, HLDJOBQ, RLSJOBQ)
// ============================================================================

/// CRTJOBQ - Create Job Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtjobq(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    if forward_spool_command("CRTJOBQ", &spec_str) {
        return;
    }
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let jobq_name = fields.get("JOBQ").map(|s| s.as_str()).unwrap_or("");
    let text = fields
        .get("TEXT")
        .map(|s| s.as_str())
        .unwrap_or("Job Queue");
    let subsystem = fields.get("SBS").map(|s| s.as_str()).unwrap_or("QBATCH");
    let max_active = fields.get("MAXACT").map(|s| s.as_str()).unwrap_or("1");
    let priority = fields.get("PRIORITY").map(|s| s.as_str()).unwrap_or("5");

    if crate::object::validate_object_name(jobq_name).is_err() {
        emit_status("CPF0001", None, "JOBQ parameter required");
        return;
    }

    // Check authorization on parent directory (QSYS), not on object path
    let qsys_path = crate::object::resolve_l400_root().join("QSYS");
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&qsys_path, &current_user, "CRTJOBQ") {
        Ok(true) => {
            match crate::object::create_object_with_metadata(
                &crate::object::resolve_l400_root().join("QSYS"),
                jobq_name,
                "*JOBQ",
                Some("JOBQ"),
                Some(text),
            ) {
                Ok(_) => {
                    // Set job queue attributes
                    let jobq_path = crate::object::resolve_l400_root()
                        .join("QSYS")
                        .join(jobq_name.to_uppercase());

                    crate::storage::write_string_attr(
                        &jobq_path,
                        crate::storage::L400_JOBQ_STATUS_ATTR,
                        "*ACTIVE",
                    )
                    .ok();
                    crate::storage::write_string_attr(
                        &jobq_path,
                        crate::storage::L400_JOBQ_SUBSYSTEM_ATTR,
                        subsystem,
                    )
                    .ok();
                    crate::storage::write_string_attr(
                        &jobq_path,
                        crate::storage::L400_JOBQ_MAX_ACTIVE_ATTR,
                        max_active,
                    )
                    .ok();
                    crate::storage::write_string_attr(
                        &jobq_path,
                        crate::storage::L400_JOBQ_PRIORITY_ATTR,
                        priority,
                    )
                    .ok();

                    // Log creation
                    crate::audit::audit_event(
                        "JOBQ_CREATE",
                        &current_user,
                        &jobq_path,
                        &format!("Job queue {} created", jobq_name),
                    )
                    .ok();

                    emit_status("CPF0000", None, &format!("Job queue {} created", jobq_name));
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Create failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to create job queue {}", jobq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// DLTJOBQ - Delete Job Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_dltjobq(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    if forward_spool_command("DLTJOBQ", &spec_str) {
        return;
    }
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let jobq_name = fields.get("JOBQ").map(|s| s.as_str()).unwrap_or("");

    if crate::object::validate_object_name(jobq_name).is_err() {
        emit_status("CPF0001", None, "JOBQ parameter required");
        return;
    }

    let jobq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(jobq_name.to_uppercase());

    if !jobq_path.exists() {
        emit_status(
            "CPF0001",
            None,
            &format!("Job queue {} not found", jobq_name),
        );
        return;
    }

    // Check authorization
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&jobq_path, &current_user, "DLTJOBQ") {
        Ok(true) => {
            // Check if there are active jobs in this queue
            let jobs = crate::cgroup::list_jobs_at(&jobq_path).unwrap_or_default();
            let active_jobs: Vec<_> = jobs
                .iter()
                .filter(|j| {
                    matches!(
                        j.status,
                        crate::cgroup::JobStatus::JobQ
                            | crate::cgroup::JobStatus::Active
                            | crate::cgroup::JobStatus::Held
                    )
                })
                .collect();

            if !active_jobs.is_empty() {
                emit_status(
                    "CPF0001",
                    None,
                    &format!(
                        "Job queue {} has {} active/held jobs",
                        jobq_name,
                        active_jobs.len()
                    ),
                );
                return;
            }

            // Delete the job queue object
            match std::fs::remove_file(&jobq_path) {
                Ok(_) => {
                    // Log deletion
                    crate::audit::audit_event(
                        "JOBQ_DELETE",
                        &current_user,
                        &jobq_path,
                        &format!("Job queue {} deleted", jobq_name),
                    )
                    .ok();

                    emit_status("CPF0000", None, &format!("Job queue {} deleted", jobq_name));
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Delete failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to delete job queue {}", jobq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// HLDJOBQ - Hold Job Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_hldjobq(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let jobq_name = fields.get("JOBQ").map(|s| s.as_str()).unwrap_or("");

    if crate::object::validate_object_name(jobq_name).is_err() {
        emit_status("CPF0001", None, "JOBQ parameter required");
        return;
    }

    let jobq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(jobq_name.to_uppercase());

    if !jobq_path.exists() {
        emit_status(
            "CPF0001",
            None,
            &format!("Job queue {} not found", jobq_name),
        );
        return;
    }

    // Check authorization
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&jobq_path, &current_user, "HLDJOBQ") {
        Ok(true) => {
            // Set status to *HLD
            match crate::storage::write_string_attr(
                &jobq_path,
                crate::storage::L400_JOBQ_STATUS_ATTR,
                "*HLD",
            ) {
                Ok(_) => {
                    // Hold all jobs in this queue
                    if let Ok(jobs) = crate::cgroup::list_jobs_at(&jobq_path) {
                        for job in jobs {
                            if matches!(
                                job.status,
                                crate::cgroup::JobStatus::JobQ | crate::cgroup::JobStatus::Active
                            ) {
                                let _ = crate::cgroup::hold_job(job.pid);
                            }
                        }
                    }

                    // Log hold
                    crate::audit::audit_event(
                        "JOBQ_HOLD",
                        &current_user,
                        &jobq_path,
                        &format!("Job queue {} held", jobq_name),
                    )
                    .ok();

                    emit_status("CPF0000", None, &format!("Job queue {} held", jobq_name));
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Hold failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to hold job queue {}", jobq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// RLSJOBQ - Release Job Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_rlsjobq(spec: *const c_char) {
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let jobq_name = fields.get("JOBQ").map(|s| s.as_str()).unwrap_or("");

    if crate::object::validate_object_name(jobq_name).is_err() {
        emit_status("CPF0001", None, "JOBQ parameter required");
        return;
    }

    let jobq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(jobq_name.to_uppercase());

    if !jobq_path.exists() {
        emit_status(
            "CPF0001",
            None,
            &format!("Job queue {} not found", jobq_name),
        );
        return;
    }

    // Check authorization
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&jobq_path, &current_user, "RLSJOBQ") {
        Ok(true) => {
            // Set status to *ACTIVE
            match crate::storage::write_string_attr(
                &jobq_path,
                crate::storage::L400_JOBQ_STATUS_ATTR,
                "*ACTIVE",
            ) {
                Ok(_) => {
                    // Release all held jobs in this queue
                    if let Ok(jobs) = crate::cgroup::list_jobs_at(&jobq_path) {
                        for job in jobs {
                            if matches!(job.status, crate::cgroup::JobStatus::Held) {
                                let _ = crate::cgroup::release_job(job.pid);
                            }
                        }
                    }

                    // Log release
                    crate::audit::audit_event(
                        "JOBQ_RELEASE",
                        &current_user,
                        &jobq_path,
                        &format!("Job queue {} released", jobq_name),
                    )
                    .ok();

                    emit_status(
                        "CPF0000",
                        None,
                        &format!("Job queue {} released", jobq_name),
                    );
                }
                Err(e) => {
                    emit_status("CPF0001", None, &format!("Release failed: {}", e));
                }
            }
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to release job queue {}", jobq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// DSPOUTQ - Display Output Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspoutq(spec: *const c_char) {
    if forward_spool_command("DSPOUTQ", &c_str_to_string(spec)) {
        return;
    }
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let outq_name = fields.get("OUTQ").map(|s| s.as_str()).unwrap_or("QPRINT");

    println!("=== DSPOUTQ - Display Output Queue {} ===", outq_name);

    let outq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(format!("{}.OUTQ", outq_name.to_uppercase()));

    if !outq_path.exists() {
        println!("Output queue {} not found.", outq_name);
        println!("=============================");
        return;
    }

    // Read output queue attributes
    let retention =
        crate::storage::read_u32_attr(&outq_path, crate::storage::L400_OUTQ_RETENTION_DAYS_ATTR)
            .ok()
            .flatten()
            .unwrap_or(7);

    let routing =
        crate::storage::read_string_attr(&outq_path, crate::storage::L400_OUTQ_ROUTING_ATTR)
            .ok()
            .flatten()
            .unwrap_or_else(|| "QBATCH".to_string());

    let default_status =
        crate::storage::read_string_attr(&outq_path, crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR)
            .ok()
            .flatten()
            .unwrap_or_else(|| "*READY".to_string());

    println!("  Queue: {}", outq_name);
    println!("  Retention: {} days", retention);
    println!("  Routing: {}", routing);
    println!("  Default Status: {}", default_status);
    println!();
    println!("  Files in queue:");

    let spool_dir = spool_dir();
    if let Ok(entries) = std::fs::read_dir(&spool_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("splf") {
                let outq =
                    crate::storage::read_string_attr(&path, crate::storage::L400_SPOOL_OUTQ_ATTR)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "Unknown".to_string());

                if outq.to_uppercase() == outq_name.to_uppercase() {
                    let name = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Unknown");

                    let status = crate::storage::read_string_attr(
                        &path,
                        crate::storage::L400_SPOOL_STATUS_ATTR,
                    )
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "*READY".to_string());

                    println!("    {} - Status: {}", name, status);
                }
            }
        }
    }

    println!("=============================");
}

/// HLDQUTQ - Hold Output Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_hldoutq(spec: *const c_char) {
    if forward_spool_command("HLDOUTQ", &c_str_to_string(spec)) {
        return;
    }
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let outq_name = fields.get("OUTQ").map(|s| s.as_str()).unwrap_or("");

    if outq_name.is_empty() {
        emit_status("CPF0001", None, "OUTQ parameter required");
        return;
    }

    let outq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(format!("{}.OUTQ", outq_name.to_uppercase()));

    if !outq_path.exists() {
        emit_status(
            "CPF0001",
            None,
            &format!("Output queue {} not found", outq_name),
        );
        return;
    }

    // Check authorization
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&outq_path, &current_user, "HLDOUTQ") {
        Ok(true) => {
            // Set status to *HLD
            if let Err(e) = crate::storage::write_string_attr(
                &outq_path,
                crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR,
                "*HLD",
            ) {
                emit_status("CPF0001", None, &format!("Hold failed: {}", e));
                return;
            }

            // Hold all spool files in this queue
            let spool_dir = spool_dir();
            if let Ok(entries) = std::fs::read_dir(&spool_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("splf") {
                        let outq = crate::storage::read_string_attr(
                            &path,
                            crate::storage::L400_SPOOL_OUTQ_ATTR,
                        )
                        .ok()
                        .flatten()
                        .unwrap_or_default();

                        if outq.to_uppercase() == outq_name.to_uppercase() {
                            let _ = crate::storage::write_string_attr(
                                &path,
                                crate::storage::L400_SPOOL_STATUS_ATTR,
                                "*HELD",
                            );
                        }
                    }
                }
            }

            crate::audit::audit_event(
                "OUTQ_HOLD",
                &current_user,
                &outq_path,
                &format!("Output queue {} held", outq_name),
            )
            .ok();

            emit_status("CPF0000", None, &format!("Output queue {} held", outq_name));
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to hold output queue {}", outq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

/// RLSOUTQ - Release Output Queue
#[unsafe(no_mangle)]
pub extern "C" fn l400_rlsoutq(spec: *const c_char) {
    if forward_spool_command("RLSOUTQ", &c_str_to_string(spec)) {
        return;
    }
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let outq_name = fields.get("OUTQ").map(|s| s.as_str()).unwrap_or("");

    if outq_name.is_empty() {
        emit_status("CPF0001", None, "OUTQ parameter required");
        return;
    }

    let outq_path = crate::object::resolve_l400_root()
        .join("QSYS")
        .join(format!("{}.OUTQ", outq_name.to_uppercase()));

    if !outq_path.exists() {
        emit_status(
            "CPF0001",
            None,
            &format!("Output queue {} not found", outq_name),
        );
        return;
    }

    // Check authorization
    let current_user = crate::audit::current_l400_user();
    match crate::auth::check_command_authority(&outq_path, &current_user, "RLSOUTQ") {
        Ok(true) => {
            // Set status to *READY
            if let Err(e) = crate::storage::write_string_attr(
                &outq_path,
                crate::storage::L400_OUTQ_DEFAULT_STATUS_ATTR,
                "*READY",
            ) {
                emit_status("CPF0001", None, &format!("Release failed: {}", e));
                return;
            }

            // Release all spool files in this queue
            let spool_dir = spool_dir();
            if let Ok(entries) = std::fs::read_dir(&spool_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("splf") {
                        let outq = crate::storage::read_string_attr(
                            &path,
                            crate::storage::L400_SPOOL_OUTQ_ATTR,
                        )
                        .ok()
                        .flatten()
                        .unwrap_or_default();

                        if outq.to_uppercase() == outq_name.to_uppercase() {
                            let _ = crate::storage::write_string_attr(
                                &path,
                                crate::storage::L400_SPOOL_STATUS_ATTR,
                                "*READY",
                            );
                        }
                    }
                }
            }

            crate::audit::audit_event(
                "OUTQ_RELEASE",
                &current_user,
                &outq_path,
                &format!("Output queue {} released", outq_name),
            )
            .ok();

            emit_status(
                "CPF0000",
                None,
                &format!("Output queue {} released", outq_name),
            );
        }
        Ok(false) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Not authorized to release output queue {}", outq_name),
            );
        }
        Err(e) => {
            emit_status(
                "CPF0001",
                None,
                &format!("Authorization check failed: {}", e),
            );
        }
    }
}

// ============================================================================
// Phase 7: Additional Spool Commands (HLDSPOOL, RLSSPOOL)
// ============================================================================

/// HLDSPOOL - Hold Spool File
#[unsafe(no_mangle)]
pub extern "C" fn l400_hldspool(spec: *const c_char) {
    if forward_spool_command("HLDSPOOL", &c_str_to_string(spec)) {
        return;
    }
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let spool_file = fields.get("SPLF").map(|s| s.as_str()).unwrap_or("");
    let job = fields.get("JOB").map(|s| s.as_str()).unwrap_or("");

    if spool_file.is_empty() && job.is_empty() {
        emit_status("CPF0001", None, "SPLF or JOB parameter required");
        return;
    }

    // Find spool file(s)
    let spool_dir = spool_dir();
    if !spool_dir.exists() {
        emit_status("CPF0001", None, "Spool directory not found");
        return;
    }

    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(&spool_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && (name.contains(spool_file) || name.contains(job))
            {
                // Set status to *HELD
                if let Err(e) = crate::storage::write_string_attr(
                    &path,
                    crate::storage::L400_SPOOL_STATUS_ATTR,
                    "*HELD",
                ) {
                    emit_status("CPF0001", None, &format!("Hold failed: {}", e));
                    return;
                }
                found = true;
            }
        }
    }

    if found {
        crate::audit::audit_event(
            "SPOOL_HOLD",
            &crate::audit::current_l400_user(),
            &spool_dir,
            &format!("Spool file held: {}", spool_file),
        )
        .ok();
        emit_status("CPF0000", None, &format!("Spool file {} held", spool_file));
    } else {
        emit_status(
            "CPF0001",
            None,
            &format!("Spool file {} not found", spool_file),
        );
    }
}

/// RLSSPOOL - Release Spool File
#[unsafe(no_mangle)]
pub extern "C" fn l400_rlsspool(spec: *const c_char) {
    if forward_spool_command("RLSSPOOL", &c_str_to_string(spec)) {
        return;
    }
    let spec_str = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec_str) else {
        return;
    };

    let spool_file = fields.get("SPLF").map(|s| s.as_str()).unwrap_or("");
    let job = fields.get("JOB").map(|s| s.as_str()).unwrap_or("");

    if spool_file.is_empty() && job.is_empty() {
        emit_status("CPF0001", None, "SPLF or JOB parameter required");
        return;
    }

    // Find spool file(s)
    let spool_dir = spool_dir();
    if !spool_dir.exists() {
        emit_status("CPF0001", None, "Spool directory not found");
        return;
    }

    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(&spool_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && (name.contains(spool_file) || name.contains(job))
            {
                // Set status to *READY
                if let Err(e) = crate::storage::write_string_attr(
                    &path,
                    crate::storage::L400_SPOOL_STATUS_ATTR,
                    "*READY",
                ) {
                    emit_status("CPF0001", None, &format!("Release failed: {}", e));
                    return;
                }
                found = true;
            }
        }
    }

    if found {
        crate::audit::audit_event(
            "SPOOL_RELEASE",
            &crate::audit::current_l400_user(),
            &spool_dir,
            &format!("Spool file released: {}", spool_file),
        )
        .ok();
        emit_status(
            "CPF0000",
            None,
            &format!("Spool file {} released", spool_file),
        );
    } else {
        emit_status(
            "CPF0001",
            None,
            &format!("Spool file {} not found", spool_file),
        );
    }
}

/// WRKUSRPRF - Work with User Profiles (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkusrprf(_spec: *const c_char) {
    emit_status(
        "CPF9898",
        None,
        "WRKUSRPRF backend unavailable / not implemented",
    );
}

/// PWRDWNSYS - Power Down System (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_pwrdwnsys(_spec: *const c_char) {
    emit_status(
        "CPF9898",
        None,
        "PWRDWNSYS backend unavailable / not implemented",
    );
}

/// WRKOBJ - Work with Objects
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrkobj(spec: *const c_char) {
    let spec = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&spec) else {
        return;
    };
    let root = crate::object::resolve_l400_root();
    let obj_filter = fields
        .get("OBJ")
        .or_else(|| fields.get("FILTER"))
        .map(String::as_str)
        .unwrap_or("*ALL")
        .trim()
        .to_uppercase();
    let lib_filter = fields.get("LIB").map(String::as_str).unwrap_or_else(|| {
        if obj_filter.contains('/') {
            "*ALL"
        } else {
            "*LIBL"
        }
    });
    let objtype = fields
        .get("OBJTYPE")
        .map(|value| value.trim().to_uppercase())
        .unwrap_or_else(|| "*ALL".to_string());

    println!("=== WRKOBJ - Work with Objects ===");
    println!(
        "  Filters: LIB={} OBJ={} OBJTYPE={}",
        lib_filter, obj_filter, objtype
    );
    println!(
        "  {:10} {:20} {:8} {:10} TEXT",
        "LIB", "OBJ", "TYPE", "ATTR"
    );
    println!("  {}", "-".repeat(76));

    let mut count = 0usize;
    let libraries = if let Some((library, object)) = obj_filter.split_once('/') {
        vec![(library.to_uppercase(), object.to_uppercase())]
    } else {
        match crate::object::resolve_library_names(&root, lib_filter) {
            Ok(libraries) => libraries
                .into_iter()
                .map(|library| (library, obj_filter.clone()))
                .collect(),
            Err(error) => {
                emit_status("CPF0001", Some(&root), &error.to_string());
                return;
            }
        }
    };

    for (library, pattern) in libraries {
        let lib_path = root.join(&library);
        let Ok(objects) = crate::object::list_objects(&lib_path) else {
            continue;
        };
        for object in objects {
            if !matches_pattern(&object.name, &pattern) {
                continue;
            }
            if objtype != "*ALL" && object.objtype != objtype {
                continue;
            }
            count += 1;
            println!(
                "  {:10} {:20} {:8} {:10} {}",
                object.library.unwrap_or(library.clone()),
                object.name,
                object.objtype,
                object.attribute.unwrap_or_default(),
                object.text.unwrap_or_default()
            );
        }
    }

    if count == 0 {
        println!("  No objects found.");
    }
    clear_status();
}

/// DLTOBJ - Delete Object
#[unsafe(no_mangle)]
pub extern "C" fn l400_dltobj(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    if !confirmed_yes(fields.get("CONFIRM")) {
        emit_status("CPF0006", None, "DLTOBJ requiere CONFIRM(*YES)");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let path = match object_path_from_fields(&root, &fields, &raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found");
        return;
    }
    if !objtype_matches(&path, fields.get("OBJTYPE")) {
        emit_status("CPF9801", Some(&path), "Object type does not match OBJTYPE");
        return;
    }
    let user = runtime_user();
    match crate::auth::check_authority(&path, &user, crate::auth::L400Authority::All) {
        Ok(true) => match crate::object::delete_object(&path) {
            Ok(()) => {
                audit_runtime("OBJECT_DELETE", &path, "DLTOBJ completed");
                emit_status("CPF0000", Some(&path), "Object deleted");
            }
            Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
        },
        Ok(false) => emit_status("CPF2204", Some(&path), "authority insufficient for delete"),
        Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
    }
}

/// CPYOBJ - Copy Object
#[unsafe(no_mangle)]
pub extern "C" fn l400_cpyobj(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    if fields.get("DATA").is_some_and(|value| {
        !["*YES", "YES"]
            .iter()
            .any(|accepted| value.eq_ignore_ascii_case(accepted))
    }) {
        emit_status(
            "CPF0006",
            None,
            "DATA(*NO) requires the runtime data service",
        );
        return;
    }
    let root = crate::object::resolve_l400_root();
    let src = match object_path_from_fields(&root, &fields, &raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    let Some(toobj) = fields.get("TOOBJ") else {
        emit_status("CPF0006", None, "CPYOBJ requires TOOBJ parameter");
        return;
    };
    let dst = if toobj.contains('/') {
        crate::object::resolve_object_path(&root, toobj, None)
    } else {
        let tolib = fields
            .get("TOLIB")
            .or_else(|| fields.get("LIB"))
            .map(String::as_str);
        crate::object::resolve_object_path(&root, toobj, tolib)
    };
    let dst = match dst {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    if !objtype_matches(&src, fields.get("OBJTYPE")) {
        emit_status("CPF9801", Some(&src), "Object type does not match OBJTYPE");
        return;
    }
    let user = runtime_user();
    match crate::auth::check_authority(&src, &user, crate::auth::L400Authority::Change) {
        Ok(true) => match crate::object::copy_object(&src, &dst) {
            Ok(()) => {
                audit_runtime("OBJECT_COPY", &dst, &format!("source={}", src.display()));
                emit_status("CPF0000", Some(&dst), "Object copied");
            }
            Err(error) => emit_status("CPF0001", Some(&dst), &error.to_string()),
        },
        Ok(false) => emit_status("CPF2204", Some(&src), "authority insufficient for copy"),
        Err(error) => emit_status("CPF0001", Some(&src), &error.to_string()),
    }
}

/// DSPOBJD - Display Object Description
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspobjd(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let root = crate::object::resolve_l400_root();
    let path = match object_path_from_fields(&root, &fields, &raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found");
        return;
    }
    if !objtype_matches(&path, fields.get("OBJTYPE")) {
        emit_status("CPF9801", Some(&path), "Object type does not match OBJTYPE");
        return;
    }
    if !require_authority(&path, crate::auth::L400Authority::Use) {
        return;
    }
    match crate::object::describe_object(&path) {
        Ok(object) => {
            println!("=== DSPOBJD - Display Object Description ===");
            println!("  Object . . . . . . . . : {}", object.name);
            println!(
                "  Library  . . . . . . . : {}",
                object.library.unwrap_or_default()
            );
            println!("  Type . . . . . . . . . : {}", object.objtype);
            println!(
                "  Attribute  . . . . . . : {}",
                object.attribute.unwrap_or_default()
            );
            println!(
                "  Text . . . . . . . . . : {}",
                object.text.unwrap_or_default()
            );
            println!(
                "  Owner  . . . . . . . . : {}",
                object.owner.unwrap_or_default()
            );
            println!(
                "  Public authority . . . : {}",
                object.public_auth.unwrap_or_default()
            );
            println!(
                "  Size . . . . . . . . . : {}",
                object.size.unwrap_or_default()
            );
            println!(
                "  Created  . . . . . . . : {}",
                object.created.unwrap_or_default()
            );
            println!(
                "  Changed  . . . . . . . : {}",
                object.changed.unwrap_or_default()
            );
            println!(
                "  Data version . . . . . : {}",
                object.data_format_version.unwrap_or_default()
            );
            clear_status();
        }
        Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
    }
}

/// CHGOBJD - Change Object Description
#[unsafe(no_mangle)]
pub extern "C" fn l400_chgobjd(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let root = crate::object::resolve_l400_root();
    let path = match object_path_from_fields(&root, &fields, &raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found");
        return;
    }
    let user = runtime_user();
    match crate::auth::check_authority(&path, &user, crate::auth::L400Authority::All) {
        Ok(true) => {
            if let Some(text) = fields.get("TEXT") {
                let _ =
                    crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text);
            }
            if let Some(attr) = fields.get("OBJATTR") {
                let _ = crate::storage::write_string_attr(
                    &path,
                    crate::object::L400_OBJATTR_ATTR,
                    attr,
                );
            }
            let _ = crate::storage::write_string_attr(
                &path,
                crate::object::L400_CHANGED_ATTR,
                &now_epoch_string(),
            );
            audit_runtime("OBJECT_CHANGE", &path, "CHGOBJD completed");
            emit_status("CPF0000", Some(&path), "Object description changed");
        }
        Ok(false) => emit_status("CPF2204", Some(&path), "authority insufficient for change"),
        Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
    }
}

fn require_authority(path: &Path, required: crate::auth::L400Authority) -> bool {
    let identity = crate::auth::L400Identity::from_env();
    match crate::auth::check_authority_for_identity(path, &identity, required) {
        Ok(true) => true,
        Ok(false) => {
            emit_status("CPF2204", Some(path), "Authority insufficient");
            audit_runtime("AUTH_DENIED", path, &format!("required={required}"));
            false
        }
        Err(error) => {
            emit_status("CPF0001", Some(path), &error.to_string());
            false
        }
    }
}

fn object_authority_command(raw: &str, operation: &str) {
    use crate::auth::{self, L400Authority};
    let Some(fields) = parse_command_fields(raw) else {
        return;
    };
    if fields.contains_key("GROUP") {
        emit_status(
            "CPF0006",
            None,
            "GROUP authority operations require the runtime service",
        );
        return;
    }
    let root = crate::object::resolve_l400_root();
    let path = match object_path_from_fields(&root, &fields, raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0006", None, &error.to_string());
            return;
        }
    };
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found");
        return;
    }
    if !objtype_matches(&path, fields.get("OBJTYPE")) {
        emit_status("CPF9802", Some(&path), "Object type does not match");
        return;
    }
    let change = matches!(operation, "GRTOBJAUT" | "RVKOBJAUT");
    if !require_authority(
        &path,
        if change {
            L400Authority::All
        } else {
            L400Authority::Use
        },
    ) {
        return;
    }
    if operation == "DSPOBJAUT" {
        match auth::get_object_authorities(&path) {
            Ok(authorities) => {
                let mut rows = authorities.into_iter().collect::<Vec<_>>();
                rows.sort_by(|a, b| a.0.cmp(&b.0));
                println!("PROFILE    AUTHORITY");
                for (profile, authority) in rows {
                    println!("{profile:10} {authority}");
                }
                clear_status();
            }
            Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
        }
        return;
    }
    let profile = fields
        .get("USER")
        .map(|name| name.trim().to_uppercase())
        .unwrap_or_else(|| {
            if change {
                String::new()
            } else {
                runtime_user()
            }
        });
    if profile != "*PUBLIC" && crate::object::validate_object_name(&profile).is_err() {
        emit_status("CPF0006", Some(&path), "USER requires a profile or *PUBLIC");
        return;
    }
    let authority = match fields
        .get("AUT")
        .map(String::as_str)
        .unwrap_or("*USE")
        .parse::<L400Authority>()
    {
        Ok(authority) => authority,
        Err(error) => {
            emit_status("CPF0006", Some(&path), &error.to_string());
            return;
        }
    };
    let result = match operation {
        "GRTOBJAUT" => auth::grant_object_authority(&path, &profile, authority),
        "RVKOBJAUT" => auth::revoke_object_authority(&path, &profile),
        "CHKOBJAUT" => {
            match auth::check_authority(&path, &profile, authority) {
                Ok(true) => emit_status("CPF0000", Some(&path), "Authority check passed"),
                Ok(false) => emit_status("CPF2204", Some(&path), "Requested authority not granted"),
                Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
            }
            return;
        }
        _ => unreachable!(),
    };
    match result {
        Ok(()) => {
            audit_runtime(
                operation,
                &path,
                &format!("profile={profile} authority={authority}"),
            );
            emit_status("CPF0000", Some(&path), "Object authority updated");
        }
        Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
    }
}

/// Display object authorities.
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspobjaut(spec: *const c_char) {
    object_authority_command(&c_str_to_string(spec), "DSPOBJAUT");
}

/// Grant explicit object authority.
#[unsafe(no_mangle)]
pub extern "C" fn l400_grtobjaut(spec: *const c_char) {
    object_authority_command(&c_str_to_string(spec), "GRTOBJAUT");
}

/// Revoke explicit object authority.
#[unsafe(no_mangle)]
pub extern "C" fn l400_rvkobjaut(spec: *const c_char) {
    object_authority_command(&c_str_to_string(spec), "RVKOBJAUT");
}

/// Check a profile's object authority.
#[unsafe(no_mangle)]
pub extern "C" fn l400_chkobjaut(spec: *const c_char) {
    object_authority_command(&c_str_to_string(spec), "CHKOBJAUT");
}

/// CHKOBJINT - Check Object Integrity
#[unsafe(no_mangle)]
pub extern "C" fn l400_chkobjint(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let root = crate::object::resolve_l400_root();
    let path = match object_path_from_fields(&root, &fields, &raw) {
        Ok(path) => path,
        Err(error) => {
            emit_status("CPF0001", None, &error.to_string());
            return;
        }
    };
    let repair = confirmed_yes(fields.get("REPAIR"));
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Object not found");
        return;
    }

    if !require_authority(
        &path,
        if repair {
            crate::auth::L400Authority::All
        } else {
            crate::auth::L400Authority::Use
        },
    ) {
        return;
    }
    let mut issues = Vec::new();
    let object = match crate::object::describe_object(&path) {
        Ok(object) => object,
        Err(error) => {
            emit_status("CPF0001", Some(&path), &error.to_string());
            return;
        }
    };
    if !crate::zfs::validate_objtype(&object.objtype) {
        issues.push(format!("invalid objtype {}", object.objtype));
    }
    for (label, present) in [
        ("objattr", object.attribute.is_some()),
        ("owner", object.owner.is_some()),
        ("created", object.created.is_some()),
        ("changed", object.changed.is_some()),
        ("size", object.size.is_some()),
        ("data.version", object.data_format_version.is_some()),
    ] {
        if !present {
            issues.push(format!("missing {label}"));
        }
    }
    if crate::storage::read_string_attr(&path, crate::auth::L400_AUTH_MANIFEST_ATTR)
        .ok()
        .flatten()
        .is_none()
    {
        issues.push("missing auth manifest".to_string());
    }

    if !issues.is_empty() && repair {
        match crate::object::catalog_object(
            &path,
            &object.objtype,
            object.attribute.as_deref(),
            object.text.as_deref(),
        ) {
            Ok(()) => issues.clear(),
            Err(error) => issues.push(format!("repair failed: {error}")),
        }
    }

    let _ = crate::storage::write_string_attr(
        &path,
        crate::object::L400_LAST_INTEGRITY_CHECK_ATTR,
        &now_epoch_string(),
    );
    println!("=== CHKOBJINT - Check Object Integrity ===");
    println!("  Object . . . . . . . . : {}", path.display());
    println!("  Type . . . . . . . . . : {}", object.objtype);
    if issues.is_empty() {
        println!("  Result . . . . . . . : OK");
        clear_status();
    } else {
        println!("  Result . . . . . . . : FAILED");
        for issue in &issues {
            println!("  - {}", issue);
        }
        emit_status("CPF0001", Some(&path), "Object integrity check failed");
    }
}

/// DSPPOLICY - Display Policy (stub)
#[unsafe(no_mangle)]
pub extern "C" fn l400_dsppolicy() {
    if crate::ffi::l400_runtime_configured() {
        unsafe {
            crate::ffi::l400_command_keywords(
                c"DSPPOLICY".as_ptr(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
        return;
    }
    emit_status(
        "CPF9898",
        None,
        "DSPPOLICY requires an authenticated runtime service",
    );
}

/// Default authenticated catalog-history query. No ambient QHST fallback.
#[unsafe(no_mangle)]
pub extern "C" fn l400_dspaudit() {
    if crate::ffi::l400_runtime_configured() {
        unsafe {
            crate::ffi::l400_command_keywords(
                c"DSPAUD".as_ptr(),
                0,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
        return;
    }
    emit_status(
        "CPF9898",
        None,
        "DSPAUD requires an authenticated runtime service",
    );
}

/// CRTLIB - Create Library
#[unsafe(no_mangle)]
pub extern "C" fn l400_crtlib(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB", "NAME"], &raw)
        .trim()
        .to_uppercase();
    if library.is_empty() {
        emit_status("CPF0006", None, "CRTLIB requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    match crate::object::create_library(&root, &library) {
        Ok(path) => {
            if let Some(text) = fields.get("TEXT") {
                let _ =
                    crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text);
            }
            let _ = crate::storage::write_string_attr(
                &path,
                "user.l400.lib.crtaut",
                fields.get("CRTAUT").map(String::as_str).unwrap_or("*USE"),
            );
            audit_runtime("LIBRARY_CREATE", &path, "CRTLIB completed");
            emit_status(
                "CPF0000",
                Some(&path),
                &format!("Library {} created", library),
            );
        }
        Err(crate::object::ObjectError::AlreadyExists) => emit_status(
            "CPF0001",
            Some(&root.join(&library)),
            "Library already exists",
        ),
        Err(error) => emit_status("CPF0001", Some(&root.join(&library)), &error.to_string()),
    }
}

/// WRKLIB - Work with Libraries
#[unsafe(no_mangle)]
pub extern "C" fn l400_wrklib(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let filter = fields
        .get("LIB")
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("*ALL");
    let root = crate::object::resolve_l400_root();
    println!("=== WRKLIB - Work with Libraries ===");
    println!("  {:10} {:10} TEXT", "LIB", "AUT");
    println!("  {}", "-".repeat(60));
    let mut count = 0usize;
    match crate::object::resolve_library_names(&root, filter) {
        Ok(libraries) => {
            for library in libraries {
                let path = root.join(&library);
                let Ok(object) = crate::object::describe_object(&path) else {
                    continue;
                };
                count += 1;
                println!(
                    "  {:10} {:10} {}",
                    object.name,
                    object.public_auth.unwrap_or_default(),
                    object.text.unwrap_or_default()
                );
            }
            if count == 0 {
                println!("  No libraries found.");
            }
            clear_status();
        }
        Err(error) => emit_status("CPF0001", Some(&root), &error.to_string()),
    }
}

/// DSPLIB - Display Library
#[unsafe(no_mangle)]
pub extern "C" fn l400_dsplib(spec: *const c_char) {
    let raw = c_str_to_string(spec);
    let Some(fields) = parse_command_fields(&raw) else {
        return;
    };
    let library = field_or_raw(&fields, &["LIB"], &raw);
    if library.trim().is_empty() {
        emit_status("CPF0006", None, "DSPLIB requires LIB parameter");
        return;
    }
    let root = crate::object::resolve_l400_root();
    let path = root.join(library.trim().to_uppercase());
    if !path.exists() {
        emit_status("CPF9801", Some(&path), "Library not found");
        return;
    }
    match crate::object::describe_object(&path) {
        Ok(object) => {
            println!("=== DSPLIB - Display Library ===");
            println!("  Library . . . . . . . : {}", object.name);
            println!("  Type  . . . . . . . . : {}", object.objtype);
            println!(
                "  Text  . . . . . . . . : {}",
                object.text.unwrap_or_default()
            );
            println!(
                "  Owner . . . . . . . . : {}",
                object.owner.unwrap_or_default()
            );
            println!(
                "  Public authority  . . : {}",
                object.public_auth.unwrap_or_default()
            );
            println!("  Objects:");
            if let Ok(objects) = crate::object::list_objects(&path) {
                for child in objects {
                    println!(
                        "    {:20} {:8} {}",
                        child.name,
                        child.objtype,
                        child.text.unwrap_or_default()
                    );
                }
            }
            clear_status();
        }
        Err(error) => emit_status("CPF0001", Some(&path), &error.to_string()),
    }
}

#[cfg(test)]
mod durable_job_request_tests {
    use super::job_service_request;
    #[test]
    fn service_request_keeps_durable_number_and_never_resolves_a_pid_or_name() {
        for command in ["WRKJOB", "HLDJOB", "RLSJOB"] {
            let request = job_service_request(command, "JOB(123)").unwrap();
            let tokens = crate::cl::tokenize(&request).unwrap();
            assert_eq!(tokens[0], command);
            assert_eq!(
                crate::cl::parse_fields(&tokens[1..].join(" ")).unwrap()["JOB"],
                "123"
            );
        }
        // Unsupported legacy PID fields are retained for explicit server rejection,
        // never used for local lookup or signalling by the authenticated wrapper.
        assert!(
            job_service_request("HLDJOB", "PID(123)")
                .unwrap()
                .contains("PID(")
        );
    }
    #[test]
    fn end_requires_confirmation_and_removes_only_the_client_confirmation_field() {
        assert!(job_service_request("ENDJOB", "JOB(123)").is_err());
        assert!(job_service_request("ENDJOB", "JOB(123) CONFIRM(*NO)").is_err());
        let request =
            job_service_request("ENDJOB", "JOB(123) OPTION(*IMMED) CONFIRM(*YES)").unwrap();
        let fields =
            crate::cl::parse_fields(&crate::cl::tokenize(&request).unwrap()[1..].join(" "))
                .unwrap();
        assert_eq!(fields["JOB"], "123");
        assert_eq!(fields["OPTION"], "*IMMED");
        assert!(!fields.contains_key("CONFIRM"));
        assert!(job_service_request("WRKJOB", "JOB(123) JOB(456)").is_err());
    }
}
