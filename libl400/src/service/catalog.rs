//! Authorized catalog queries shared by terminal clients and program commands.
pub(crate) mod autl;
use super::{CommandOutput, ResultTable};
use crate::auth::{L400Authority, L400Identity, check_authority_for_identity};
use crate::data::{Error, JobSession, Result};
use crate::object;
use std::collections::BTreeMap;

pub(crate) const COLUMNS: &[&str] = &[
    "LIBRARY",
    "NAME",
    "TYPE",
    "ATTRIBUTE",
    "TEXT",
    "OWNER",
    "PUBLIC",
    "SIZE",
    "CREATED",
    "CHANGED",
    "BACKEND",
    "ID",
];
pub(crate) use crate::data::CatalogRow;
fn invalid(value: impl Into<String>) -> Error {
    Error::Invalid(value.into())
}
fn failure(error: impl std::fmt::Display) -> Error {
    invalid(error.to_string())
}
fn required<'a>(fields: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str> {
    fields
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}
pub(crate) fn library_authority(library: &str, authority: L400Authority) -> Result<()> {
    let path =
        object::resolve_library_path(&object::resolve_l400_root(), library).map_err(failure)?;
    let description = object::describe_object(&path).map_err(failure)?;
    if description.objtype != "*LIB"
        || !check_authority_for_identity(&path, &L400Identity::from_env(), authority)
            .map_err(failure)?
    {
        return Err(invalid("Authority insufficient for library"));
    }
    Ok(())
}
fn pattern(value: &str) -> Result<String> {
    let value = value.trim().to_uppercase();
    if matches!(value.as_str(), "*ALL" | "*") {
        return Ok(String::new());
    }
    let prefix = value.strip_suffix('*').unwrap_or(&value);
    object::validate_object_name(prefix).map_err(failure)?;
    Ok(value)
}
fn matches(name: &str, pattern: &str) -> bool {
    pattern.is_empty()
        || pattern
            .strip_suffix('*')
            .map_or(name == pattern, |prefix| name.starts_with(prefix))
}
fn filesystem_row(object: object::L400Object, library: &str) -> Result<CatalogRow> {
    let id = super::filesystem::object_id(&object.path)?;
    Ok(vec![
        Some(library.into()),
        Some(object.name),
        Some(object.objtype),
        object.attribute,
        object.text,
        object.owner,
        object.public_auth,
        object.size,
        object.created,
        object.changed,
        Some("filesystem".into()),
        Some(id),
    ])
}
fn output(rows: Vec<CatalogRow>) -> CommandOutput {
    let table = ResultTable {
        columns: COLUMNS.iter().map(|s| s.to_string()).collect(),
        rows,
    };
    CommandOutput {
        message: table.display(),
        tables: vec![table],
    }
}

/// The service dispatcher holds the exclusive catalog guard. Check all
/// storage providers even when an object would be invisible to this job.
pub(super) fn delete_library(session: &super::Session, raw: &str) -> Result<CommandOutput> {
    let fields = crate::cl::parse_fields(raw).map_err(failure)?;
    if fields.len() != 3 || !required(&fields, "CONFIRM")?.eq_ignore_ascii_case("*YES") {
        return Err(invalid(
            "DLTLIB requires LIB, OBJID and explicit CONFIRM(*YES)",
        ));
    }
    let name = required(&fields, "LIB")?.to_ascii_uppercase();
    let id = required(&fields, "OBJID")?;
    super::filesystem::validate_removable_library(&name).map_err(failure)?;
    let root = &session.context.root;
    library_authority("QSYS", L400Authority::All)?;
    library_authority(&name, L400Authority::All)?;
    if super::filesystem::object_id(&root.join(&name)).map_err(failure)? != id {
        return Err(invalid("Library identity changed. Refresh WRKLIB."));
    }
    if session.lifetime.library_in_use(&name).map_err(failure)?
        || session
            .batch
            .as_ref()
            .ok_or_else(|| invalid("Scheduler unavailable"))?
            .uses_library(&name)
            .map_err(failure)?
        || super::batch::definitions::references_library(root, &name).map_err(failure)?
    {
        return Err(invalid("Library in use by a job or a job description"));
    }
    session
        .database
        .as_ref()
        .ok_or_else(|| invalid("DLTLIB requires the configured data catalog"))?
        .require_empty_library(&name)?;
    super::filesystem::remove_empty_library(root, &name, id).map_err(failure)?;
    Ok("Empty library deleted".to_string().into())
}

