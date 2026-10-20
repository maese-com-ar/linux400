//! Compiler output mode. The authenticated daemon imports only ELF bytes and
//! assigns final catalog metadata itself; temporary compiler xattrs are untrusted.
use std::ffi::OsStr;
pub mod diagnostics;

pub const CL_MODULE_ABI: &str = "l400-cl-text-v1";
/// Describes the configured GnuCOBOL native convention, not a portable ILE ABI.
pub const COBOL_MODULE_ABI: &str = "gnucobol-native";

pub fn cl_module_entry(value: &str) -> Result<String, String> {
    let suffix = value.strip_prefix("L400CL_").unwrap_or("");
    if value.len() > 63
        || !suffix
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_uppercase)
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("Entry must be L400CL_ followed by an uppercase ASCII letter and uppercase letters/digits/underscore, at most 63 bytes".into());
    }
    Ok(value.into())
}

pub const MAX_NATIVE_PROGRAM: u64 = 128 * 1024 * 1024;
pub const MAX_NATIVE_MODULE: usize = 16 * 1024 * 1024;
pub const MAX_NATIVE_MODULES: usize = 8;
pub const MAX_MODULE_INPUT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeArtifact {
    Program,
    Module,
}

/// Native ELF header sanity only. The linker/loader must validate the rest;
/// neither this predicate nor a constructor manifest certifies an ABI/signature.
pub fn native_elf(bytes: &[u8], kind: NativeArtifact) -> bool {
    let machine = if cfg!(target_arch = "x86_64") {
        62
    } else if cfg!(target_arch = "aarch64") {
        183
    } else {
        return false;
    };
    bytes.len() >= 64
        && &bytes[..7] == b"\x7fELF\x02\x01\x01"
        && u16::from_le_bytes([bytes[18], bytes[19]]) == machine
        && u32::from_le_bytes(bytes[20..24].try_into().unwrap()) == 1
        && u16::from_le_bytes([bytes[52], bytes[53]]) == 64
        && match kind {
            NativeArtifact::Program => {
                matches!(u16::from_le_bytes([bytes[16], bytes[17]]), 2 | 3)
            }
            NativeArtifact::Module => u16::from_le_bytes([bytes[16], bytes[17]]) == 1,
        }
}

/// Read a bounded native relocatable without importing file metadata or following
/// its final symlink. The caller separately supplies catalog authority, if any.
pub fn read_native_module(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::{
        fs::OpenOptions,
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let before = file.metadata()?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || before.len() > MAX_NATIVE_MODULE as u64
    {
        return Err(std::io::Error::other(
            "Module must be a bounded regular single-link non-setid file",
        ));
    }
    let mut bytes = Vec::new();
    (&file)
        .take(MAX_NATIVE_MODULE as u64 + 1)
        .read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    let stable = |m: &std::fs::Metadata| {
        (
            m.len(),
            m.mode(),
            m.nlink(),
            m.uid(),
            m.gid(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    if bytes.len() != before.len() as usize
        || stable(&before) != stable(&after)
        || !native_elf(&bytes, NativeArtifact::Module)
    {
        return Err(std::io::Error::other(
            "Module changed or is not a supported native ELF relocatable",
        ));
    }
    Ok(bytes)
}

/// Validate a native standalone compiler output before any catalog metadata is
/// assigned. Header sanity is not a complete ABI, signature or same-UID sandbox.
pub fn open_native_program_output(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    open_native_compiler_output(path, NativeArtifact::Program)
}

/// Validate a native compiler's private output. A module's executable bits are
/// removed by its producer after validation; program outputs must be executable.
pub fn open_native_compiler_output(
    path: &std::path::Path,
    kind: NativeArtifact,
) -> std::io::Result<std::fs::File> {
    use std::{
        fs::OpenOptions,
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    let before = file.metadata()?;
    let maximum = match kind {
        NativeArtifact::Program => MAX_NATIVE_PROGRAM,
        NativeArtifact::Module => MAX_NATIVE_MODULE as u64,
    };
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || (kind == NativeArtifact::Program && before.mode() & 0o100 == 0)
        || !(64..=maximum).contains(&before.len())
    {
        return Err(std::io::Error::other(
            "Compiler output must be a bounded regular single-link non-setid file; programs must be owner-executable",
        ));
    }
    let mut header = [0u8; 64];
    file.read_exact(&mut header)?;
    let stable = |m: &std::fs::Metadata| {
        (
            m.dev(),
            m.ino(),
            m.mode(),
            m.uid(),
            m.gid(),
            m.len(),
            m.nlink(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    if !native_elf(&header, kind) || stable(&before) != stable(&file.metadata()?) {
        return Err(std::io::Error::other(
            "Compiler output changed or is not the required native ELF program/module",
        ));
    }
    Ok(file)
}

pub const ARTIFACT_ONLY_ENV: &str = "L400_TOOLCHAIN_ARTIFACT_ONLY";

fn requested(value: Option<&OsStr>) -> bool {
    value == Some(OsStr::new("1"))
}

/// Explicit per-process output mode, not an authority or authentication token.
/// Standalone compilers retain strict cataloging unless the value is exactly 1.
pub fn artifact_only_requested() -> bool {
    requested(std::env::var_os(ARTIFACT_ONLY_ENV).as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_mode_is_explicit_and_never_inferred_from_invalid_values() {
        assert!(requested(Some(OsStr::new("1"))));
        for value in [
            None,
            Some(""),
            Some("0"),
            Some("true"),
            Some(" 1"),
            Some("1 "),
        ] {
            assert!(!requested(value.map(OsStr::new)));
        }
    }

    #[test]
    fn module_and_program_headers_are_distinct_native_contracts() {
        let mut module = [0u8; 64];
        module[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        module[16..18].copy_from_slice(&1u16.to_le_bytes());
        module[18..20].copy_from_slice(
            &(if cfg!(target_arch = "aarch64") {
                183u16
            } else {
                62u16
            })
            .to_le_bytes(),
        );
        module[20..24].copy_from_slice(&1u32.to_le_bytes());
        module[52..54].copy_from_slice(&64u16.to_le_bytes());
        assert!(native_elf(&module, NativeArtifact::Module));
        assert!(!native_elf(&module, NativeArtifact::Program));
        for length in 0..64 {
            assert!(!native_elf(&module[..length], NativeArtifact::Module));
        }
        for (offset, bad) in [(4, 1), (5, 2), (6, 2), (16, 2), (18, 0), (20, 0), (52, 0)] {
            let mut changed = module;
            changed[offset] = bad;
            assert!(!native_elf(&changed, NativeArtifact::Module), "{offset}");
        }
        for kind in [2u16, 3] {
            module[16..18].copy_from_slice(&kind.to_le_bytes());
            assert!(native_elf(&module, NativeArtifact::Program));
            assert!(!native_elf(&module, NativeArtifact::Module));
        }
    }
}
