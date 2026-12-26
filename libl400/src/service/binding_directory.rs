//! Local immutable binding directory represented as a private *FILE/BNDDIR.
//! Pins service identities/bytes/contracts; never loads code or adopts versions.
use super::{KernelGuard, Response, ResultTable, Session, service_program as catalog};
use crate::{auth::L400Authority, auth_granular::Operation, compiler::service::contract_digest};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io, sync::RwLock};
const ATTR: &str = "BNDDIR";
fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub reference: String,
    pub object_id: String,
    pub artifact_sha256: String,
    pub contract_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    format: String,
    pub entries: Vec<Entry>,
}
impl Manifest {
    pub(super) fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() > 65536 {
            return Err(invalid("Binding directory exceeds 64 KiB"));
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(invalid)?;
        if manifest.bytes()? != bytes {
            return Err(invalid("Noncanonical binding directory"));
        }
        Ok(manifest)
    }
    fn validate(&self) -> io::Result<()> {
        if self.format != "L400BNDDIR1" || self.entries.is_empty() || self.entries.len() > 8 {
            return Err(invalid(
                "Local BNDDIR requires1..8 explicit pinned services",
            ));
        }
        let mut refs = BTreeSet::new();
        for e in &self.entries {
            let (l, n) = e
                .reference
                .split_once('/')
                .ok_or_else(|| invalid("Explicit directory reference required"))?;
            l400_format_file::FileName::new(l, n).map_err(invalid)?;
            if l == "QTEMP"
                || !refs.insert(&e.reference)
                || e.object_id.is_empty()
                || e.object_id.len() > 128
                || !e.object_id.bytes().all(|b| b.is_ascii_graphic())
                || !crate::compiler::rpg_descriptor::sha256_text(&e.artifact_sha256)
                || !crate::compiler::rpg_descriptor::sha256_text(&e.contract_sha256)
            {
                return Err(invalid("Invalid/duplicate binding directory entry"));
            }
        }
        Ok(())
    }
    fn bytes(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        serde_json::to_vec(self).map_err(invalid)
    }
    pub(super) fn digest(&self) -> io::Result<String> {
        Ok(crate::spool::digest(&self.bytes()?))
    }
}
/// Captured immutable directory input for an explicit trusted in-process linker.
/// This carries data/identity only, never approval to load native code.
pub(super) struct Pin {
    pub reference: String,
    pub object_id: String,
    pub bytes_sha256: String,
    pub manifest: Manifest,
}
impl Pin {
    pub(super) fn capture(
        reader: &catalog::Reader<'_>,
        reference: &str,
        digest: &str,
    ) -> io::Result<Self> {
        if !crate::compiler::rpg_descriptor::sha256_text(digest) {
            return Err(invalid("Full binding directory digest required"));
        }
        let reference = reference.to_ascii_uppercase();
        let path = reader.path(&reference)?;
        let before = std::fs::symlink_metadata(&path)?;
        let object_id = super::filesystem::object_id(&path)?;
        let bytes = reader.capture(&path, "*FILE", ATTR)?;
        if bytes.len() > 65536 {
            return Err(invalid("Binding directory exceeds64KiB"));
        }
        let manifest: Manifest = serde_json::from_slice(&bytes).map_err(invalid)?;
        if manifest.digest()? != digest
            || catalog::stamp(&before) != catalog::stamp(&std::fs::symlink_metadata(&path)?)
            || object_id != super::filesystem::object_id(&path)?
        {
            return Err(invalid("Binding directory identity/contract differs"));
        }
        Ok(Self {
            reference,
            object_id,
            bytes_sha256: crate::spool::digest(&bytes),
            manifest,
        })
    }
    pub(super) fn verify(
        &self,
        reader: &catalog::Reader<'_>,
    ) -> Result<(), super::activation::Error> {
        let path = reader.path(&self.reference)?;
        let id = super::filesystem::object_id(&path)?;
        let bytes = reader.capture(&path, "*FILE", ATTR)?;
        if id != self.object_id
            || id != super::filesystem::object_id(&path)?
            || crate::spool::digest(&bytes) != self.bytes_sha256
        {
            return Err(super::activation::Error::VersionChanged);
        }
        Ok(())
    }
}
pub(super) fn handles(command: &str, raw: &str) -> bool {
    matches!(command, "CRTBNDDIR" | "DSPBNDDIR")
        || command == "L400BNDSRV"
            && crate::cl::parse_fields(raw).is_ok_and(|f| f.contains_key("BNDDIR"))
}
fn service(session: &Session, reference: &str) -> io::Result<Entry> {
    let path = catalog::path(session, reference)?;
    let before = std::fs::symlink_metadata(&path)?;
    let object_id = super::filesystem::object_id(&path)?;
    let (_, bytes, construction) = catalog::capture_construction(session, &path, "*SRVPGM")?;
    catalog::allowed(session, &path, L400Authority::Use, Operation::Execute)?;
    if catalog::stamp(&before) != catalog::stamp(&std::fs::symlink_metadata(&path)?)
        || object_id != super::filesystem::object_id(&path)?
    {
        return Err(invalid("Service identity changed during directory capture"));
    }
    Ok(Entry {
        reference: reference.into(),
        object_id,
        artifact_sha256: crate::spool::digest(&bytes),
        contract_sha256: contract_digest(construction.package()?.descriptor())?,
    })
}
pub(super) fn inspect(session: &Session, name: &str, live: bool) -> io::Result<Manifest> {
    let path = catalog::path(session, name)?;
    let bytes = catalog::capture(session, &path, "*FILE", ATTR)?;
    let m = Manifest::decode(&bytes)?;
    if live {
        for e in &m.entries {
            if service(session, &e.reference)? != *e {
                return Err(invalid(
                    "Pinned service identity/bytes/contract changed; directory not adopted",
                ));
            }
        }
    }
    Ok(m)
}
pub(super) fn execute(
    session: &Session,
    command: &str,
    raw: &str,
    lock: &RwLock<()>,
    guard: Option<&KernelGuard>,
) -> io::Result<Response> {
    let tokens = crate::cl::tokenize(raw).map_err(invalid)?;
    if tokens
        .iter()
        .any(|t| crate::cl::named_argument(t).ok().flatten().is_none())
    {
        return Err(invalid("Binding directory requires keyword parameters"));
    }
    let f = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTBNDDIR" => &["BNDDIR", "ENTRY", "TEXT"],
        "DSPBNDDIR" => &["BNDDIR"],
        "L400BNDSRV" => &["BNDDIR", "CONTRACT"],
        _ => return Err(invalid("Unknown binding directory command")),
    };
    if f.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(invalid("Unsupported binding directory parameter"));
    }
    let required = |k: &str| {
        f.get(k)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid(format!("{k} required")))
    };
    let name = required("BNDDIR")?.to_ascii_uppercase();
    let path = catalog::path(session, &name)?;
    let _write = if command == "CRTBNDDIR" {
        Some(lock.try_write().map_err(|_| invalid("Catalog busy"))?)
    } else {
        None
    };
    let _read = if command != "CRTBNDDIR" {
        Some(lock.try_read().map_err(|_| invalid("Catalog busy"))?)
    } else {
        None
    };
    super::command_catalog::authorize_compiled(session, command)?;
    if let Some(g) = guard {
        g.check()?;
    }
    if crate::cancellation::requested() || super::filesystem::pending(&session.context.root)? {
        return Err(invalid("Catalog unavailable"));
    }
    let manifest = if command == "CRTBNDDIR" {
        let refs = required("ENTRY")?
            .split_whitespace()
            .map(str::to_ascii_uppercase)
            .collect::<Vec<_>>();
        if refs.is_empty() || refs.len() > 8 {
            return Err(invalid("ENTRY requires1..8 explicit services"));
        }
        let m = Manifest {
            format: "L400BNDDIR1".into(),
            entries: refs
                .iter()
                .map(|r| service(session, r))
                .collect::<io::Result<_>>()?,
        };
        m.validate()?;
        let library = path.parent().unwrap();
        let lib = catalog::directory(library)?;
        use xattr::FileExt;
        if lib.get_xattr("user.l400.objtype")?.as_deref() != Some(b"*LIB") {
            return Err(invalid("Catalog library required"));
        }
        catalog::allowed(session, library, L400Authority::Change, Operation::Add)?;
        if let Some(db) = session.database.as_ref()
            && db
                .contains_file(
                    library.file_name().unwrap().to_str().unwrap(),
                    path.file_name().unwrap().to_str().unwrap(),
                )
                .map_err(invalid)?
        {
            return Err(invalid("Binding directory name occupied by database file"));
        }
        let text = f
            .get("TEXT")
            .map(String::as_str)
            .unwrap_or("Local pinned static binding directory");
        if text.len() > 256 || text.chars().any(char::is_control) {
            return Err(invalid("Invalid directory text"));
        }
        session.writer_live()?;
        super::command_catalog::authorize_compiled(session, command)?;
        if let Some(g) = guard {
            g.check()?;
        }
        if crate::cancellation::requested() {
            return Err(invalid("Directory creation cancelled"));
        }
        crate::context::with_context(&session.context, || {
            super::filesystem::create_catalog_payload(
                &session.context.root,
                &path,
                "*FILE",
                ATTR,
                text,
                &m.bytes()?,
                command,
            )
        })?;
        m
    } else {
        inspect(session, &name, command == "L400BNDSRV")?
    };
    let digest = manifest.digest()?;
    if command == "L400BNDSRV" && *required("CONTRACT")? != digest {
        return Err(invalid("Complete binding directory contract mismatch"));
    }
    let rows = manifest
        .entries
        .iter()
        .map(|e| {
            vec![
                Some(name.clone()),
                Some(digest.clone()),
                Some(e.reference.clone()),
                Some(e.object_id.clone()),
                Some(e.contract_sha256.clone()),
                Some(e.artifact_sha256.clone()),
            ]
        })
        .collect();
    Ok(Response {
        tables: vec![ResultTable {
            columns: [
                "BNDDIR",
                "DIRECTORY_SHA256",
                "SRVPGM",
                "OBJID",
                "CONTRACT_SHA256",
                "ARTIFACT_SHA256",
            ]
            .map(String::from)
            .to_vec(),
            rows,
        }],
        ..Response::status(
            "CPF0000",
            if command == "L400BNDSRV" {
                "Pinned directory and live services validated; no native activation"
            } else {
                "Local immutable directory snapshot; live validation occurs at bind"
            },
        )
    })
}