pub(crate) fn execute(
    mut job: Option<&mut dyn JobSession>,
    command: &str,
    raw: &str,
) -> Result<CommandOutput> {
    let mut fields = crate::cl::parse_fields(raw).map_err(failure)?;
    if command == "WRKOBJ" {
        let filter = object::ObjectFilter::parse(&fields).map_err(invalid)?;
        fields.remove("FILTER");
        fields.insert("OBJ".into(), filter.name);
        fields.insert("LIB".into(), filter.library);
        fields.insert("OBJTYPE".into(), filter.kind);
    }
    let allowed: &[&str] = match command {
        "WRKOBJ" | "DSPOBJD" => &["OBJ", "LIB", "OBJTYPE"],
        "WRKLIB" | "DSPLIB" | "STRPDM" => &["LIB"],
        "CRTLIB" => &["LIB", "TEXT"],
        "CHGOBJD" => &["OBJ", "LIB", "OBJTYPE", "TEXT", "OBJID"],
        "RNMOBJ" => &["OBJ", "OBJTYPE", "NEWNAME", "OBJID"],
        "DLTOBJ" => &["OBJ", "LIB", "OBJTYPE", "CONFIRM", "OBJID"],
        "CPYOBJ" => &["OBJ", "LIB", "OBJTYPE", "OBJID", "TOOBJ", "TOLIB", "DATA"],
        _ => return Err(invalid("Unsupported catalog command")),
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported catalog parameter"));
    }
    let root = object::resolve_l400_root();
    if command == "CRTLIB" {
        let library = required(&fields, "LIB")?.to_uppercase();
        object::validate_object_name(&library).map_err(failure)?;
        if matches!(library.as_str(), "QSYS" | "QGPL" | "QUSRSYS" | "QTEMP") {
            return Err(invalid("Reserved library name"));
        }
        library_authority("QSYS", L400Authority::All)?;
        let text = fields
            .get("TEXT")
            .map(String::as_str)
            .unwrap_or("User library");
        validate_text(text)?;
        super::filesystem::create_library(&root, &library, text)?;
        return Ok("Library created".to_string().into());
    }
    if command == "STRPDM" {
        fields.insert("OBJTYPE".into(), "*FILE".into());
    }
    if command == "DSPLIB" {
        fields
            .entry("LIB".to_string())
            .or_insert_with(|| "*CURLIB".into());
    }
    if command == "WRKLIB" {
        let filter = fields.get("LIB").map(String::as_str).unwrap_or("*ALL");
        let libraries = if filter.ends_with('*') {
            let pattern = pattern(filter)?;
            object::list_libraries(&root)
                .map_err(failure)?
                .into_iter()
                .filter(|name| matches(name, &pattern))
                .collect()
        } else {
            object::resolve_library_names(&root, filter).map_err(failure)?
        };
        let mut rows = Vec::new();
        for library in libraries {
            if library_authority(&library, L400Authority::Use).is_ok() {
                let path = object::resolve_library_path(&root, &library).map_err(failure)?;
                rows.push(filesystem_row(
                    object::describe_object(&path).map_err(failure)?,
                    "QSYS",
                )?);
            }
        }
        if rows.len() > 1000 {
            return Err(invalid(
                "Catalog result exceeds 1000 libraries; narrow the selection",
            ));
        }
        return Ok(output(rows));
    }
    let spec = fields
        .get("OBJ")
        .map(String::as_str)
        .unwrap_or("*ALL")
        .to_uppercase();
    if spec.contains('/') && fields.contains_key("LIB") {
        return Err(invalid("Specify a qualified OBJ or LIB"));
    }
    let (selector, filter) = spec.split_once('/').unwrap_or((
        fields.get("LIB").map(String::as_str).unwrap_or("*LIBL"),
        &spec,
    ));
    let selector = selector.to_uppercase();
    let selector = selector.as_str();
    let filter = pattern(filter)?;
    let libraries = object::resolve_library_names(&root, selector).map_err(failure)?;
    let objtype = fields
        .get("OBJTYPE")
        .map(|value| value.to_uppercase())
        .unwrap_or_else(|| "*ALL".into());
    let objtype = objtype.as_str();
    if objtype != "*ALL" && !crate::zfs::validate_objtype(objtype) {
        return Err(invalid("Invalid object type"));
    }
    let mutation = matches!(command, "CHGOBJD" | "RNMOBJ" | "DLTOBJ" | "CPYOBJ");
    if mutation
        && (filter.is_empty() || filter.contains('*') || matches!(selector, "*ALL" | "*ALLUSR"))
    {
        return Err(invalid("Object changes require one exact object"));
    }
    let mut rows = Vec::new();
    for library in libraries {
        if let Err(error) = library_authority(&library, L400Authority::Use) {
            if !mutation && matches!(selector, "*ALL" | "*ALLUSR" | "*LIBL") {
                continue;
            }
            return Err(error);
        }
        let path = object::resolve_library_path(&root, &library).map_err(failure)?;
        // The first matching type wins even if hidden by its authority.
        // Provider errors must never silently redirect a mutation.
        let exists = if mutation {
            let fs_type = object::existing_type(&path.join(&filter)).map_err(failure)?;
            let database = job
                .as_ref()
                .map(|db| db.contains_file(&library, &filter))
                .transpose()?
                .unwrap_or(false);
            if database && let Some(kind) = &fs_type {
                if kind != "*PGM" {
                    return Err(invalid("Conflicting storage catalogs"));
                }
                if objtype == "*ALL" {
                    return Err(invalid(
                        "More than one object has this name. Specify OBJTYPE",
                    ));
                }
            }
            fs_type.is_some_and(|t| objtype == "*ALL" || t == objtype)
                || (database && matches!(objtype, "*ALL" | "*FILE"))
        } else {
            false
        };
        if command != "STRPDM"
            && matches!(objtype, "*ALL" | "*FILE")
            && let Some(job) = job.as_deref_mut()
        {
            for row in job.catalog_rows(&library, &filter)? {
                if matches(row[1].as_deref().unwrap_or_default(), &filter) {
                    rows.push(row);
                }
            }
        }
        for object in object::list_objects(&path).map_err(failure)? {
            if matches(&object.name, &filter)
                && (command != "STRPDM" || object.attribute.as_deref() == Some("SRC"))
                && (objtype == "*ALL" || object.objtype == objtype)
                && check_authority_for_identity(
                    &object.path,
                    &L400Identity::from_env(),
                    L400Authority::Use,
                )
                .map_err(failure)?
            {
                rows.push(filesystem_row(object, &library)?);
            }
        }
        if library == "QSYS" && matches!(objtype, "*ALL" | "*LIB") {
            for name in object::list_libraries(&root).map_err(failure)? {
                if matches(&name, &filter) && library_authority(&name, L400Authority::Use).is_ok() {
                    rows.push(filesystem_row(
                        object::describe_object(&root.join(&name)).map_err(failure)?,
                        "QSYS",
                    )?);
                }
            }
        }
        if rows.len() > 1000 {
            return Err(invalid(
                "Catalog result exceeds 1000 objects; narrow the selection",
            ));
        }
        if mutation && exists {
            break;
        }
    }
    if mutation {
        if rows.len() != 1 {
            return Err(invalid("Object not found or ambiguous"));
        }
        let row = &rows[0];
        if row[2].as_deref() == Some("*AUTL") && matches!(command, "DLTOBJ" | "RNMOBJ" | "CPYOBJ") {
            return Err(invalid("Use managed authorization list commands"));
        }
        if row[2].as_deref() == Some("*OUTQ") && matches!(command, "DLTOBJ" | "RNMOBJ") {
            return Err(invalid(
                "OUTQ namespace changes require its reviewed lifecycle; no generic deletion or rename",
            ));
        }
        let library = row[0]
            .as_deref()
            .ok_or_else(|| invalid("Missing library"))?;
        let name = row[1]
            .as_deref()
            .ok_or_else(|| invalid("Missing object name"))?;
        let id = row[11]
            .as_deref()
            .ok_or_else(|| invalid("Missing object identity"))?;
        if fields.get("OBJID").is_some_and(|requested| requested != id) {
            return Err(invalid("Object identity changed; refresh the catalog"));
        }
        if command == "CPYOBJ" {
            let target = required(&fields, "TOOBJ")?.to_uppercase();
            let (target_library, target_name) = target.split_once('/').unwrap_or((
                fields.get("TOLIB").map(String::as_str).unwrap_or("*CURLIB"),
                &target,
            ));
            if target.contains('/') && fields.contains_key("TOLIB") {
                return Err(invalid("Specify a qualified TOOBJ or TOLIB, not both"));
            }
            let selected = object::resolve_library_names(&root, target_library).map_err(failure)?;
            if selected.len() != 1
                || matches!(
                    target_library.to_ascii_uppercase().as_str(),
                    "*ALL" | "*ALLUSR" | "*LIBL"
                )
            {
                return Err(invalid("Copy destination requires one library"));
            }
            let target_library = &selected[0];
            object::validate_object_name(target_name).map_err(failure)?;
            library_authority(target_library, L400Authority::Change)?;
            let path = object::resolve_library_path(&root, target_library)
                .map_err(failure)?
                .join(target_name);
            let database_source = job
                .as_ref()
                .is_some_and(|job| row[10].as_deref() == Some(job.catalog_backend()));
            let database_target = job
                .as_ref()
                .map(|db| db.contains_file(target_library, target_name))
                .transpose()?
                .unwrap_or(false);
            let available = if database_source {
                !database_target
                    && object::database_file_target_available(&path).map_err(failure)?
            } else {
                (!database_target || row[2].as_deref() == Some("*PGM"))
                    && object::existing_type(&path).map_err(failure)?.is_none()
            };
            if !available {
                return Err(invalid(
                    "Copy destination already exists or cannot be checked",
                ));
            }
            let data = match fields
                .get("DATA")
                .map(|s| s.to_uppercase())
                .as_deref()
                .unwrap_or("*YES")
            {
                "*YES" => true,
                "*NO" => false,
                _ => return Err(invalid("DATA requires *YES or *NO")),
            };
            if database_source {
                job.ok_or_else(|| invalid("Data service unavailable"))?
                    .copy_file(
                        library,
                        name,
                        id.parse().map_err(|_| invalid("Invalid source identity"))?,
                        crate::data::CopyTarget {
                            library: target_library,
                            name: target_name,
                            data,
                        },
                    )?;
            } else {
                if !data {
                    return Err(invalid("DATA(*NO) requires a database file"));
                }
                let source = filesystem_path(row)?;
                require_filesystem(&source, L400Authority::Use)?;
                if super::filesystem::object_id(&source)? != id {
                    return Err(invalid("Source identity changed; refresh the catalog"));
                }
                if row[2].as_deref() == Some("*CMD")
                    && row[3].as_deref() == Some(super::user_command::ATTRIBUTE)
                    && target_library != library
                {
                    return Err(invalid(
                        "Create the command against the intended program in that library",
                    ));
                }
                if row[2].as_deref() == Some("*DTAARA") {
                    super::filesystem::copy_data_area(&root, &source, &path)?;
                } else if row[2].as_deref() == Some("*MSGF") {
                    super::filesystem::copy_message_file(&root, &source, &path)?;
                } else if row[2].as_deref() == Some("*FILE") && row[3].as_deref() == Some("SRC") {
                    super::filesystem::copy_source_file(&root, &source, &path)?;
                } else {
                    super::filesystem::copy_program(&root, &source, &path)?;
                }
            }
            return Ok("Object copied".to_string().into());
        }
        if library == "QSYS"
            && row[2].as_deref() == Some("*CMD")
            && crate::cmd::command_metadata(name).is_some()
        {
            return Err(invalid(
                "A compiled QSYS command can only be changed by a catalog upgrade",
            ));
        }
        library_authority(library, L400Authority::Change)?;
        let value = match command {
            "CHGOBJD" => fields
                .get("TEXT")
                .map(String::as_str)
                .ok_or_else(|| invalid("TEXT is required"))?,
            "RNMOBJ" => required(&fields, "NEWNAME")?,
            "DLTOBJ"
                if fields
                    .get("CONFIRM")
                    .is_some_and(|v| v.eq_ignore_ascii_case("*YES")) =>
            {
                ""
            }
            _ => return Err(invalid("DLTOBJ requires CONFIRM(*YES)")),
        };
        if row[10].as_deref() == Some("filesystem") {
            let path = filesystem_path(row)?;
            require_filesystem(&path, L400Authority::All)?;
            if super::filesystem::object_id(&path)? != id {
                return Err(invalid("Object identity changed; refresh the catalog"));
            }
            if command == "CHGOBJD" {
                validate_text(value)?;
                if row[2].as_deref() == Some("*CMD")
                    && row[3].as_deref() == Some(super::user_command::ATTRIBUTE)
                    && (value.trim().is_empty() || value.chars().any(char::is_control))
                {
                    return Err(invalid(
                        "Application command TEXT requires printable characters",
                    ));
                }
                super::filesystem::change_text_as_original(&root, &path, id, library, value)?;
            } else if command == "DLTOBJ" && row[2].as_deref() == Some("*FILE") {
                // Application files share their type with database files. A
                // refreshed name alone must never select a new generation.
                if objtype != "*FILE" || !fields.contains_key("OBJID") {
                    return Err(invalid(
                        "Application files require OBJTYPE(*FILE) and OBJID",
                    ));
                }
                super::filesystem::remove_application_file(
                    &root,
                    &path,
                    id,
                    row[3].as_deref().unwrap_or_default(),
                )?;
            } else {
                if !matches!(
                    row[2].as_deref(),
                    Some("*PGM" | "*MODULE" | "*SRVPGM" | "*CMD" | "*DTAQ" | "*DTAARA" | "*MENU")
                ) {
                    return Err(invalid(
                        "This object type requires its specialized lifecycle command",
                    ));
                }
                let target = if command == "RNMOBJ" {
                    let name = value.to_uppercase();
                    object::validate_object_name(&name).map_err(failure)?;
                    if let Some(job) = job.as_ref()
                        && job.contains_file(library, &name)?
                        && row[2].as_deref() != Some("*PGM")
                    {
                        return Err(invalid("Target occupied by a database file"));
                    }
                    Some(
                        path.parent()
                            .ok_or_else(|| invalid("Missing library"))?
                            .join(name),
                    )
                } else {
                    None
                };
                super::filesystem::move_or_delete(&root, &path, target.as_deref())?;
            }
        } else {
            let id: i64 = id.parse().map_err(|_| invalid("Invalid object identity"))?;
            job.ok_or_else(|| invalid("Data service unavailable"))?
                .change_catalog(library, name, id, command, value)?;
        }
        return Ok("Object operation completed".to_string().into());
    }
    if command == "DSPOBJD" && rows.is_empty() {
        return Err(invalid("Object not found or authority insufficient"));
    }
    Ok(output(rows))
}

