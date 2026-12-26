pub mod audit;
pub mod auth;
pub mod auth_granular;
pub mod backup;
mod bdb_native;
mod boot_id;
pub mod bootstrap;
mod cancellation;
pub mod cgroup;
pub mod cl;
pub mod cmd;
pub mod compiler;
mod component_backup;
mod context;
pub mod data;
/// Cold typed data-area component snapshots, not a coordinated system save.
pub mod data_area_backup;
pub mod data_commands;
pub mod db;
pub mod dds;
pub mod display_exchange;
pub mod display_transport;
pub mod dtaq;
pub mod embedded_sql;
#[cfg(test)]
mod execution_witness;
pub mod ffi;
pub mod ffi_commands;
mod ffi_result;
pub mod identity;
pub mod journal;
pub mod lam;
pub mod menu;
mod message_parameters;
pub mod messaging;
pub mod object;
pub mod orders;
pub mod persistence;
pub mod postgres;
pub mod ptf;
pub mod report_spool;
pub mod runtime;
pub mod scheduler;
pub mod service;
pub mod spool;
pub mod status;
pub mod storage;
pub mod usrprf;
pub mod util;
pub mod zfs;

pub use audit::{AuditRecord, audit_event, current_l400_user, qhst_path, read_audit_records};
pub use auth::{L400_AUTH_MANIFEST_VERSION, L400Authority, L400Identity, L400Operation};
pub use bootstrap::{BootstrapError, BootstrapReport, bootstrap_l400_root};
pub use cgroup::{
    CgroupError, CgroupParams, WorkloadJob, WorkloadType, assign_to_workload, cleanup_l400_slices,
    create_l400_slices, end_job, get_current_workload, get_workload_params, hold_job,
    is_cgroup_v2_available, job_log_path, kill_job, list_jobs, register_current_job, register_job,
    release_job, remove_job, set_cpu_priority, set_memory_limit, subsystem_description,
    subsystem_descriptions, update_job_status,
};
pub use cmd::{
    COMMAND_METADATA, COMMAND_METADATA_SCHEMA_VERSION, CommandMetadata, CommandParameter,
    command_metadata, format_command_params,
};
pub use db::{
    DEFAULT_PF_MEMBER, DbError, LogicalFile, PfField, PfSchema, PhysicalFile, QueryResult,
    SqlStatementResult, add_pf_member, create_lf, create_lf_filtered, create_pf, list_pf_members,
    read_pf_schema, run_select_query, run_sql_statement, write_pf_schema,
};
pub use dtaq::{DataQueue, DtaqError, crtdtaq};
pub use lam::{
    MemoryTaggingMode, detect_hardware_mode, enable_for_platform, get_space_bits, is_lam_enabled,
    is_tagged_pointer, tag_pointer, untag_pointer, untag_pointer_mut,
};
pub use object::{
    L400Object, ObjectError, SourceMemberInfo, catalog_object, copy_object, create_library,
    create_object, create_object_with_metadata, create_source_member, delete_object,
    describe_object, ensure_library, library_list_from_env, list_libraries, list_members,
    list_objects, lookup_object, member_path, open_object_direct, resolve_l400_root,
    resolve_library_names, resolve_object_path,
};
pub use runtime::{
    LoaderStatus, RuntimeSessionState, RuntimeStatusError, current_session_id,
    default_session_state, l400_run_dir, loader_status_path, read_loader_status,
    read_session_state, runtime_version, session_state_path, write_loader_status,
    write_session_state,
};
pub use status::{
    CPF_CATALOG, CommandStatus, CommandStatusOccurrence, command_status, command_status_occurrence,
    normalize_cpf,
};
pub use storage::{
    L400_BASE_PF_ATTR, L400_DATA_FORMAT_VERSION, L400_DATA_FORMAT_VERSION_ATTR,
    L400_FIELD_SCHEMA_ATTR, L400_KEY_FIELDS_ATTR, L400_OUTQ_DEFAULT_STATUS_ATTR,
    L400_OUTQ_RETENTION_DAYS_ATTR, L400_OUTQ_ROUTING_ATTR, L400_PF_MEMBERS_ATTR,
    L400_RECORD_LEN_ATTR, L400_SPOOL_CREATED_ATTR, L400_SPOOL_FORMTYPE_ATTR, L400_SPOOL_JOB_ATTR,
    L400_SPOOL_OUTQ_ATTR, L400_SPOOL_OWNER_ATTR, L400_SPOOL_PAGES_ATTR, L400_SPOOL_RETAINED_ATTR,
    L400_SPOOL_SIZE_ATTR, L400_SPOOL_STATUS_ATTR, L400_STORAGE_BACKEND_ATTR,
    L400_TOOLCHAIN_MANIFEST_ATTR, L400_TOOLCHAIN_MANIFEST_VERSION, StorageBackend, StorageError,
    build_toolchain_manifest, default_storage_backend, file_checksum, read_storage_backend,
    read_string_attr, read_u32_attr, verify_toolchain_manifest, write_storage_backend,
    write_string_attr, write_toolchain_manifest, write_u32_attr,
};
pub use util::AlignedBuffer;
pub use zfs::{
    ZfsError, get_objtype, path_is_on_zfs, set_objtype, validate_objtype, zfs_dataset_for_path,
    zfs_xattr_mode,
};

#[unsafe(no_mangle)]
pub extern "C" fn init() {
    let _ = enable_for_platform();
}

// Keep process-global environment and fork-inherited flock assertions independent
// of unrelated parallel tests. The child must actually run exactly one test.
#[cfg(test)]
pub(crate) fn isolated_process_test(full_name: &str) -> bool {
    const CHILD: &str = "L400_ISOLATED_PROCESS_TEST";
    if std::env::var(CHILD).as_deref() == Ok(full_name) {
        return false;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", full_name, "--test-threads=1"])
        .env(CHILD, full_name)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    true
}

/// Caller-owned RPG record bridge; never opens a database connection.
pub(crate) mod rpg_records;

/// Generic native RPG record program runtime, inherited caller only.
pub mod rpg_program;

/// Native COBREC1 caller-owned record module adapter.
pub(crate) mod cobol_records;
