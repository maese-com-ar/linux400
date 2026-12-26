//! Source member compilation. Compiler output crosses an untrusted-file boundary;
//! only the daemon assigns object metadata and publishes into the catalog.
use super::PeerCredentials;
use crate::{auth::L400Authority, object};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
mod cobol_records;
mod inputs;
mod listing;
mod modules;
mod prtf;
mod records;
// Trusted embedding selection only; never a new command or installed dispatcher.
#[allow(unused_imports)] // Static embedding API; installed activation remains excluded.
pub(in crate::service) use cobol_records::entry::Selection as CobolContext2;

pub(super) const MAX_PROGRAM: u64 = crate::compiler::MAX_NATIVE_PROGRAM;
const MAX_DIAGNOSTICS: u64 = 128 * 1024;

pub(super) fn verify_saved_module(reference: &str, expected: &[u8]) -> io::Result<()> {
    if !reference.contains('/') || modules::capture(reference.to_owned(), true)?.bytes != expected {
        return Err(invalid("Saved module generation changed"));
    }
    Ok(())
}
struct CompileInputs<'a> {
    group: Option<&'a super::job_cgroup::Group>,
    source: &'a str,
    includes: &'a [super::source::CompilationMember],
    modules: &'a [modules::Snapshot],
    format: &'a str,
    module: bool,
    module_entry: Option<&'a str>,
    sql_prefix: Option<&'a str>,
    report_config: Option<&'a [u8]>,
    record_config: Option<&'a [u8]>,
    rpg: Option<&'a crate::compiler::rpg_descriptor::EntryDescriptor>,
}
impl<'a> CompileInputs<'a> {
    fn program(
        source: &'a str,
        includes: &'a [super::source::CompilationMember],
        format: &'a str,
    ) -> Self {
        Self {
            group: None,
            source,
            includes,
            modules: &[],
            format,
            module: false,
            module_entry: None,
            rpg: None,
            sql_prefix: None,
            report_config: None,
            record_config: None,
        }
    }
}
pub(super) fn program_elf_header(bytes: &[u8]) -> bool {
    bytes.len() >= 64
        && &bytes[..4] == b"\x7fELF"
        && matches!(bytes[4], 1 | 2)
        && bytes[5] == 1
        && bytes[6] == 1
        && matches!(u16::from_le_bytes([bytes[16], bytes[17]]), 2 | 3)
}
fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Configuration {
    library_directory: PathBuf,
    c: Option<PathBuf>,
    cl: Option<PathBuf>,
    cobol: Option<PathBuf>,
    rpg: Option<crate::compiler::rpg::Toolchain>,
}

pub(super) struct Toolchain {
    library_directory: PathBuf,
    c: Option<PathBuf>,
    cl: Option<PathBuf>,
    cobol: Option<PathBuf>,
    rpg: Option<crate::compiler::rpg::Toolchain>,
    // Configuration is destroyed before this original, non-importable lease.
    lease: super::lifetime::Lease,
}

/// Privileged deployments accept only root-controlled paths. Development
/// deployments run only their own UID and may use ordinary Cargo artifacts.
fn trusted(path: &Path, directory: bool) -> io::Result<PathBuf> {
    let canonical = path.canonicalize()?;
    let uid = unsafe { libc::geteuid() };
    let metadata = fs::metadata(&canonical)?;
    if metadata.is_dir() != directory || (!directory && !metadata.is_file()) {
        return Err(invalid("Invalid toolchain file type"));
    }
    for component in canonical.ancestors() {
        let metadata = fs::metadata(component)?;
        if uid == 0 && (metadata.uid() != 0 || metadata.mode() & 0o022 != 0) {
            return Err(invalid(
                "Privileged toolchain paths must be root-owned and not group/world writable",
            ));
        }
    }
    Ok(canonical)
}

impl Toolchain {
    pub(super) fn load(path: &Path, owner: &super::lifetime::Owner) -> io::Result<Self> {
        Self::load_leased(path, owner.lease()?)
    }

