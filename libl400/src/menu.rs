//! Shared menu contract. Only navigation and explicitly prompted program
//! calls are allowed. The runtime and terminal validate the same vocabulary.
use crate::{cl, object};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io};

fn invalid(error: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, error.to_string())
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub number: u8,
    pub label: String,
    pub command: String,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub version: u8,
    pub title: String,
    pub options: Vec<Item>,
}

fn printable(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

pub fn qualified(spec: &str) -> io::Result<(&str, &str)> {
    let (library, name) = spec
        .split_once('/')
        .ok_or_else(|| invalid("Use MENU(library/name)"))?;
    if library == "QTEMP" || library.len() > 10 || name.len() > 10 {
        return Err(invalid(
            "A persistent menu requires two names of at most ten characters",
        ));
    }
    object::validate_object_name(library).map_err(invalid)?;
    object::validate_object_name(name).map_err(invalid)?;
    Ok((library, name))
}

impl Definition {
    pub fn validate(&self) -> io::Result<()> {
        if self.version != 1
            || !printable(&self.title, 40)
            || !(1..=11).contains(&self.options.len())
        {
            return Err(invalid(
                "Use a title up to 40 characters and 1 to 11 options",
            ));
        }
        let mut used = BTreeSet::new();
        for item in &self.options {
            if !(1..=89).contains(&item.number)
                || !used.insert(item.number)
                || !printable(&item.label, 54)
                || !printable(&item.command, 512)
            {
                return Err(invalid(
                    "Use distinct options 1 through 89, short labels and printable commands",
                ));
            }
            let tokens = cl::tokenize(&item.command).map_err(invalid)?;
            let action = tokens
                .first()
                .ok_or_else(|| invalid("Missing menu command"))?
                .to_ascii_uppercase();
            cl::validate_arguments(&tokens[1..]).map_err(invalid)?;
            let metadata = crate::cmd::runtime_command_metadata(&action)
                .ok_or_else(|| invalid("Unknown menu command"))?;
            // Even valid options run only as this profile. Explicit calls
            // must pass through a second, visible command prompt.
            match action.as_str() {
                "GO" if tokens.len() == 2 => {
                    let target = match cl::named_argument(&tokens[1]).map_err(invalid)? {
                        Some((key, value)) if key == "MENU" => cl::decode_value(&value),
                        None => tokens[1].clone(),
                        _ => return Err(invalid("Use GO MENU(name)")),
                    }
                    .to_ascii_uppercase();
                    if !crate::cmd::builtin_menu(&target) {
                        qualified(&target)?;
                    }
                }
                "CALL" if tokens.len() == 2 => {
                    let (key, value) = cl::named_argument(&tokens[1])
                        .map_err(invalid)?
                        .ok_or_else(|| invalid("Use CALL PGM(library/name)"))?;
                    if key != "PGM" {
                        return Err(invalid("Use CALL PGM(library/name)"));
                    }
                    qualified(&cl::decode_value(&value).to_ascii_uppercase())?;
                }
                "WRKLIB" => {
                    cl::library_selector(&tokens[1..]).map_err(invalid)?;
                }
                "STRPDM" => {
                    cl::pdm_library(&tokens[1..]).map_err(invalid)?;
                }
                "DSPPFM" if tokens.len() > 1 => {
                    cl::DisplayMember::parse(&tokens[1..]).map_err(invalid)?;
                }
                "WRKMBRPDM" if tokens.len() > 1 => {
                    cl::MemberSelection::parse(&tokens[1..]).map_err(invalid)?;
                }
                "WRKOBJ" | "DSPOBJD" | "DSPOBJAUT" | "WRKACTJOB" | "WRKUSRJOB" | "WRKJOB"
                | "WRKJOBQ" | "WRKSBS" | "DSPSBS" | "WRKOUTQ" | "WRKSPLF" | "DSPMSG" => {
                    for arg in &tokens[1..] {
                        let (key, _) = cl::named_argument(arg)
                            .map_err(invalid)?
                            .ok_or_else(|| invalid("Menu commands require parameter keywords"))?;
                        if !metadata.parameters.iter().any(|p| p.name == key) {
                            return Err(invalid("Unknown option parameter"));
                        }
                    }
                }
                "WRKMBRPDM" | "DSPPFM" | "WRKSYSSTS" | "WRKSYSVAL" | "DSPLOG" | "STRSQL"
                    if tokens.len() == 1 => {}
                _ => {
                    return Err(invalid(
                        "Use a navigation option or a prompted program call",
                    ));
                }
            }
        }
        Ok(())
    }
}
