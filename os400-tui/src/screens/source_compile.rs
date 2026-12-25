//! One source-type dispatch shared by PDM and SEU.
use crate::{
    screens::{Screen, ScreenId, cmd_line::CommandLine},
    session::SessionContext,
};
use crossterm::event::KeyEvent;
use std::collections::BTreeMap;

pub(super) struct CompilePrompt {
    form: CommandLine,
    session: SessionContext,
    command: String,
    source_file: String,
    source_member: String,
    revision: String,
}
pub(super) enum PromptResult {
    Pending,
    Cancelled,
    Compile(String),
}

fn fields(command: &str) -> Result<(String, BTreeMap<String, String>), String> {
    let tokens = crate::cl_parser::checked_command(command).map_err(|e| e.to_string())?;
    let name = tokens
        .first()
        .ok_or("Compile command required")?
        .to_ascii_uppercase();
    if !matches!(
        name.as_str(),
        "CRTPGM" | "CRTCLPGM" | "CRTCBLPGM" | "CRTCBLMOD" | "CRTRPGPGM" | "CRTDSPF" | "CRTPRTF"
    ) {
        return Err("Options support programs, COBOL modules and DDS display/printer files".into());
    }
    let fields = l400::cl::parse_fields(&tokens[1..].join(" ")).map_err(|e| e.to_string())?;
    let meta =
        l400::cmd::runtime_command_metadata(&name).ok_or("Compiler definition unavailable")?;
    if fields
        .keys()
        .any(|key| !meta.parameters.iter().any(|p| p.name == key))
    {
        return Err("Unknown compiler parameter".into());
    }
    Ok((name, fields))
}

fn validate_options(name: &str, fields: &BTreeMap<String, String>) -> Result<(), String> {
    l400::compiler::rpg::validate_options(name, fields)?;
    l400::compiler::cobol_sql::options(name, fields)?;
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or("").trim();
    let includes = !get("INCSRCFILE").is_empty();
    if includes != !get("INCSRCMBR").is_empty() {
        return Err("INCSRCFILE and INCSRCMBR are required together".into());
    }
    if name == "CRTCLPGM" && (includes || !get("MODULE").is_empty()) {
        return Err("CL programs do not accept includes or module binding".into());
    }
    for key in ["INCSRCMBR", "MODULE"] {
        if !get(key).is_empty() {
            let names: Vec<_> = get(key)
                .split_whitespace()
                .map(str::to_ascii_uppercase)
                .collect();
            if names.len() > 8
                || names
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != names.len()
            {
                return Err(format!("{key} requires 1..8 distinct explicit names"));
            }
        }
    }
    let output = get("OUTPUT").to_ascii_uppercase();
    if (output == "*PRINT") != !get("OUTQ").is_empty() {
        return Err("OUTPUT(*PRINT) requires explicit OUTQ; OUTQ requires *PRINT".into());
    }
    Ok(())
}

impl CompilePrompt {
    pub(super) fn new(
        session: SessionContext,
        command: String,
        revision: String,
    ) -> Result<Self, String> {
        if !session.uses_runtime() {
            return Err("Compiler options require an authenticated runtime".into());
        }
        let (name, fields) = fields(&command)?;
        let source_file = fields.get("SRCFILE").ok_or("SRCFILE required")?.clone();
        let source_member = fields.get("SRCMBR").ok_or("SRCMBR required")?.clone();
        let form = CommandLine::parameter_collector(session.clone(), &command)?;
        let prompt = Self {
            form,
            session,
            command: name,
            source_file,
            source_member,
            revision,
        };
        prompt.revalidate()?;
        Ok(prompt)
    }
    fn revalidate(&self) -> Result<(), String> {
        let response = self
            .session
            .execute_runtime("DSPCMD", &[format!("CMD({})", self.command)])?;
        let table = response
            .tables
            .get(1)
            .ok_or("Runtime omitted compiler parameter table")?;
        let meta = l400::cmd::runtime_command_metadata(&self.command)
            .ok_or("Compiler metadata unavailable")?;
        let expected: Vec<_> = meta
            .parameters
            .iter()
            .map(|p| {
                vec![
                    Some(p.name.into()),
                    Some(p.type_.into()),
                    Some(p.required.to_string()),
                    Some(p.values.into()),
                    Some(p.default.into()),
                ]
            })
            .collect();
        if table.columns != ["PARAMETER", "TYPE", "REQUIRED", "VALUES", "DEFAULT"]
            || table.rows != expected
        {
            return Err("Runtime compiler parameters differ from client metadata".into());
        }
        let document =
            self.session
                .source_document(&self.source_file, &self.source_member, None)?;
        if document.revision != self.revision {
            return Err("Source changed; refresh/reload before opening compile options".into());
        }
        Ok(())
    }
    pub(super) fn render(&mut self, frame: &mut ratatui::Frame) {
        self.form.render(frame);
    }
    pub(super) fn help(&self) -> Vec<String> {
        self.form.contextual_help()
    }
    pub(super) fn handle(&mut self, key: KeyEvent) -> PromptResult {
        if self.form.handle_key(key).next == Some(ScreenId::Back) {
            return PromptResult::Cancelled;
        }
        let Some(command) = self.form.take_parameters() else {
            return PromptResult::Pending;
        };
        let validation = fields(&command).and_then(|(name, values)| {
            if name != self.command
                || values.get("SRCFILE") != Some(&self.source_file)
                || values.get("SRCMBR") != Some(&self.source_member)
            {
                return Err("Compiler source binding changed".into());
            }
            validate_options(&name, &values)?;
            self.revalidate()
        });
        if let Err(error) = validation {
            self.form
                .parameter_error(&command, format!("CPF0006 {error}"));
            return PromptResult::Pending;
        }
        PromptResult::Compile(command)
    }
}
pub(super) fn command(
    library: &str,
    file: &str,
    member: &str,
    source_type: &str,
) -> Option<String> {
    let name = member.split('.').next()?;
    let target = l400::cl::quote_value(&format!("{library}/{name}"));
    let source = l400::cl::quote_value(&format!("{library}/{file}"));
    let member = l400::cl::quote_value(member);
    let (command, parameter) = match source_type.to_ascii_uppercase().as_str() {
        "PF" => ("CRTPF", "FILE"),
        "LF" => ("CRTLF", "FILE"),
        "DSPF" => ("CRTDSPF", "FILE"),
        "PRTF" => ("CRTPRTF", "FILE"),
        "CLP" | "CLLE" => ("CRTCLPGM", "PGM"),
        "C" => ("CRTPGM", "PGM"),
        "RPGLE" => ("CRTRPGPGM", "PGM"),
        "CBL" | "CBLLE" | "COB" | "COBOL" => ("CRTCBLPGM", "PGM"),
        _ => return None,
    };
    let replace = if parameter == "PGM" {
        " REPLACE(*YES)"
    } else {
        ""
    };
    Some(format!(
        "{command} {parameter}({target}) SRCFILE({source}) SRCMBR({member}){replace}"
    ))
}