    pub(super) fn load_leased(path: &Path, lease: super::lifetime::Lease) -> io::Result<Self> {
        lease.check()?;
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o022 != 0
            || metadata.len() > 65536
        {
            return Err(invalid(
                "Toolchain configuration must be an administrator-owned regular file of at most 65536 bytes",
            ));
        }
        trusted(path, false)?;
        let bytes = crate::persistence::read_bounded(file, 65536).map_err(invalid)?;
        let config: Configuration = serde_json::from_slice(&bytes).map_err(invalid)?;
        let canonical = Self {
            library_directory: trusted(&config.library_directory, true)?,
            c: config.c.map(|p| trusted(&p, false)).transpose()?,
            cl: config.cl.map(|p| trusted(&p, false)).transpose()?,
            cobol: config.cobol.map(|p| trusted(&p, false)).transpose()?,
            rpg: config.rpg.map(|c| c.canonicalize(trusted)).transpose()?,
            lease,
        };
        trusted(&canonical.library_directory.join("libl400.a"), false)?;
        if canonical
            .library_directory
            .join("libl400.so")
            .symlink_metadata()
            .is_ok()
        {
            trusted(&canonical.library_directory.join("libl400.so"), false)?;
        }
        canonical.lease.check()?;
        Ok(canonical)
    }

    pub(super) fn execute(
        &self,
        session: &super::Session,
        command: &str,
        raw: &str,
    ) -> super::Response {
        let mut diagnostics = Vec::new();
        let result = self.execute_inner(session, command, raw, &mut diagnostics);
        let mut response = match result {
            Ok(message) => super::Response::status("CPF0000", message),
            Err(error) => super::Response::status("CPF0001", error),
        };
        if !diagnostics.is_empty() {
            response
                .tables
                .push(crate::compiler::diagnostics::table(&diagnostics));
        }
        response
    }

