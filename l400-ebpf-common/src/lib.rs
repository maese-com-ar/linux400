#![no_std]

pub mod policy;

// Shared types between kernel and user space

/// Kernel policy contract; attachment does not certify the installed platform.
pub const L400_POLICY_VERSION: &str = "v2.9";
pub const L400_POLICY_HOOKS: &str = "file_open,bprm_creds_from_file,inode_setxattr,inode_removexattr,inode_unlink,inode_rmdir,inode_rename,path_link,path_mkdir,inode_create,inode_symlink,inode_mknod,inode_post_removexattr,file_permission,file_receive,file_truncate,mmap_file,file_free_security,inode_post_setxattr,file_ioctl,file_ioctl_compat,file_lock,inode_setattr,inode_free_security,inode_getxattr";
pub const POLICY_CONFIG_WORDS: usize = 11;
pub const POLICY_KNOWN_GAPS: &str =
    "namespace-unclassified-restricted,installed-policy-unqualified";
pub const INSTALLED_PENDING: &str = "installed-service-lease-required";

pub const STAT_OPEN_ALLOWED: u32 = 0;
pub const STAT_DENIED_INVALID_TAG: u32 = 1;
pub const STAT_EXEC_ALLOWED_NATIVE: u32 = 2;
pub const STAT_EXEC_ALLOWED_PGM: u32 = 3;
pub const STAT_EXEC_DENIED_WRONG_TYPE: u32 = 4;
pub const STAT_EXEC_DECISION_MISSING: u32 = 5;
pub const STAT_EXEC_CHECK_ALLOWED: u32 = 6;
pub const STAT_EXEC_CHECK_DENIED: u32 = 7;
pub const STAT_EXEC_DENIED_INVALID_FORMAT: u32 = 8;
pub const STAT_EXEC_DENIED_EXCLUDE: u32 = 9;
pub const STAT_EXEC_ALLOWED_OWNER: u32 = 10;
pub const STAT_EXEC_ALLOWED_USER_AUTH: u32 = 11;
pub const STAT_OPEN_DENIED_EXCLUDE: u32 = 12;
pub const STAT_OPEN_ALLOWED_OWNER: u32 = 13;
pub const STAT_OPEN_ALLOWED_USER_AUTH: u32 = 14;
pub const STAT_OBJTYPE_BASE: u32 = 16;
pub const STAT_METADATA_DENIED: u32 = 40;
pub const STAT_NAMESPACE_DENIED: u32 = 41;

#[derive(Copy, Clone)]
pub struct L400ObjType {
    pub prefix: [u8; 4],
    pub name: &'static str,
}

/// V1 definitive object types - aligned with runtime and eBPF enforcement
pub const VALID_OBJ_TYPES: &[L400ObjType] = &[
    L400ObjType {
        prefix: *b"*PGM",
        name: "*PGM",
    },
    L400ObjType {
        prefix: *b"*FIL",
        name: "*FILE",
    },
    L400ObjType {
        prefix: *b"*USR",
        name: "*USRPRF",
    },
    L400ObjType {
        prefix: *b"*LIB",
        name: "*LIB",
    },
    L400ObjType {
        prefix: *b"*DTA",
        name: "*DTAQ",
    },
    L400ObjType {
        prefix: *b"*CMD",
        name: "*CMD",
    },
    L400ObjType {
        prefix: *b"*SRV",
        name: "*SRVPGM",
    },
    L400ObjType {
        prefix: *b"*OUT",
        name: "*OUTQ",
    },
    L400ObjType {
        prefix: *b"*JOB",
        name: "*JOBQ",
    },
    L400ObjType {
        prefix: *b"*SPL",
        name: "*SPLF",
    },
    L400ObjType {
        prefix: *b"*AUT",
        name: "*AUTL",
    },
    L400ObjType {
        prefix: *b"*SAV",
        name: "*SAVF",
    },
    L400ObjType {
        prefix: *b"*MSG",
        name: "*MSGQ",
    },
    L400ObjType {
        prefix: *b"*SBS",
        name: "*SBSD",
    },
    L400ObjType {
        prefix: *b"*DTA",
        name: "*DTAARA",
    },
    L400ObjType {
        prefix: *b"*JOB",
        name: "*JOBD",
    },
    L400ObjType {
        prefix: *b"*CLS",
        name: "*CLS",
    },
    L400ObjType {
        prefix: *b"*RTG",
        name: "*RTGE",
    },
    L400ObjType {
        prefix: *b"*MSG",
        name: "*MSGF",
    },
    L400ObjType {
        prefix: *b"*MOD",
        name: "*MODULE",
    },
    L400ObjType {
        prefix: *b"*MEN",
        name: "*MENU",
    },
];