/// Use the existing terminal key translation; shifted F4 already means F16.
pub(super) fn sql_module_key(key: KeyEvent) -> bool {
    key.code == crossterm::event::KeyCode::F(4)
        && key
            .modifiers
            .contains(crossterm::event::KeyModifiers::CONTROL)
}
/// Explicit PDM/SEU action, never inferred from a member extension or SQL text.
/// Default context namespace can be edited in the authenticated options form.
pub(super) fn sql_module_command(
    library: &str,
    file: &str,
    member: &str,
    kind: &str,
) -> Option<String> {
    if !matches!(
        kind.to_ascii_uppercase().as_str(),
        "CBL" | "CBLLE" | "COB" | "COBOL"
    ) {
        return None;
    }
    let quote = l400::cl::quote_value;
    let target = quote(&format!("{library}/{}", member.split('.').next()?));
    Some(format!(
        "CRTCBLMOD MODULE({target}) SRCFILE({}) SRCMBR({}) REPLACE(*YES) SRCFMT(*FREE) SQLPREFIX(CSQL)",
        quote(&format!("{library}/{file}")),
        quote(member)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_collection_rejects_duplicate_injected_unknown_or_different_commands() {
        for command in [
            "CRTPGM PGM(QGPL/P) SRCFILE(QGPL/S) SRCMBR(M) SRCMBR(OTHER)",
            "CRTPGM PGM(QGPL/P) UNKNOWN(1)",
            "CRTPF FILE(QGPL/P)",
            "CRTPGM TEXT('unfinished)",
        ] {
            assert!(fields(command).is_err(), "{command}");
        }
    }

    #[test]
    fn compiler_option_pairing_and_counts_are_validated_before_owner_save() {
        for command in [
            "CRTPGM INCSRCFILE(QGPL/S)",
            "CRTPGM OUTPUT(*PRINT)",
            "CRTPGM OUTPUT(*NONE) OUTQ(QGPL/Q)",
            "CRTCLPGM INCSRCFILE(QGPL/S) INCSRCMBR(H)",
            "CRTPGM MODULE(QGPL/A QGPL/A)",
            "CRTPGM INCSRCFILE(QGPL/S) INCSRCMBR(A B C D E F G H I)",
        ] {
            let (name, values) = fields(command).unwrap();
            assert!(validate_options(&name, &values).is_err(), "{command}");
        }
        let (name, values) = fields(
            "CRTPGM INCSRCFILE(QGPL/S) INCSRCMBR(H) MODULE(QGPL/A) OUTPUT(*PRINT) OUTQ(QGPL/Q)",
        )
        .unwrap();
        assert!(validate_options(&name, &values).is_ok());
    }

    #[test]
    fn rpg_dispatch_and_options_use_explicit_existing_subset_without_runtime() {
        let raw = command("QGPL", "QRPGLESRC", "INVOICE.RPGLE", "RPGLE").unwrap();
        let (name, values) = fields(&raw).unwrap();
        assert_eq!(name, "CRTRPGPGM");
        assert_eq!(values["PGM"], "QGPL/INVOICE");
        assert_eq!(values["SRCMBR"], "INVOICE.RPGLE");
        let (name, values) =
            fields(&(raw + " SRCFMT(*COLUMN) PARMVAR(QTY PRICE) RESULTVAR(TOTAL)")).unwrap();
        validate_options(&name, &values).unwrap();
        for raw in [
            "CRTRPGPGM SRCFMT(*FIXED)",
            "CRTRPGPGM PARMVAR(A A)",
            "CRTRPGPGM PARMVAR(A,B)",
            "CRTRPGPGM RESULTVAR()",
        ] {
            let (name, values) = fields(raw).unwrap();
            assert!(validate_options(&name, &values).is_err(), "{raw}");
        }
        for kind in ["RPG", "SQLRPGLE", "SQLRPG"] {
            assert!(command("QGPL", "SRC", "M", kind).is_none());
        }
        assert!(fields("CRTRPGPGM MODULE(QGPL/M)").is_err());
    }

    #[test]
    fn compiling_programs_replaces_the_previous_generation() {
        for kind in ["C", "CLP", "CLLE", "CBL", "CBLLE", "COB", "COBOL", "RPGLE"] {
            assert!(
                command("QGPL", "SRC", "MAIN", kind)
                    .unwrap()
                    .ends_with(" REPLACE(*YES)")
            );
        }
        for kind in ["PF", "LF", "PRTF", "DSPF"] {
            assert!(
                !command("QGPL", "SRC", "MAIN", kind)
                    .unwrap()
                    .contains("REPLACE")
            );
        }
        assert!(command("QGPL", "SRC", "MAIN", "UNKNOWN").is_none());
    }

    #[test]
    fn typed_dds_creates_formats_without_guessing_or_replacing() {
        for kind in ["DSPF", "PRTF"] {
            let raw = command("LEARN", "QDDSSRC", "EDIT.DDS", kind).unwrap();
            let (name, opts) = fields(&raw).unwrap();
            validate_options(&name, &opts).unwrap();
            assert_eq!(name, format!("CRT{kind}"));
            assert_eq!(opts["FILE"], "LEARN/EDIT");
            assert_eq!(opts["SRCFILE"], "LEARN/QDDSSRC");
            assert_eq!(opts["SRCMBR"], "EDIT.DDS");
            assert!(fields(&(raw + " REPLACE(*YES)")).is_err());
        }
        assert!(command("LEARN", "QDDSSRC", "EDIT.DDS", "DDS").is_none());
    }
}

#[cfg(test)]
mod sql_tests {
    use super::*;
    #[test]
    fn pdm_seu_options_preserve_explicit_module_context_contract() {
        let (n, f) = fields(
            "CRTCBLMOD MODULE(QGPL/M) SRCFILE(QGPL/S) SRCMBR(M) SQLPREFIX(CSQL) SRCFMT(*FREE)",
        )
        .unwrap();
        validate_options(&n, &f).unwrap();
        assert_eq!(f["SQLPREFIX"], "CSQL");
        for s in [
            "CRTCBLMOD SQLPREFIX(CSQL) SRCFMT(*FIXED)",
            "CRTCBLMOD SQLPREFIX(CSQL) INCSRCFILE(QGPL/S) INCSRCMBR(H)",
        ] {
            let (n, f) = fields(s).unwrap();
            assert!(validate_options(&n, &f).is_err());
        }
        let (n, f) = fields("CRTCBLPGM SQLPREFIX(CSQL)").unwrap();
        validate_options(&n, &f).unwrap();
        assert!(command("QGPL", "S", "M", "SQLCBL").is_none());
    }
}

#[cfg(test)]
mod sql_action_tests {
    use super::*;
    #[test]
    fn explicit_cobol_sql_action_binds_same_source_as_module_not_program() {
        let raw = sql_module_command("QGPL", "SRC", "M.CBL", "CBL").unwrap();
        let (n, f) = fields(&raw).unwrap();
        validate_options(&n, &f).unwrap();
        assert_eq!(n, "CRTCBLMOD");
        assert_eq!(f["MODULE"], "QGPL/M");
        assert_eq!(f["SRCMBR"], "M.CBL");
        assert_eq!(f["SQLPREFIX"], "CSQL");
        assert!(!f.contains_key("PGM"));
        for k in ["C", "RPGLE", "SQLCBL", "PF"] {
            assert!(sql_module_command("QGPL", "SRC", "M", k).is_none());
        }
    }
}

#[cfg(test)]
mod sql_key_tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    #[test]
    fn sql_module_shortcut_survives_normal_keyboard_translation_without_stealing_f16() {
        let key = crate::keyboard::translate(KeyEvent::new(KeyCode::F(4), KeyModifiers::CONTROL))
            .unwrap();
        assert!(sql_module_key(key));
        for key in [
            KeyEvent::from(KeyCode::F(4)),
            KeyEvent::new(KeyCode::F(4), KeyModifiers::SHIFT),
            KeyEvent::from(KeyCode::F(16)),
        ] {
            let key = crate::keyboard::translate(key).unwrap();
            assert!(!sql_module_key(key));
        }
    }
}
