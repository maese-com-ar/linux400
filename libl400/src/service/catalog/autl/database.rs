//! Separate SQL lists keep membership, bindings, SQL privileges, revocation
//! and audit in a single database transaction. Only this authenticated service
//! module constructs the request. A client cannot provide a numeric identity.
use super::*;

pub(crate) enum Edit {
    Create,
    View,
    Delete,
    User {
        profile: String,
        uid: Option<u32>,
        level: Option<i16>,
        add: bool,
    },
    File {
        library: String,
        file: String,
        attach: bool,
    },
}
pub(crate) struct Request {
    name: String,
    command: String,
    revision: Option<i64>,
    edit: Edit,
}
impl Request {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }
    pub(crate) fn command(&self) -> &str {
        &self.command
    }
    pub(crate) fn revision(&self) -> Option<i64> {
        self.revision
    }
    pub(crate) fn edit(&self) -> &Edit {
        &self.edit
    }
}
/// Only DOMAIN(*DATABASE) selects this store. Never fall through to
/// filesystem authorities if a file, backing service or user is absent.
pub(in crate::service) fn selected(raw: &str) -> bool {
    crate::cl::parse_fields(raw).is_ok_and(|f| {
        f.get("DOMAIN")
            .is_some_and(|d| d.eq_ignore_ascii_case("*DATABASE"))
    })
}
pub(in crate::service) fn execute(
    job: &dyn crate::data::JobSession,
    command: &str,
    raw: &str,
) -> Result<CommandOutput> {
    library_authority("QSYS", Level::All)?;
    let fields = crate::cl::parse_fields(raw).map_err(failure)?;
    if !required(&fields, "DOMAIN")?.eq_ignore_ascii_case("*DATABASE") {
        return Err(invalid("Use DOMAIN(*DATABASE)"));
    }
    let name = crate::data::name(required(&fields, "AUTL")?)?;
    let allowed: &[&str] = match command {
        "CRTAUTL" | "DSPAUTL" => &[],
        "DLTAUTL" => &["REV", "CONFIRM"],
        "ADDAUTLE" | "CHGAUTLE" => &["USER", "AUT", "REV"],
        "RMVAUTLE" => &["USER", "REV"],
        "GRTOBJAUT" | "RVKOBJAUT" => &["OBJ", "OBJTYPE", "AUT", "REV"],
        _ => return Err(invalid("Invalid database list operation")),
    };
    if fields
        .keys()
        .any(|key| !matches!(key.as_str(), "AUTL" | "DOMAIN") && !allowed.contains(&key.as_str()))
    {
        return Err(invalid("Unexpected database list parameter"));
    }
    let revision = fields
        .get("REV")
        .map(|value| {
            value
                .parse::<i64>()
                .ok()
                .filter(|r| *r > 0 && r.to_string() == *value)
                .ok_or_else(|| invalid("Use current DSPAUTL revision"))
        })
        .transpose()?;
    let edit = match command {
        "CRTAUTL" => Edit::Create,
        "DSPAUTL" => Edit::View,
        "DLTAUTL" => {
            if revision.is_none() || !required(&fields, "CONFIRM")?.eq_ignore_ascii_case("*YES") {
                return Err(invalid("Use current REV and CONFIRM(*YES)"));
            }
            Edit::Delete
        }
        "GRTOBJAUT" | "RVKOBJAUT" => {
            let attach = command == "GRTOBJAUT";
            if !required(&fields, "OBJTYPE")?.eq_ignore_ascii_case("*FILE")
                || fields
                    .get("AUT")
                    .is_some_and(|v| !v.eq_ignore_ascii_case(if attach { "*AUTL" } else { "*ALL" }))
            {
                return Err(invalid("Use OBJTYPE(*FILE) and omit AUT"));
            }
            let (lib, file) = required(&fields, "OBJ")?
                .split_once('/')
                .ok_or_else(|| invalid("Use OBJ(LIB/FILE)"))?;
            let library = crate::data::name(lib)?;
            let file = crate::data::name(file)?;
            if library == "QTEMP" {
                return Err(invalid("QTEMP remains private to its job"));
            }
            library_authority(&library, Level::Use)?;
            Edit::File {
                library,
                file,
                attach,
            }
        }
        "ADDAUTLE" | "CHGAUTLE" | "RMVAUTLE" => {
            let user = required(&fields, "USER")?.to_ascii_uppercase();
            valid_name(&user)?;
            let (uid, level) = if command == "RMVAUTLE" {
                (None, None)
            } else {
                let value = match level(&required(&fields, "AUT")?.to_ascii_uppercase())? {
                    Level::Exclude => 0,
                    Level::Use => 1,
                    Level::Change => 2,
                    Level::All => return Err(invalid("Database lists cannot grant *ALL")),
                };
                (Some(profile(&user)?), Some(value))
            };
            Edit::User {
                profile: user,
                uid,
                level,
                add: command == "ADDAUTLE",
            }
        }
        _ => return Err(invalid("Unexpected authorization command")),
    };
    job.authorization_list(&Request {
        name,
        command: command.into(),
        revision,
        edit,
    })
}
