//! Existing CRTSRVPGM/DSPSRVPGM/L400BNDSRV route. Publication is metadata only;
//! administrative admission requires a separately reviewed host candidate.
use super::*;
use crate::service::{
    Response, ResultTable, command_catalog, filesystem, service_program as catalog,
};
use crate::{auth::L400Authority, auth_granular::Operation};
use std::{collections::BTreeMap, path::Path};
use xattr::FileExt;
pub(in crate::service) fn command(
    session: &Session,
    command: &str,
    fields: &BTreeMap<String, String>,
    destination: &Path,
    bytes: &[u8],
    manifest: &mixed::Manifest,
) -> io::Result<Response> {
    let required = |key: &str| {
        fields
            .get(key)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid(format!("{key} required")))
    };
    let action = fields
        .get("ACTION")
        .map_or("*CHECK", String::as_str)
        .to_ascii_uppercase();
    if command != "L400BNDSRV"
        && fields
            .keys()
            .any(|k| ["ACTION", "PGM", "EXPORT", "DISPLAY"].contains(&k.as_str()))
    {
        return Err(invalid("Resource action requires L400BNDSRV"));
    }
    if !["*CHECK", "*ADMIT", "*REVOKE", "*PGM"].contains(&action.as_str())
        || (action != "*PGM"
            && (fields.contains_key("PGM")
                || fields.contains_key("EXPORT")
                || fields.contains_key("DISPLAY")))
    {
        return Err(invalid("Unsupported resource admission/application action"));
    }
    let digest = crate::compiler::service::contract_digest(&manifest.descriptor)?;
    if command == "L400BNDSRV" {
        if *required("CONTRACT")? != digest {
            return Err(invalid("Resource3 full contract mismatch"));
        }
        catalog::allowed(session, destination, L400Authority::Use, Operation::Execute)?;
    }
    if command == "CRTSRVPGM" {
        publish(
            session,
            destination,
            "*SRVPGM",
            SERVICE_ATTRIBUTE,
            bytes,
            "CRTSRVPGM",
            fields.get("TEXT").map_or(
                "Own resource3 service metadata; not admission",
                String::as_str,
            ),
        )?;
    }
    let reference = required("SRVPGM")?.to_ascii_uppercase();
    let id = filesystem::object_id(destination)?;
    let mut epoch = None;
    let mut program_id = None;
    if command == "L400BNDSRV" {
        match action.as_str() {
            "*ADMIT" | "*REVOKE" => {
                let p = session
                    .own_services
                    .as_ref()
                    .ok_or_else(|| invalid("No explicitly reviewed own provider configured"))?;
                let lock = session
                    .writer_catalog
                    .as_ref()
                    .ok_or_else(|| invalid("Actual service catalog Arc required"))?;
                let observation = if action == "*ADMIT" {
                    p.admit(session, &reference, lock)
                } else {
                    p.revoke(session, &reference, lock)
                }
                .map_err(invalid)?;
                epoch = Some(observation.epoch.to_string());
            }
            "*PGM" => {
                let name = required("PGM")?;
                let target = catalog::path(session, name)?;
                let mut p = Program::from_service(
                    reference.clone(),
                    id.clone(),
                    bytes,
                    required("EXPORT")?,
                )
                .map_err(invalid)?;
                if let Some(layout) = fields.get("DISPLAY") {
                    p.display = Some(serde_json::from_str(layout).map_err(invalid)?);
                }
                publish(
                    session,
                    &target,
                    "*PGM",
                    ATTRIBUTE,
                    &p.bytes().map_err(invalid)?,
                    "CRTPGM",
                    "Own resource3 service application entry; no ELF or approval",
                )?;
                program_id = Some(filesystem::object_id(&target)?);
            }
            _ => {}
        }
    }
    Ok(Response {
        tables: vec![ResultTable {
            columns: [
                "SRVPGM",
                "OBJID",
                "CONTRACT_SHA256",
                "ARTIFACT_SHA256",
                "LANGUAGE",
                "EXPORT",
                "ACTION",
                "ADMISSION_EPOCH",
                "PROGRAM_OBJID",
            ]
            .map(String::from)
            .to_vec(),
            rows: manifest
                .descriptor
                .exports
                .iter()
                .map(|e| {
                    vec![
                        Some(reference.clone()),
                        Some(id.clone()),
                        Some(digest.clone()),
                        Some(crate::spool::digest(bytes)),
                        Some(format!("{:?}", manifest.language)),
                        Some(e.name.clone()),
                        Some(if command == "L400BNDSRV" {
                            action.clone()
                        } else {
                            command.into()
                        }),
                        epoch.clone(),
                        program_id.clone(),
                    ]
                })
                .collect(),
        }],
        ..Response::status(
            "CPF0000",
            "Resource3 metadata/admission operation completed; no native execution",
        )
    })
}
fn publish(
    session: &Session,
    target: &Path,
    kind: &str,
    attribute: &str,
    bytes: &[u8],
    command: &str,
    text: &str,
) -> io::Result<()> {
    if text.len() > 256 || text.chars().any(char::is_control) {
        return Err(invalid("Invalid resource object text"));
    }
    session.writer_live()?;
    let library = target
        .parent()
        .ok_or_else(|| invalid("Permanent library required"))?;
    if catalog::directory(library)?
        .get_xattr("user.l400.objtype")?
        .as_deref()
        != Some(b"*LIB")
    {
        return Err(invalid("Catalog library required"));
    }
    catalog::allowed(session, library, L400Authority::Change, Operation::Add)?;
    if let Some(db) = session.database.as_ref()
        && db
            .contains_file(
                library.file_name().unwrap().to_str().unwrap(),
                target.file_name().unwrap().to_str().unwrap(),
            )
            .map_err(invalid)?
    {
        return Err(invalid("Resource object name occupied by data file"));
    }
    command_catalog::authorize_compiled(session, command)?;
    if crate::cancellation::requested() {
        return Err(invalid("Resource publication cancelled"));
    }
    crate::context::with_context(&session.context, || {
        filesystem::create_catalog_payload(
            &session.context.root,
            target,
            kind,
            attribute,
            text,
            bytes,
            command,
        )
    })
}
