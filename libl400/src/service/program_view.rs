//! Authenticated static build records; never look up or adopt live dependencies.
use super::{Request, Response, ResultTable, Session};
use crate::auth::{L400Authority, check_authority_for_identity};
use sha2::Digest;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
};
use xattr::FileExt;
mod manifest;
fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
fn stable(m: &fs::Metadata) -> (u64, u64, u32, u32, u32, u64, u64, i64, i64, i64, i64) {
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
}
fn allowed(session: &Session, path: &Path, authority: L400Authority) -> io::Result<()> {
    if !check_authority_for_identity(path, &session.context.identity, authority).map_err(invalid)? {
        return Err(invalid("Authority insufficient for program build record"));
    }
    Ok(())
}
fn object_id(file: &File) -> io::Result<Vec<u8>> {
    file.get_xattr(crate::object::L400_ID_ATTR)?
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id.iter().all(|b| b.is_ascii_graphic() && *b != b'=')
        })
        .ok_or_else(|| invalid("Program catalog identity missing or invalid"))
}

pub(crate) fn verify_rpg_constructor(text: &str, size: u64, checksum: &str) -> io::Result<()> {
    if manifest::parse(text, size, checksum)?.toolchain != "rpg400c" {
        return Err(invalid("Invalid RPG toolchain"));
    }
    Ok(())
}
/// Only a catalog compilation with captured inputs may use the retained SQL
/// broker. Validate the bytes actually sealed for execution, not another path.
pub(super) fn verify_broker_image(file: &File, bytes: &[u8]) -> io::Result<()> {
    broker_source(file, bytes).map(drop)
}

pub(super) struct DebugSource {
    pub reference: String,
    pub file_id: String,
    pub digest: String,
}