fn validate_text(text: &str) -> Result<()> {
    if text.chars().count() > 256 || text.contains('\0') {
        return Err(invalid(
            "Object text is limited to 256 characters without NUL",
        ));
    }
    Ok(())
}
fn filesystem_path(row: &CatalogRow) -> Result<std::path::PathBuf> {
    let root = object::resolve_l400_root();
    let name = row[1]
        .as_deref()
        .ok_or_else(|| invalid("Missing object name"))?;
    if row[2].as_deref() == Some("*LIB") {
        return object::resolve_library_path(&root, name).map_err(failure);
    }
    let library = row[0]
        .as_deref()
        .ok_or_else(|| invalid("Missing library"))?;
    Ok(object::resolve_library_path(&root, library)
        .map_err(failure)?
        .join(name))
}
fn require_filesystem(path: &std::path::Path, authority: L400Authority) -> Result<()> {
    if !check_authority_for_identity(path, &L400Identity::from_env(), authority).map_err(failure)? {
        return Err(invalid("Authority insufficient for object"));
    }
    Ok(())
}
pub(crate) fn filesystem_authority(command: &str, raw: &str) -> Result<CommandOutput> {
    if autl::handles(command) {
        return autl::execute(command, raw);
    }
    let fields = crate::cl::parse_fields(raw).map_err(failure)?;
    let allowed: &[&str] = if command == "DSPOBJAUT" {
        &["OBJ", "OBJTYPE"]
    } else {
        &["OBJ", "OBJTYPE", "USER", "GROUP", "AUT", "AUTL"]
    };
    if fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid("Unsupported filesystem authority parameter"));
    }
    let spec = required(&fields, "OBJ")?;
    let objtype = required(&fields, "OBJTYPE")?;
    // Never infer the target from the subset visible to the actor.
    // A hidden first match still shadows later entries of that type.
    let qualified = if objtype.eq_ignore_ascii_case("*LIB") {
        let spec = spec.to_ascii_uppercase();
        let name = spec.strip_prefix("QSYS/").unwrap_or(&spec);
        object::validate_object_name(name).map_err(failure)?;
        format!("QSYS/{name}")
    } else {
        let path = object::resolve_typed_object_path(
            &object::resolve_l400_root(),
            spec,
            None,
            &objtype.to_ascii_uppercase(),
        )
        .map_err(failure)?;
        let library = path
            .parent()
            .and_then(std::path::Path::file_name)
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("Missing library"))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| invalid("Missing object"))?;
        format!("{library}/{name}")
    };
    let description = execute(
        None,
        "DSPOBJD",
        &format!(
            "OBJ({}) OBJTYPE({})",
            crate::cl::quote_value(&qualified),
            crate::cl::quote_value(objtype)
        ),
    )?;
    let rows = &description.tables[0].rows;
    if rows.len() != 1 {
        return Err(invalid("Authority command requires one exact object"));
    }
    let path = filesystem_path(&rows[0])?;
    require_filesystem(&path, L400Authority::Use)?;
    let mut authorities = crate::auth::get_object_authorities(&path).map_err(failure)?;
    let mut groups = crate::auth::get_group_authorities(&path).map_err(failure)?;
    if fields.contains_key("AUTL") {
        return autl::link(command, &fields, &qualified, &path, authorities, &groups);
    }
    if command == "DSPOBJAUT" {
        let attachment = autl::binding(&path)?;
        let owner = rows[0][5].clone().unwrap_or_default();
        let uid = crate::storage::read_string_attr(&path, object::L400_OWNER_UID_ATTR)
            .map_err(failure)?;
        let mut entries = vec![vec![
            Some("OWNER".into()),
            uid,
            Some(owner),
            Some("*ALL".into()),
        ]];
        if let Some(link) = &attachment {
            entries.push(vec![
                Some("AUTL".into()),
                None,
                Some(link.list.clone()),
                None,
            ]);
        }
        let mut profiles = authorities.keys().cloned().collect::<Vec<_>>();
        profiles.sort();
        for profile in profiles {
            let public = profile == "*PUBLIC";
            let uid = if public {
                None
            } else {
                crate::identity::named_account(&profile)?.map(|(uid, _)| uid.to_string())
            };
            entries.push(vec![
                Some(
                    if public {
                        "PUBLIC"
                    } else if attachment
                        .as_ref()
                        .is_some_and(|link| link.applied.contains_key(&profile))
                    {
                        "AUTLE"
                    } else {
                        "USER"
                    }
                    .into(),
                ),
                uid,
                Some(profile.clone()),
                Some(authorities[&profile].to_string()),
            ]);
        }
        for (gid, grant) in &groups {
            entries.push(vec![
                Some("GROUP".into()),
                Some(gid.to_string()),
                Some(grant.profile.clone()),
                Some(grant.authority.to_string()),
            ]);
        }
        let table = ResultTable {
            columns: ["TYPE", "ID", "PROFILE", "AUTHORITY"]
                .map(str::to_string)
                .to_vec(),
            rows: entries,
        };
        return Ok(CommandOutput {
            message: table.display(),
            tables: vec![table],
        });
    }
    if fields.contains_key("USER") == fields.contains_key("GROUP") {
        return Err(invalid("Specify exactly one USER or GROUP"));
    }
    let group = fields.get("GROUP").map(|value| value.to_uppercase());
    let user = fields
        .get("USER")
        .map(|value| value.to_uppercase())
        .unwrap_or_default();
    let authority: L400Authority = required(&fields, "AUT")?.parse().map_err(failure)?;
    if command == "CHKOBJAUT" {
        if group.is_some() {
            return Err(invalid("CHKOBJAUT requires USER"));
        }
        if authority == L400Authority::Exclude {
            return Err(invalid("CHKOBJAUT requires a positive authority"));
        }
        let (uid, gid) = crate::identity::named_account(&user)?
            .ok_or_else(|| invalid("Unknown user profile"))?;
        let identity = crate::identity::account_identity(uid, gid)?;
        if !check_authority_for_identity(&path, &identity, authority).map_err(failure)? {
            return Err(invalid("Authority insufficient for user"));
        }
        return Ok("Authority verified".to_string().into());
    }
    require_filesystem(&path, L400Authority::All)?;
    let overlay = autl::Overlay::begin(&path, &qualified, &mut authorities)?;
    if command == "RVKOBJAUT" && authority != L400Authority::All {
        return Err(invalid("RVKOBJAUT requires AUT(*ALL)"));
    }
    if let Some(profile) = group {
        let gid = crate::identity::group_selector(&profile, command == "RVKOBJAUT")?
            .or_else(|| {
                (command == "RVKOBJAUT")
                    .then(|| {
                        groups
                            .iter()
                            .find(|(_, grant)| grant.profile == profile)
                            .map(|(gid, _)| *gid)
                    })
                    .flatten()
            })
            .ok_or_else(|| invalid("Unknown group"))?;
        if command == "RVKOBJAUT" {
            groups.remove(&gid);
        } else {
            groups.insert(gid, crate::auth::GroupGrant { profile, authority });
        }
    } else {
        if rows[0][5]
            .as_ref()
            .is_some_and(|owner| owner.eq_ignore_ascii_case(&user))
        {
            return Err(invalid(
                "Owner authority cannot be changed by grant or revoke",
            ));
        }
        if user != "*PUBLIC" && crate::identity::named_account(&user)?.is_none() {
            return Err(invalid("Unknown user profile"));
        }
        if command == "RVKOBJAUT" {
            authorities.remove(&user);
        } else {
            authorities.insert(user, authority);
        }
    }
    let values = if let Some(overlay) = overlay {
        overlay.changed(&path, &authorities, &groups)?
    } else {
        crate::auth::authority_attributes_with_groups(&path, &authorities, &groups)
            .map_err(failure)?
            .into_iter()
            .map(|(key, value)| (key, Some(value)))
            .collect()
    };
    super::filesystem::attributes(&object::resolve_l400_root(), &path, command, values)?;
    Ok("Object authorities changed".to_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selectors_reject_traversal_and_match_only_documented_patterns() {
        for bad in ["../A", "A/B", "A*B", "**", "", "."] {
            assert!(pattern(bad).is_err(), "{bad}");
        }
        assert!(matches("SALES", &pattern("sal*").unwrap()));
        assert!(!matches("SALES", &pattern("SAL").unwrap()));
        assert!(matches("SALES", &pattern("*ALL").unwrap()));
    }
}
