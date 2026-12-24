mod catalog;
mod kfunc;
mod layout;

use anyhow::{Context, Result, bail};
use aya::{Ebpf, programs::Lsm};
use clap::{Parser, ValueEnum};
use l400::{LoaderStatus, write_loader_status};
use log::{info, warn};
use sha2::{Digest, Sha256};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tokio::signal::unix::{SignalKind, signal};

#[derive(Clone, Copy, Debug, ValueEnum)]
enum LoaderMode {
    Full,
    Degraded,
    Dev,
}
#[derive(Parser, Debug)]
#[command(author, version, about = "Linux/400 eBPF loader")]
struct Args {
    #[arg(long, env = "L400_LOADER_MODE", value_enum, default_value = "full")]
    mode: LoaderMode,
    /// Validate attachment, then detach and record stopped status.
    #[arg(long)]
    once: bool,
    /// Dedicated runtime UID allowed to mediate catalog storage.
    #[arg(long, env = "L400_SERVICE_UID")]
    service_uid: Option<u32>,
    /// Catalog to index before policy attachment; services must be stopped.
    #[arg(long, env = "L400_CATALOG_ROOT", default_value = "/l400")]
    catalog_root: PathBuf,
    /// Read the effective status without attaching or changing the policy.
    #[arg(long, conflicts_with = "once")]
    status: bool,
    /// Read bounded support diagnostics; never attach or change policy.
    #[arg(long, conflicts_with_all=["once","status"])]
    status_report: bool,
}
struct LoaderRuntime {
    mode: LoaderMode,
    bpf: Option<Ebpf>,
    bpf_path: Option<PathBuf>,
    bpf_sha256: Option<String>,
    indexed_volume: bool,
    service_uid: Option<u32>,
    catalog_identity: Option<(u64, u64)>,
}
const HOOKS: &str = l400_ebpf_common::L400_POLICY_HOOKS;
impl LoaderMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Degraded => "degraded",
            Self::Dev => "dev",
        }
    }
}
impl LoaderRuntime {
    fn inactive(mode: LoaderMode) -> Self {
        Self {
            mode,
            bpf: None,
            bpf_path: None,
            bpf_sha256: None,
            indexed_volume: false,
            service_uid: None,
            catalog_identity: None,
        }
    }
    fn status(&self, phase: &str, error: Option<&str>) -> LoaderStatus {
        let active = self.bpf.is_some();
        let mut status = LoaderStatus::new(self.mode.as_str(), active, phase);
        status.bpf_path = self.bpf_path.as_ref().map(|p| p.display().to_string());
        if active {
            status.bpf_sha256 = self.bpf_sha256.clone();
            status.service_uid = self.service_uid;
            if let Some((device, inode)) = self.catalog_identity {
                status.catalog_device = Some(device);
                status.catalog_inode = Some(inode);
            }
            status.attached_hooks = Some(HOOKS.to_owned());
            status.policy_version = Some(l400_ebpf_common::L400_POLICY_VERSION.to_owned());
        }
        status.runtime_version = Some(l400::runtime_version().to_owned());
        status.ebpf_version = Some(env!("CARGO_PKG_VERSION").to_owned());
        // Successful attachment alone does not qualify the full platform contract.
        status.effective_mode = Some(
            if matches!(self.mode, LoaderMode::Dev) {
                "dev"
            } else {
                "degraded"
            }
            .to_owned(),
        );
        status.known_gaps = Some(
            if active && self.indexed_volume && matches!(self.mode, LoaderMode::Full) {
                l400_ebpf_common::INSTALLED_PENDING.to_owned()
            } else if active {
                l400_ebpf_common::POLICY_KNOWN_GAPS.to_owned()
            } else {
                "kernel-enforcement-inactive,runtime-only-authority".to_owned()
            },
        );
        status.last_error = error.map(str::to_owned);
        status
    }
    fn stop(&mut self) {
        // Ebpf owns the link FDs. Drop them before publishing inactive status.
        drop(self.bpf.take());
    }
}
fn probe_xattrs(root: &Path) -> bool {
    let Ok(file) = tempfile::Builder::new()
        .prefix(".l400-xattr-probe-")
        .tempfile_in(root)
    else {
        return false;
    };
    xattr::set(file.path(), "user.l400_probe", b"1").is_ok()
}
fn persist_status(
    runtime: &LoaderRuntime,
    catalog_root: &Path,
    phase: &str,
    error: Option<&str>,
) -> Result<()> {
    let mut status = runtime.status(phase, error);
    status.bind_current_process()?;
    status.btf_available = Some(aya::Btf::from_sys_fs().is_ok());
    status.kernel_version = fs::read_to_string("/proc/version")
        .ok()
        .and_then(|s| s.split_whitespace().nth(2).map(str::to_owned));
    status.cgroups_v2 = Some(Path::new("/sys/fs/cgroup/cgroup.controllers").exists());
    status.xattrs_supported = Some(probe_xattrs(catalog_root));
    write_loader_status(&status).context("No se pudo persistir loader-status")
}
fn lock_instance(root: &Path) -> Result<fs::File> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(root.join("loader.lock"))?;
    lock.try_lock()
        .context("Otro loader mantiene esta instancia")?;
    Ok(lock)
}