/// Expose a debug source only for a compiler that accepted the statement
/// instrumentation contract on these exact bytes.
pub(super) fn broker_source(file: &File, bytes: &[u8]) -> io::Result<Option<DebugSource>> {
    object_id(file)?;
    if !super::compile::program_elf_header(bytes) {
        return Err(invalid(
            "Resource job cannot enter legacy ELF/second SQL context",
        ));
    }
    let raw = file
        .get_xattr(crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?
        .ok_or_else(|| invalid("Missing native broker constructor"))?;
    let record = manifest::parse(
        std::str::from_utf8(&raw).map_err(invalid)?,
        bytes.len() as u64,
        &crate::spool::digest(bytes),
    )?;
    let attribute = file.get_xattr(crate::object::L400_OBJATTR_ATTR)?;
    if record.sources.is_empty()
        || !matches!(
            (record.toolchain.as_str(), attribute.as_deref()),
            ("clc", Some(b"CL"))
                | ("c400c", Some(b"C"))
                | ("cob400c", Some(b"CBL"))
                | ("rpg400c", Some(b"RPGLE"))
        )
    {
        return Err(invalid(
            "Retained SQL requires a catalog-compiled native program",
        ));
    }
    if !record.instrumented {
        return Ok(None);
    }
    let [row] = record.sources.as_slice() else {
        return Err(invalid("Expected one RPG source member"));
    };
    let [Some(index), Some(reference), Some(file_id), Some(digest)] = row.as_slice() else {
        return Err(invalid("Missing RPG source identity"));
    };
    if index != "0" {
        return Err(invalid("Missing primary RPG source"));
    }
    Ok(Some(DebugSource {
        reference: reference.clone(),
        file_id: file_id.clone(),
        digest: digest.clone(),
    }))
}

pub(super) fn command(session: &Session, request: &Request) -> io::Result<Response> {
    super::command_catalog::authorize_compiled(session, "DSPPGM")?;
    crate::cl::validate_arguments(&request.arguments).map_err(invalid)?;
    let fields = crate::cl::parse_fields(&request.arguments.join(" ")).map_err(invalid)?;
    if fields
        .keys()
        .any(|k| !["PGM", "DETAIL"].contains(&k.as_str()))
        || !fields
            .get("DETAIL")
            .map_or("*BINDING", String::as_str)
            .eq_ignore_ascii_case("*BINDING")
    {
        return Err(invalid("DSPPGM supports DETAIL(*BINDING) only"));
    }
    let reference = fields
        .get("PGM")
        .ok_or_else(|| invalid("PGM is required"))?
        .to_ascii_uppercase();
    let (library, name) = reference
        .split_once('/')
        .ok_or_else(|| invalid("DSPPGM requires explicit LIB/PGM"))?;
    for value in [library, name] {
        crate::object::validate_object_name(value).map_err(invalid)?;
    }
    let library_path = session.context.root.join(library);
    let path = library_path.join(name);
    let folder = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&library_path)?;
    let library_before = folder.metadata()?;
    allowed(session, &library_path, L400Authority::Use)?;
    if folder.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
        return Err(invalid("Program library type mismatch"));
    }
    let cname = std::ffi::CString::new(name).map_err(invalid)?;
    let fd = unsafe {
        libc::openat(
            folder.as_raw_fd(),
            cname.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let before = file.metadata()?;
    if !before.is_file()
        || before.nlink() != 1
        || before.mode() & 0o6000 != 0
        || !(1..=super::compile::MAX_PROGRAM).contains(&before.len())
    {
        return Err(invalid(
            "Program must be bounded regular single-link non-setid file",
        ));
    }
    allowed(session, &path, L400Authority::All)?;
    if file.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*PGM") {
        return Err(invalid("DSPPGM requires a catalog PGM"));
    }
    let id = object_id(&file)?;
    let attribute = file
        .get_xattr("user.l400.objattr")?
        .ok_or_else(|| invalid("Missing program attribute"))?;
    if attribute == crate::compiler::cl_plan::ATTRIBUTE.as_bytes()
        || attribute == crate::compiler::cl_dynamic::artifact::ATTRIBUTE.as_bytes()
    {
        let parameterized =
            attribute == crate::compiler::cl_dynamic::artifact::ATTRIBUTE.as_bytes();
        let format = if parameterized {
            crate::compiler::cl_dynamic::artifact::ATTRIBUTE
        } else {
            crate::compiler::cl_plan::ATTRIBUTE
        };
        let bytes = super::service_program::capture(session, &path, "*PGM", format)?;
        if parameterized {
            crate::compiler::cl_dynamic::artifact::decode(&bytes)
                .map_err(|e| invalid(format!("CL parameter artifact: {e:?}")))?;
        } else {
            crate::compiler::cl_plan::Plan::decode(&bytes).map_err(invalid)?;
        }
        crate::storage::verify_toolchain_manifest(&path).map_err(invalid)?;
        if super::filesystem::object_id(&path)?.as_bytes() != id {
            return Err(invalid("CL job program identity changed"));
        }
        super::command_catalog::authorize_compiled(session, "DSPPGM")?;
        return Ok(Response {
            tables: vec![ResultTable {
                columns: ["PGM", "OBJID", "CONTEXT", "ARTIFACT_SHA256"]
                    .map(String::from)
                    .to_vec(),
                rows: vec![vec![
                    Some(reference),
                    Some(String::from_utf8(id).map_err(invalid)?),
                    Some(
                        if parameterized {
                            "CLJOB2; authenticated Resource caller frame only; wire CALL disabled"
                        } else {
                            "CLJOB1; same caller job, closed literal commands"
                        }
                        .into(),
                    ),
                    Some(crate::spool::digest(&bytes)),
                ]],
            }],
            ..Response::status("CPF0000", "Integrated CL build record; no execution")
        });
    }
    if attribute == super::own_services::ATTRIBUTE.as_bytes() {
        let bytes = super::service_program::capture(
            session,
            &path,
            "*PGM",
            super::own_services::ATTRIBUTE,
        )?;
        if super::filesystem::object_id(&path)?.as_bytes() != id {
            return Err(invalid("Resource program identity changed"));
        }
        let p = super::own_services::Program::decode(&bytes).map_err(invalid)?;
        return Ok(Response {
            tables: vec![ResultTable {
                columns: [
                    "PGM",
                    "OBJID",
                    "CONTEXT",
                    "SRVPGM",
                    "SRVPGM_OBJID",
                    "ARTIFACT_SHA256",
                    "EXPORT",
                    "SIGNATURE",
                    "WORK",
                    "CALLS",
                    "DEPTH",
                ]
                .map(String::from)
                .to_vec(),
                rows: vec![vec![
                    Some(reference),
                    Some(String::from_utf8(id).map_err(invalid)?),
                    Some("resource3 metadata; no live adoption".into()),
                    Some(p.root.service),
                    Some(p.root.object_id),
                    Some(p.root.artifact_sha256),
                    Some(p.root.export.name.clone()),
                    Some(p.root.export.signature().map_err(invalid)?),
                    Some(p.work.to_string()),
                    Some(p.calls.to_string()),
                    Some(p.depth.to_string()),
                ]],
            }],
            ..Response::status(
                "CPF0000",
                "Resource application binding metadata; no native execution",
            )
        });
    }
    if !matches!(
        attribute.as_slice(),
        b"C" | b"CL" | b"CBL" | b"ELF" | b"RPGLE"
    ) {
        return Err(invalid("Unsupported compiled program attribute"));
    }
    let raw = file
        .get_xattr(crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR)?
        .ok_or_else(|| invalid("Program constructor record missing; no repair attempted"))?;
    if raw.len() > 8192 {
        return Err(invalid("Program constructor exceeds 8192 bytes"));
    }
    let text = std::str::from_utf8(&raw).map_err(invalid)?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header)?;
    if !super::compile::program_elf_header(&header) {
        return Err(invalid("Unsupported program ELF header"));
    }
    let mut sha = sha2::Sha256::new();
    sha.update(header);
    let mut size = 64u64;
    let mut buffer = [0u8; 65536];
    loop {
        if crate::cancellation::requested() {
            return Err(invalid("Program inspection cancelled"));
        }
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > super::compile::MAX_PROGRAM {
            return Err(invalid("Program grew past inspection limit"));
        }
        sha.update(&buffer[..count]);
    }
    let checksum = sha
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let record = manifest::parse(text, size, &checksum)?;
    let toolchain_attribute = match record.toolchain.as_str() {
        "c400c" => b"C".as_slice(),
        "clc" => b"CL".as_slice(),
        "cob400c" => b"CBL".as_slice(),
        "rpg400c" => b"RPGLE".as_slice(),
        _ => return Err(invalid("Unsupported compiler")),
    };
    let legacy_cobol = record.toolchain == "cob400c" && attribute == b"ELF";
    if attribute != toolchain_attribute && !legacy_cobol {
        return Err(invalid("Program attribute/constructor mismatch"));
    }
    super::command_catalog::authorize_compiled(session, "DSPPGM")?;
    allowed(session, &library_path, L400Authority::Use)?;
    allowed(session, &path, L400Authority::All)?;
    if size != before.len()
        || stable(&before) != stable(&file.metadata()?)
        || stable(&before) != stable(&fs::symlink_metadata(&path)?)
        || stable(&library_before) != stable(&folder.metadata()?)
        || stable(&library_before) != stable(&fs::symlink_metadata(&library_path)?)
        || object_id(&file)? != id
    {
        return Err(invalid("Program or library changed during inspection"));
    }
    let header = ResultTable {
        columns: [
            "LIBRARY",
            "PROGRAM",
            "OBJECT_ID",
            "ATTRIBUTE",
            "BYTES",
            "CURRENT_SHA256",
            "TOOLCHAIN",
            "TOOLCHAIN_VERSION",
            "RECORD_SCOPE",
            "INPUT_COUNT",
            "MODULE_COUNT",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
        rows: vec![
            vec![
                library.into(),
                name.into(),
                String::from_utf8(id).map_err(invalid)?,
                String::from_utf8(attribute).map_err(invalid)?,
                size.to_string(),
                checksum,
                record.toolchain,
                record.version,
                "STATIC_CAPTURED_NOT_RESOLVED".into(),
                record.sources.len().to_string(),
                record.modules.len().to_string(),
            ]
            .into_iter()
            .map(Some)
            .collect(),
        ],
    };
    let sources = ResultTable {
        columns: ["INDEX", "SOURCE", "FILE_ID", "SOURCE_SHA256"]
            .into_iter()
            .map(String::from)
            .collect(),
        rows: record.sources,
    };
    let modules = ResultTable {
        columns: [
            "INDEX",
            "SCOPE",
            "OBJECT",
            "OBJECT_ID",
            "BYTES",
            "SHA256",
            "ABI",
            "ENTRY",
            "DESCRIPTOR_SHA256",
        ]
        .into_iter()
        .map(String::from)
        .collect(),
        rows: record.modules,
    };
    let tables = vec![header, sources, modules];
    let message = tables
        .iter()
        .map(ResultTable::display)
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Response {
        version: super::PROTOCOL_VERSION,
        code: "CPF0000".into(),
        message,
        tables: if request.structured { tables } else { vec![] },
        session: Some(session.info()),
    })
}