    fn execute_inner(
        &self,
        session: &super::Session,
        command: &str,
        raw: &str,
        reported: &mut Vec<crate::compiler::diagnostics::Diagnostic>,
    ) -> io::Result<String> {
        self.lease.check_root(&session.context.root)?;
        let job = session.database.as_ref();
        let peer = session.peer;
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        let allowed = [
            "PGM",
            "SRCFILE",
            "SRCMBR",
            "REPLACE",
            "TEXT",
            "SRCFMT",
            "OUTPUT",
            "OUTQ",
            "INCSRCFILE",
            "INCSRCMBR",
            "MODULE",
            "ENTRY",
            "PARMVAR",
            "RESULTVAR",
            "SQLPREFIX",
            "RPTSRCFILE",
            "RPTSRCMBR",
            "RCDSRCFILE",
            "RCDSRCMBR",
            "L400CTX",
        ];
        if fields.keys().any(|k| !allowed.contains(&k.as_str())) {
            return Err(invalid("Unsupported compilation parameter"));
        }
        // Explicit Linux/400 extension; absent retains the existing native path.
        let integrated_cl = fields.contains_key("L400CTX");
        let parameter_cl = fields
            .get("L400CTX")
            .is_some_and(|v| v.eq_ignore_ascii_case("*JOBPARM"));
        if integrated_cl
            && (command != "CRTCLPGM"
                || !(fields["L400CTX"].eq_ignore_ascii_case("*JOB") || parameter_cl)
                || fields.keys().any(|k| {
                    !["PGM", "SRCFILE", "SRCMBR", "REPLACE", "TEXT", "L400CTX"]
                        .contains(&k.as_str())
                }))
        {
            return Err(invalid(
                "L400CTX(*JOB|*JOBPARM) requires explicit CRTCLPGM source without native options",
            ));
        }
        crate::compiler::rpg::validate_options(command, &fields).map_err(invalid)?;
        let sql_prefix = crate::compiler::cobol_sql::options(command, &fields).map_err(invalid)?;
        let required = |key| {
            fields
                .get(key)
                .filter(|v| !v.is_empty())
                .ok_or_else(|| invalid(format!("{key} is required")))
        };
        let module_output = matches!(command, "CRTCMOD" | "CRTCLMOD" | "CRTCBLMOD");
        let module_entry = if command == "CRTCLMOD" {
            Some(crate::compiler::cl_module_entry(required("ENTRY")?).map_err(invalid)?)
        } else {
            if fields.contains_key("ENTRY") {
                return Err(invalid("ENTRY applies only to CRTCLMOD"));
            }
            None
        };
        let object_type = if module_output { "*MODULE" } else { "*PGM" };
        let target_key = if module_output { "MODULE" } else { "PGM" };
        let catalog_binding = module_output || fields.contains_key("MODULE");
        if module_output && fields.contains_key("PGM") {
            return Err(invalid("Module compilation requires MODULE, not PGM"));
        }
        if catalog_binding || integrated_cl || command == crate::compiler::rpg::COMMAND {
            super::command_catalog::authorize_compiled(session, command)?;
        }
        let root = object::resolve_l400_root();
        let target = object::resolve_object_path(&root, required(target_key)?, Some("*CURLIB"))
            .map_err(invalid)?;
        let library = target
            .parent()
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid("Missing library"))?;
        super::catalog::library_authority(library, L400Authority::Change).map_err(invalid)?;
        if fs::symlink_metadata(target.parent().unwrap())?
            .file_type()
            .is_symlink()
        {
            return Err(invalid("Library cannot be a symbolic link"));
        }
        if let Some(job) = job
            && job
                .contains_file(library, target.file_name().unwrap().to_str().unwrap())
                .map_err(invalid)?
            && object_type != "*PGM"
        {
            return Err(invalid("Name occupied by a database file"));
        }
        let replace = match fields
            .get("REPLACE")
            .map(String::as_str)
            .unwrap_or("*NO")
            .to_ascii_uppercase()
            .as_str()
        {
            "*NO" => false,
            "*YES" => true,
            _ => return Err(invalid("REPLACE requires *YES or *NO")),
        };
        let replacing = match fs::symlink_metadata(&target) {
            Ok(metadata) => {
                if !replace {
                    return Err(invalid("Program exists; specify REPLACE(*YES)"));
                }
                if !metadata.is_file()
                    || metadata.nlink() != 1
                    || object::describe_object(&target).map_err(invalid)?.objtype != object_type
                {
                    return Err(invalid(format!(
                        "Replacement requires a regular single-link {object_type}"
                    )));
                }
                if !crate::auth::check_authority_for_identity(
                    &target,
                    &crate::auth::L400Identity::from_env(),
                    L400Authority::All,
                )
                .map_err(invalid)?
                {
                    return Err(invalid("Authority insufficient to replace program"));
                }
                true
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        let previous_generation = if replacing {
            let metadata = fs::symlink_metadata(&target)?;
            Some((
                metadata.dev(),
                metadata.ino(),
                super::filesystem::object_id(&target)?,
            ))
        } else {
            None
        };
        let text = fields.get("TEXT").map(String::as_str).unwrap_or("");
        if text.len() > 256 || text.contains('\0') {
            return Err(invalid("Invalid program text"));
        }
        let (tool, extension, attribute, compiler) = match command {
            "CRTPGM" | "CRTCMOD" => (self.c.as_ref(), "c", "C", "c400c"),
            "CRTCLPGM" | "CRTCLMOD" => (self.cl.as_ref(), "clp", "CL", "clc"),
            "CRTCBLPGM" | "CRTCBLMOD" => (self.cobol.as_ref(), "cob", "CBL", "cob400c"),
            "CRTRPGPGM" => (
                self.rpg.as_ref().map(|c| &c.compiler),
                "rpgle",
                "RPGLE",
                "rpg400c",
            ),
            _ => return Err(invalid("Unsupported compiler command")),
        };
        let (attribute, compiler) = if integrated_cl {
            (
                if parameter_cl {
                    crate::compiler::cl_dynamic::artifact::ATTRIBUTE
                } else {
                    crate::compiler::cl_plan::ATTRIBUTE
                },
                "clc",
            )
        } else {
            let tool = tool.ok_or_else(|| invalid("Requested compiler is not configured"))?;
            trusted(tool, false)?;
            (attribute, compiler)
        };
        let format = fields
            .get("SRCFMT")
            .map(String::as_str)
            .unwrap_or("*FREE")
            .to_ascii_uppercase();
        if command != crate::compiler::rpg::COMMAND
            && ((fields.contains_key("SRCFMT") && !matches!(command, "CRTCBLPGM" | "CRTCBLMOD"))
                || !matches!(format.as_str(), "*FREE" | "*FIXED"))
        {
            return Err(invalid("SRCFMT(*FREE|*FIXED) applies only to COBOL"));
        }
        let source_file = required("SRCFILE")?;
        let member = required("SRCMBR")?;
        let source = super::source::read_for_compilation(source_file, member).map_err(invalid)?;
        let rpg_descriptor = if command == crate::compiler::rpg::COMMAND {
            Some(
                crate::compiler::rpg::descriptor(
                    &fields,
                    &crate::spool::digest(source.content.as_bytes()),
                )
                .map_err(invalid)?,
            )
        } else {
            None
        };
        let cobol_record_config = if matches!(command, "CRTCBLMOD" | "CRTCBLPGM") {
            cobol_records::read(session, &fields, command, &source)?
        } else {
            None
        };
        let record_config = if cobol_record_config.is_some() {
            None
        } else {
            records::read(&fields, command)?
        };
        let report_config = prtf::read(&fields, command)?;
        let includes = inputs::read(&fields, command)?;
        let modules = modules::read(&fields, command)?;
        let source_manifest = inputs::manifest(&source, &includes)?;
        let mut input_manifest = modules::manifest(&modules, source_manifest)?;
        prtf::manifest(report_config.as_ref(), &mut input_manifest)?;
        records::manifest(record_config.as_ref(), &mut input_manifest)?;
        cobol_records::manifest(cobol_record_config.as_ref(), &mut input_manifest)?;
        if let Some(descriptor) = &rpg_descriptor {
            let manifest = input_manifest
                .as_mut()
                .ok_or_else(|| invalid("Missing RPG source provenance"))?;
            manifest.push_str(&format!(
                "rpg_entry_schema=L400RPGARGV1\nrpg_entry_sha256={}\nrpg_source_format={}\n",
                crate::spool::digest(descriptor.manifest().as_bytes()),
                descriptor.profile
            ));
            if report_config.is_none() && record_config.is_none() {
                manifest.push_str(&format!(
                    "rpg_debug_schema={}\n",
                    l400_rpg_frontend::native::inspection::PROTOCOL,
                ));
            }
        }
        if let Some(entry) = &module_entry {
            let manifest = input_manifest
                .as_mut()
                .ok_or_else(|| invalid("Missing CL source provenance"))?;
            manifest.push_str(&format!(
                "module_origin=CRTCLMOD\nmodule_abi={}\nmodule_entry={entry}\n",
                crate::compiler::CL_MODULE_ABI
            ));
        }
        if command == "CRTCBLMOD" {
            input_manifest
                .as_mut()
                .ok_or_else(|| invalid("Missing COBOL source provenance"))?
                .push_str(&format!(
                    "module_origin=CRTCBLMOD\nmodule_abi={}\nmodule_format={format}\n",
                    crate::compiler::COBOL_MODULE_ABI
                ));
        }
        if let Some(prefix) = &sql_prefix {
            input_manifest
                .as_mut()
                .ok_or_else(|| invalid("Missing COBSQL2 source provenance"))?
                .push_str(&format!(
                    "{}_sql_profile=COBSQL2\n{}_sql_prefix={prefix}\n",
                    if module_output { "module" } else { "program" },
                    if module_output { "module" } else { "program" }
                ));
        }
        let listing = match fields
            .get("OUTPUT")
            .map_or("*NONE", String::as_str)
            .to_ascii_uppercase()
            .as_str()
        {
            "*NONE" if !fields.contains_key("OUTQ") => None,
            "*PRINT" => Some(
                session
                    .messages
                    .as_ref()
                    .ok_or_else(|| invalid("Spool manager unavailable"))?
                    .prepare_compilation_listing(session, required("OUTQ")?)?,
            ),
            _ => {
                return Err(invalid(
                    "OUTPUT requires *NONE or *PRINT with explicit OUTQ; OUTQ requires *PRINT",
                ));
            }
        };
        let mut compile_inputs = CompileInputs::program(&source.content, &includes, &format);
        compile_inputs.group = session.worker_group()?;
        compile_inputs.sql_prefix = sql_prefix.as_deref();
        compile_inputs.report_config = report_config.as_ref().map(|s| s.bytes.as_slice());
        compile_inputs.record_config = record_config
            .as_ref()
            .map(|s| s.bytes.as_slice())
            .or_else(|| cobol_record_config.as_ref().map(|s| s.bytes()));
        compile_inputs.rpg = rpg_descriptor.as_ref();
        compile_inputs.module = module_output;
        compile_inputs.module_entry = module_entry.as_deref();
        compile_inputs.modules = &modules;
        let outcome = if parameter_cl {
            crate::compiler::cl_dynamic::artifact::encode(&source.content)
                .map(|bytes| (bytes, String::new()))
                .map_err(|e| invalid(format!("CL parameter source: {e:?}")))
        } else if integrated_cl {
            crate::compiler::cl_plan::Plan::artifact(&source.content)
                .map(|bytes| (bytes, String::new()))
                .map_err(invalid)
        } else {
            self.run(
                tool.expect("native compiler checked above"),
                extension,
                compile_inputs,
                peer,
                Duration::from_secs(30),
            )
        };
        let aliases: Vec<_> = std::iter::once(format!("source.{extension}"))
            .chain(includes.iter().map(|s| format!("includes/{}", s.name)))
            .collect();
        let sources: Vec<_> = std::iter::once(&source)
            .chain(includes.iter())
            .zip(&aliases)
            .map(|(s, alias)| crate::compiler::diagnostics::Source {
                alias,
                reference: &s.reference,
                file_id: &s.file_id,
                content: &s.content,
            })
            .collect();
        let diagnostic_text = match &outcome {
            Ok((_, diagnostics)) => diagnostics.clone(),
            Err(error) => error.to_string(),
        };
        let locations = crate::compiler::diagnostics::parse(extension, &diagnostic_text, &sources);
        if !locations.is_empty() {
            // New navigation records require current access and the exact snapshots;
            // compiler text does not grant permission to open a source member.
            super::command_catalog::authorize_compiled(session, command)?;
            inputs::revalidate(&fields, command, &source, &includes)?;
            prtf::revalidate(&fields, command, report_config.as_ref())?;
            if cobol_record_config.is_none() {
                records::revalidate(&fields, command, record_config.as_ref())?;
            }
            cobol_records::revalidate(session, &fields, command, cobol_record_config.as_ref())?;
            *reported = locations;
        }
        if crate::cancellation::requested() {
            return Err(invalid("Compilation cancelled"));
        }
        if outcome.is_ok() {
            super::command_catalog::authorize_compiled(session, command)?;
            modules::revalidate(&fields, command, &modules)?;
            inputs::revalidate(&fields, command, &source, &includes)?;
            prtf::revalidate(&fields, command, report_config.as_ref())?;
            if cobol_record_config.is_none() {
                records::revalidate(&fields, command, record_config.as_ref())?;
            }
            cobol_records::revalidate(session, &fields, command, cobol_record_config.as_ref())?;
            super::catalog::library_authority(library, L400Authority::Change).map_err(invalid)?;
            if let Some(previous) = previous_generation {
                let current = fs::symlink_metadata(&target)?;
                if !current.is_file()
                    || current.nlink() != 1
                    || (
                        current.dev(),
                        current.ino(),
                        super::filesystem::object_id(&target)?,
                    ) != previous
                    || object::describe_object(&target).map_err(invalid)?.objtype != object_type
                    || !crate::auth::check_authority_for_identity(
                        &target,
                        &session.context.identity,
                        L400Authority::All,
                    )
                    .map_err(invalid)?
                {
                    return Err(invalid(
                        "Replacement target identity or authority changed before publication",
                    ));
                }
            }
        }
        self.lease.check_root(&session.context.root)?;
        let listing_reference = if let Some(listing) = listing {
            let content = listing::render(
                command,
                required(target_key)?,
                &source.reference,
                input_manifest.as_deref(),
                &source.content,
                &format,
                &outcome,
            );
            listing.admit(session, &content).map_err(|error| invalid(format!(
                "Compiler listing admission failed: {error}; program publication was not attempted; listing persistence may be uncertain"
            )))?
        } else {
            String::new()
        };
        let (program, diagnostics) =
            outcome.map_err(|error| invalid(format!("{error}\n{listing_reference}")))?;
        if crate::cancellation::requested() {
            return Err(invalid(format!(
                "Compilation cancelled before publication\n{listing_reference}"
            )));
        }
        self.lease.check_root(&session.context.root)?;
        super::filesystem::publish_program(
            &root,
            &target,
            &program,
            replacing,
            &super::filesystem::ProgramMetadata {
                object_type,
                attribute,
                text,
                compiler,
                source: &source.reference,
                command,
                inputs: input_manifest.as_deref(),
            },
        )
        .map_err(|error| {
            invalid(format!(
                "Program publication failed: {error}\n{listing_reference}"
            ))
        })?;
        self.lease.check_root(&session.context.root).map_err(|error| invalid(format!(
            "Lifetime validation after publication failed; catalog effects may have occurred: {error}"
        )))?;
        Ok(format!(
            "{} created: {}\n{}\n{}",
            if module_output { "Module" } else { "Program" },
            required(target_key)?,
            diagnostics,
            listing_reference
        ))
    }

    fn run(
        &self,
        tool: &Path,
        extension: &str,
        inputs: CompileInputs<'_>,
        peer: PeerCredentials,
        timeout: Duration,
    ) -> io::Result<(Vec<u8>, String)> {
        self.lease.check()?;
        let CompileInputs {
            group,
            source,
            includes,
            modules,
            format,
            module,
            module_entry,
            rpg,
            sql_prefix,
            report_config,
            record_config,
        } = inputs;
        let daemon_uid = unsafe { libc::geteuid() };
        if daemon_uid != 0 && peer.uid != daemon_uid {
            return Err(invalid(
                "Unprivileged service cannot compile for another UID",
            ));
        }
        let (uid, gid) = if peer.uid == 0 {
            crate::identity::named_account("nobody")?
                .filter(|(uid, _)| *uid != 0)
                .ok_or_else(|| {
                    invalid(
                        "An unprivileged nobody account is required for administrative compilation",
                    )
                })?
        } else {
            (peer.uid, peer.gid)
        };
        // The outer directory is never writable by a compiler. Retain an open
        // inner directory descriptor so replacing its pathname cannot redirect collection.
        let outer = tempfile::Builder::new()
            .prefix("l400-compile-")
            .tempdir_in("/tmp")?;
        fs::set_permissions(outer.path(), fs::Permissions::from_mode(0o711))?;
        let work = outer.path().join("work");
        fs::create_dir(&work)?;
        fs::set_permissions(&work, fs::Permissions::from_mode(0o700))?;
        let directory = File::open(&work)?;
        let input_name = format!("source.{extension}");
        let mut input = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(work.join(&input_name))?;
        input.write_all(source.as_bytes())?;
        if daemon_uid == 0 {
            for fd in [input.as_raw_fd(), directory.as_raw_fd()] {
                if unsafe { libc::fchown(fd, uid, gid) } != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        drop(input);
        if let Some(descriptor) = rpg {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(work.join(crate::compiler::rpg::BINDINGS_FILE))?;
            descriptor.validate().map_err(invalid)?;
            file.write_all(descriptor.manifest().as_bytes())?;
            if daemon_uid == 0 && unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }

        if let Some(config) = report_config {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(work.join("report.json"))?;
            file.write_all(config)?;
            if daemon_uid == 0 && unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }

        if let Some(config) = record_config {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(work.join("records.json"))?;
            file.write_all(config)?;
            if daemon_uid == 0 && unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }

        if !includes.is_empty() {
            let path = work.join("includes");
            fs::create_dir(&path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
            let folder = File::open(&path)?;
            for member in includes {
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(path.join(&member.name))?;
                file.write_all(member.content.as_bytes())?;
                if daemon_uid == 0 && unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            if daemon_uid == 0 && unsafe { libc::fchown(folder.as_raw_fd(), uid, gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        if !modules.is_empty() {
            let path = work.join("modules");
            fs::create_dir(&path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
            for (index, module) in modules.iter().enumerate() {
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(path.join(format!("{index}.o")))?;
                file.write_all(&module.bytes)?;
                if daemon_uid == 0 && unsafe { libc::fchown(file.as_raw_fd(), uid, gid) } != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            let directory = File::open(&path)?;
            if daemon_uid == 0 && unsafe { libc::fchown(directory.as_raw_fd(), uid, gid) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let log_path = outer.path().join("diagnostics");
        let log = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&log_path)?;
        let mut process = Command::new(tool);
        process
            .current_dir(&work)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .env("HOME", &work)
            .env("TMPDIR", &work)
            .env("L400_LIB_PATH", &self.library_directory)
            .env(crate::compiler::ARTIFACT_ONLY_ENV, "1")
            .args(["--input", &input_name, "--output", "program"])
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .process_group(0);
        process.args(crate::compiler::cobol_sql::arguments(sql_prefix).map_err(invalid)?);
        if report_config.is_some() {
            process.args(["--prtf-config", "report.json"]);
        }
        if record_config.is_some() {
            process.args(["--record-config", "records.json"]);
        }
        if rpg.is_some() {
            let config = self
                .rpg
                .as_ref()
                .ok_or_else(|| invalid("RPG compiler not configured"))?;
            process.args(config.arguments());
            if report_config.is_none() && record_config.is_none() {
                process.args([
                    "--job-debug",
                    l400_rpg_frontend::native::inspection::PROTOCOL,
                ]);
            }
        }
        if !includes.is_empty() {
            process.args(["--include", "includes"]);
        }
        if module {
            process.arg("--module");
        }
        if let Some(entry) = module_entry {
            process.args(["--entry", entry]);
        }
        for index in 0..modules.len() {
            process.arg("--link").arg(format!("modules/{index}.o"));
        }
        if extension == "cob" {
            process.args([
                "--source-format",
                if format == "*FIXED" { "fixed" } else { "free" },
            ]);
        }
        super::job_cgroup::attach(&mut process, group)?;
        // Only async-signal-safe syscalls in the forked child; never change the
        // credentials, environment, or limits of a service thread.
        unsafe {
            process.pre_exec(move || {
                if libc::syscall(
                    libc::SYS_close_range,
                    3u32,
                    u32::MAX,
                    libc::CLOSE_RANGE_CLOEXEC,
                ) != 0
                    || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                {
                    return Err(io::Error::last_os_error());
                }
                for (resource, maximum) in [
                    (libc::RLIMIT_CORE, 0),
                    (libc::RLIMIT_CPU, 20),
                    (libc::RLIMIT_AS, 2 * 1024 * 1024 * 1024),
                    (libc::RLIMIT_FSIZE, MAX_PROGRAM),
                    (libc::RLIMIT_NOFILE, 128),
                ] {
                    let limit = libc::rlimit {
                        rlim_cur: maximum,
                        rlim_max: maximum,
                    };
                    if libc::setrlimit(resource, &limit) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                if daemon_uid == 0
                    && (libc::setgroups(0, std::ptr::null()) != 0
                        || libc::setresgid(gid, gid, gid) != 0
                        || libc::setresuid(uid, uid, uid) != 0)
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        self.lease.check()?;
        let mut child = process.spawn()?;
        let started = Instant::now();
        let outcome = loop {
            if let Err(error) = self.lease.check() {
                break Err(error);
            }
            if crate::cancellation::requested() || started.elapsed() >= timeout {
                break Err(invalid("Compilation cancelled or exceeded its time limit"));
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => break Err(error),
            }
        };
        // Kill remaining linker/compiler descendants on success, error and cancellation.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.wait();
        let status = outcome?;
        self.lease.check()?;
        let mut bytes = Vec::new();
        File::open(log_path)?
            .take(MAX_DIAGNOSTICS + 1)
            .read_to_end(&mut bytes)?;
        let truncated = bytes.len() > MAX_DIAGNOSTICS as usize;
        bytes.truncate(MAX_DIAGNOSTICS as usize);
        let mut diagnostics: String = String::from_utf8_lossy(&bytes)
            .chars()
            .map(|c| {
                if c.is_control() && !matches!(c, '\n' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        if truncated {
            diagnostics.push_str("\n[Diagnostics truncated]");
        }
        diagnostics = diagnostics.replace(&format!("{}/", work.display()), "");
        if !status.success() {
            return Err(invalid(format!(
                "Compilation failed ({status}):\n{diagnostics}"
            )));
        }
        // Do not follow symlinks, block on FIFOs or import compiler-supplied xattrs.
        let fd = unsafe {
            libc::openat(
                directory.as_raw_fd(),
                c"program".as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let output = unsafe { File::from_raw_fd(fd) };
        let metadata = output.metadata()?;
        let maximum = if module {
            crate::compiler::MAX_NATIVE_MODULE as u64
        } else {
            MAX_PROGRAM
        };
        if !metadata.is_file() || metadata.nlink() != 1 || metadata.len() > maximum {
            return Err(invalid(
                "Compiler output must be a bounded regular single-link file",
            ));
        }
        let mut program = Vec::new();
        output.take(maximum + 1).read_to_end(&mut program)?;
        let valid = if module {
            crate::compiler::native_elf(&program, crate::compiler::NativeArtifact::Module)
        } else {
            program_elf_header(&program)
        };
        if program.len() > maximum as usize || !valid {
            return Err(invalid(
                "Compiler did not produce a supported ELF artifact kind",
            ));
        }
        Ok((program, diagnostics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(
        script: &str,
    ) -> (
        tempfile::TempDir,
        PathBuf,
        Toolchain,
        PeerCredentials,
        super::super::lifetime::Owner,
    ) {
        let directory = tempfile::tempdir().unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o755)).unwrap();
        let tool = directory.path().join("compiler");
        fs::write(&tool, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let owner = super::super::lifetime::Owner::acquire(directory.path()).unwrap();
        let config = Toolchain {
            library_directory: directory.path().into(),
            c: Some(tool.clone()),
            cl: None,
            cobol: None,
            rpg: None,
            lease: owner.lease().unwrap(),
        };
        let peer = PeerCredentials {
            uid: unsafe { libc::geteuid() },
            gid: unsafe { libc::getegid() },
            pid: std::process::id() as i32,
        };
        (directory, tool, config, peer, owner)
    }

    #[test]
    fn worker_limits_environment_and_closes_inherited_descriptors() {
        let file = File::open("/dev/null").unwrap();
        let fd = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD, 100) };
        assert!(fd >= 100);
        let _inherited = unsafe { File::from_raw_fd(fd) };
        let (_directory, tool, config, peer, _owner) = fixture(&format!(
            "test -z \"${{L400_RUNTIME_SOCKET-}}${{LD_PRELOAD-}}${{PGPASSWORD-}}\"\n\
             test \"$(id -u)\" != 0\n\
             test \"$(awk '/NoNewPrivs:/ {{print $2}}' /proc/self/status)\" = 1\n\
             test \"$(ulimit -c)\" = 0\n\
             test ! -e /proc/self/fd/{fd}\n\
             test \"$(cat source.c)\" = contents\n\
             test \"$L400_TOOLCHAIN_ARTIFACT_ONLY\" = 1\n\
             cp /bin/true program\nprintf '\x1b[31mdiagnostic\n'"
        ));
        let (program, diagnostics) = config
            .run(
                &tool,
                "c",
                CompileInputs::program("contents", &[], "*FREE"),
                peer,
                Duration::from_secs(5),
            )
            .unwrap();
        assert!(program.starts_with(b"\x7fELF"));
        assert!(!diagnostics.contains('\u{1b}'));
        assert!(diagnostics.contains("diagnostic"));
    }

    #[test]
    fn rejects_failed_missing_linked_and_non_elf_results() {
        for script in [
            "echo syntax-error >&2; exit 2",
            "true",
            "ln -s /bin/true program",
            "mkfifo program",
            "printf invalid > program",
            "cp /bin/true program; ln program alias",
        ] {
            let (_directory, tool, config, peer, _owner) = fixture(script);
            assert!(
                config
                    .run(
                        &tool,
                        "c",
                        CompileInputs::program("", &[], "*FREE"),
                        peer,
                        Duration::from_secs(5)
                    )
                    .is_err(),
                "{script}"
            );
        }
    }

    #[test]
    fn cancels_process_group_and_bounds_diagnostics() {
        let (_directory, tool, config, peer, _owner) = fixture("sleep 20 & wait");
        let start = Instant::now();
        assert!(
            config
                .run(
                    &tool,
                    "c",
                    CompileInputs::program("", &[], "*FREE"),
                    peer,
                    Duration::from_millis(100)
                )
                .unwrap_err()
                .to_string()
                .contains("time limit")
        );
        assert!(start.elapsed() < Duration::from_secs(3));
        crate::cancellation::scope(
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
            || {
                assert!(
                    config
                        .run(
                            &tool,
                            "c",
                            CompileInputs::program("", &[], "*FREE"),
                            peer,
                            Duration::from_secs(5)
                        )
                        .is_err()
                );
            },
        );
        let (_directory, tool, config, peer, _owner) =
            fixture("head -c 200000 /dev/zero; cp /bin/true program");
        let (_, diagnostics) = config
            .run(
                &tool,
                "c",
                CompileInputs::program("", &[], "*FREE"),
                peer,
                Duration::from_secs(5),
            )
            .unwrap();
        assert!(diagnostics.ends_with("[Diagnostics truncated]"));
        assert!(diagnostics.len() < 132000);
    }

    #[test]
    fn config_rejects_writable_symlink_and_unknown_fields() {
        let temp = tempfile::tempdir().unwrap();
        let owner = super::super::lifetime::Owner::acquire(temp.path()).unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(Toolchain::load(&path, &owner).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&path, temp.path().join("link")).unwrap();
        assert!(Toolchain::load(&temp.path().join("link"), &owner).is_err());
        fs::write(&path, r#"{"library_directory":"/", "unexpected":true}"#).unwrap();
        assert!(Toolchain::load(&path, &owner).is_err());
    }
}

#[cfg(test)]
mod lifetime_tests;