fn choose_bpf_path(
    explicit: Option<PathBuf>,
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Result<PathBuf> {
    if let Some(path) = explicit {
        if path.is_file() {
            return Ok(path);
        }
        bail!("L400_BPF_PATH no identifica un archivo: {}", path.display());
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .context("Binario BPF no encontrado; configure L400_BPF_PATH")
}
fn resolve_bpf_path() -> Result<PathBuf> {
    choose_bpf_path(
        std::env::var_os("L400_BPF_PATH").map(PathBuf::from),
        [
            "/opt/l400/hooks/l400-ebpf",
            "/usr/lib/l400/hooks/l400-ebpf",
            "/l400/hooks/l400-ebpf",
            "../target/bpfel-unknown-none/release/l400-ebpf",
            "target/bpfel-unknown-none/release/l400-ebpf",
            "../l400-ebpf/target/bpfel-unknown-none/release/l400-ebpf",
        ]
        .into_iter()
        .map(PathBuf::from),
    )
}
fn attach(
    mode: LoaderMode,
    service_uid: Option<u32>,
    catalog_root: &Path,
) -> Result<LoaderRuntime> {
    let limits = libc::rlimit {
        rlim_cur: libc::RLIM_INFINITY,
        rlim_max: libc::RLIM_INFINITY,
    };
    if unsafe { libc::setrlimit(libc::RLIMIT_MEMLOCK, &limits) } != 0 {
        info!(
            "No se pudo ampliar memlock: {}",
            std::io::Error::last_os_error()
        );
    }
    let bpf_path = resolve_bpf_path()?;
    let mut bytes = fs::read(&bpf_path).context("No se pudo leer el programa eBPF")?;
    use std::fmt::Write as _;
    let mut bpf_sha256 = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        write!(bpf_sha256, "{byte:02x}")?;
    }
    let btf_bytes = fs::read("/sys/kernel/btf/vmlinux").context("BTF del kernel no disponible")?;
    let mut config = layout::policy_config(&btf_bytes, service_uid)?;
    let btf = aya::Btf::from_sys_fs()?;
    kfunc::resolve(&mut bytes, layout::xattr_kfunc_ids(&btf_bytes)?)?;
    let mut bpf = Ebpf::load(&bytes).context("No se pudo cargar el bytecode eBPF")?;
    // A v1 artifact must never be reported as v2 by a newer loader.
    let mut policy: aya::maps::Array<_, [u32; l400_ebpf_common::POLICY_CONFIG_WORDS]> =
        aya::maps::Array::try_from(
            bpf.map_mut("L400_POLICY_V2")
                .context("Artefacto sin contrato de política v2")?,
        )?;
    let _catalog_guard = l400::service::lock_catalog_root(catalog_root)
        .context("No se puede cargar la política con el runtime activo")?;
    let root_metadata = fs::symlink_metadata(catalog_root)?;
    config[10] = catalog::dedicated_device(catalog_root, &root_metadata, service_uid)?;
    policy.set(0, &config, 0)?;
    let mut catalog_map: aya::maps::HashMap<_, [u64; 2], [u64; 2]> = aya::maps::HashMap::try_from(
        bpf.map_mut("L400_CATALOG")
            .context("Artefacto sin registro de catálogo")?,
    )?;
    let count = catalog::scan(catalog_root, |key| {
        catalog_map
            .insert(&key, &[1, 0], 0)
            .context("Registro de catálogo lleno o inaccesible")
    })?;
    let after = fs::symlink_metadata(catalog_root)?;
    anyhow::ensure!(
        after.ino() == root_metadata.ino()
            && after.dev() == root_metadata.dev()
            && catalog::dedicated_device(catalog_root, &after, service_uid)? == config[10],
        "La raíz o el montaje del catálogo cambió durante la carga"
    );
    info!("Catálogo kernel: {count} inodes registrados");
    for hook in HOOKS.split(',') {
        let program: &mut Lsm = bpf
            .program_mut(hook)
            .with_context(|| format!("Falta hook {hook}"))?
            .try_into()?;
        program
            .load(hook, &btf)
            .with_context(|| format!("Verificación de {hook}"))?;
        program
            .attach()
            .with_context(|| format!("Attachment de {hook}"))?;
    }
    // Any earlier error drops all partially attached links before fallback/status.
    Ok(LoaderRuntime {
        mode,
        bpf: Some(bpf),
        bpf_path: Some(bpf_path),
        bpf_sha256: Some(bpf_sha256),
        indexed_volume: config[10] != 0,
        service_uid,
        catalog_identity: Some((root_metadata.dev(), root_metadata.ino())),
    })
}
fn log_stats(runtime: &mut LoaderRuntime) -> Result<()> {
    let Some(bpf) = runtime.bpf.as_mut() else {
        return Ok(());
    };
    let stats: aya::maps::HashMap<_, u32, u64> =
        aya::maps::HashMap::try_from(bpf.map_mut("L400_STATS").context("L400_STATS ausente")?)?;
    for (key, label) in [
        (l400_ebpf_common::STAT_OPEN_ALLOWED, "open.allowed"),
        (l400_ebpf_common::STAT_METADATA_DENIED, "metadata.denied"),
        (l400_ebpf_common::STAT_NAMESPACE_DENIED, "namespace.denied"),
        (
            l400_ebpf_common::STAT_OPEN_DENIED_EXCLUDE,
            "open.denied.authority",
        ),
        (l400_ebpf_common::STAT_DENIED_INVALID_TAG, "denied.type"),
        (l400_ebpf_common::STAT_EXEC_ALLOWED_NATIVE, "exec.native"),
        (l400_ebpf_common::STAT_EXEC_ALLOWED_PGM, "exec.pgm"),
        (
            l400_ebpf_common::STAT_EXEC_DENIED_EXCLUDE,
            "exec.denied.authority",
        ),
        (
            l400_ebpf_common::STAT_EXEC_DENIED_WRONG_TYPE,
            "exec.denied.type",
        ),
        (
            l400_ebpf_common::STAT_EXEC_DENIED_INVALID_FORMAT,
            "exec.denied.format",
        ),
    ] {
        info!("{label}={}", stats.get(&key, 0).unwrap_or(0));
    }
    Ok(())
}
#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    let args = Args::parse();
    if args.status_report {
        print!(
            "{}",
            l400::runtime::support::report(&args.catalog_root, &l400::loader_status_path())
        );
        return Ok(());
    }
    if args.status {
        print!(
            "{}",
            l400::runtime::support::basic_report(&args.catalog_root, &l400::loader_status_path())?
        );
        return Ok(());
    }
    let _instance_lock = lock_instance(&l400::l400_run_dir())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let bootstrap = LoaderRuntime::inactive(args.mode);
    persist_status(&bootstrap, &args.catalog_root, "starting", None)?;
    let (mut runtime, error) = match attach(args.mode, args.service_uid, &args.catalog_root) {
        Ok(runtime) => (runtime, None),
        Err(err) => {
            let detail = format!("{err:#}");
            persist_status(&bootstrap, &args.catalog_root, "failed", Some(&detail))?;
            if matches!(args.mode, LoaderMode::Full) {
                return Err(err);
            }
            warn!("{detail}; protección inactiva");
            (bootstrap, Some(detail))
        }
    };
    info!(
        "Modo del loader: {:?} (protección {})",
        runtime.mode,
        if runtime.bpf.is_some() {
            "active"
        } else {
            "inactive"
        }
    );
    let phase = if runtime.bpf.is_some() {
        "active"
    } else {
        "fallback"
    };
    if let Err(err) = persist_status(&runtime, &args.catalog_root, phase, error.as_deref()) {
        runtime.stop();
        let _ = persist_status(
            &runtime,
            &args.catalog_root,
            "failed",
            Some(&format!("{err:#}")),
        );
        return Err(err);
    }
    if !args.once {
        loop {
            tokio::select! {
                _=tokio::time::sleep(std::time::Duration::from_secs(5))=> {
                    if let Err(err)=log_stats(&mut runtime) {warn!("Estadísticas no disponibles: {err:#}");}
                },
                _=interrupt.recv()=>break,
                _=terminate.recv()=>break,
            }
        }
    }
    if let Err(err) = log_stats(&mut runtime) {
        warn!("Estadísticas no disponibles: {err:#}");
    }
    runtime.stop();
    persist_status(&runtime, &args.catalog_root, "stopped", error.as_deref())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn second_loader_cannot_replace_live_status() {
        let root = tempfile::tempdir().unwrap();
        let first = lock_instance(root.path()).unwrap();
        assert!(lock_instance(root.path()).is_err());
        drop(first);
        assert!(lock_instance(root.path()).is_ok());
    }

    #[test]
    fn explicit_missing_artifact_never_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let valid = dir.path().join("valid");
        fs::write(&valid, b"artifact").unwrap();
        assert!(choose_bpf_path(Some(dir.path().join("missing")), [valid.clone()]).is_err());
        assert!(choose_bpf_path(Some(dir.path().to_owned()), [valid.clone()]).is_err());
        assert_eq!(choose_bpf_path(None, [valid.clone()]).unwrap(), valid);
    }
    #[test]
    fn inactive_status_has_no_hooks_or_policy() {
        for mode in [LoaderMode::Full, LoaderMode::Degraded, LoaderMode::Dev] {
            let mut runtime = LoaderRuntime::inactive(mode);
            runtime.stop();
            let status = runtime.status("stopped", Some("failure"));
            assert!(!status.protection_active);
            assert_eq!(status.phase, "stopped");
            assert!(status.attached_hooks.is_none() && status.policy_version.is_none());
            assert_ne!(status.effective_mode.as_deref(), Some("full"));
            assert_eq!(status.last_error.as_deref(), Some("failure"));
        }
    }
    #[test]
    fn xattr_probe_preserves_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join(".xattr_test");
        fs::write(&old, b"keep").unwrap();
        probe_xattrs(dir.path());
        assert_eq!(fs::read(old).unwrap(), b"keep");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