#[cfg(test)]
mod broker_tests {
    use super::*;
    use crate::object::{L400_ID_ATTR, L400_OBJATTR_ATTR};
    use crate::storage::L400_TOOLCHAIN_MANIFEST_ATTR;

    #[test]
    fn retained_broker_requires_matching_constructor_captured_inputs_and_bytes() {
        let file = tempfile::tempfile().unwrap();
        let mut bytes = [0_u8; 64];
        bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        bytes[16] = 3;
        let base = format!(
            "manifest_version=1\ntoolchain=c400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=APP/SRC(MAIN)\n",
            crate::spool::digest(&bytes)
        );
        let captured = format!(
            "{base}inputs_version=1\ninput_count=1\ninput_0_source=APP/SRC(MAIN)\ninput_0_file_id=src\ninput_0_sha256={}\n",
            "b".repeat(64)
        );
        file.set_xattr(L400_ID_ATTR, b"id").unwrap();
        file.set_xattr(L400_OBJATTR_ATTR, b"C").unwrap();
        file.set_xattr(L400_TOOLCHAIN_MANIFEST_ATTR, base.as_bytes())
            .unwrap();
        assert!(verify_broker_image(&file, &bytes).is_err());
        file.set_xattr(L400_TOOLCHAIN_MANIFEST_ATTR, captured.as_bytes())
            .unwrap();
        verify_broker_image(&file, &bytes).unwrap();
        bytes[63] = 1;
        assert!(verify_broker_image(&file, &bytes).is_err());
        bytes[63] = 0;
        file.set_xattr(L400_OBJATTR_ATTR, b"CL").unwrap();
        assert!(verify_broker_image(&file, &bytes).is_err());
        file.set_xattr(L400_OBJATTR_ATTR, b"C").unwrap();
        file.remove_xattr(L400_ID_ATTR).unwrap();
        assert!(verify_broker_image(&file, &bytes).is_err());
    }
}
