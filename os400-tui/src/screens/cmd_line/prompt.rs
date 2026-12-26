//! Keep the whole form in catalog order. F10 and F11 only change its projection.
use super::{CommandLine, PromptField};
use l400::cl::named_argument;

pub(super) fn fields(
    meta: l400::CommandMetadata,
    args: &[String],
) -> Result<Vec<PromptField>, String> {
    let mut supplied = std::collections::BTreeMap::new();
    for (position, arg) in args.iter().enumerate() {
        let named = named_argument(arg).map_err(|e| e.to_string())?;
        let (key, raw) = match named {
            Some(pair) => pair,
            None if position == 0 && !meta.parameters.is_empty() => {
                (meta.parameters[0].name.into(), arg.clone())
            }
            None => return Err("CPF0006 Use a keyword for each additional parameter.".into()),
        };
        if !meta.parameters.iter().any(|p| p.name == key) {
            return Err(format!(
                "CPF0006 Unknown parameter {key} for {}.",
                meta.name
            ));
        }
        if supplied.insert(key.clone(), raw).is_some() {
            return Err(format!("CPF0006 Duplicate parameter {key}."));
        }
    }
    Ok(meta
        .parameters
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let explicit = supplied.remove(p.name);
            PromptField {
                name: p.name,
                required: p.required,
                additional: index >= 4 && !p.required && explicit.is_none() && p.name != "CONFIRM",
                value: explicit.unwrap_or_else(|| p.default.into()),
            }
        })
        .collect())
}

pub(super) fn label(name: &str) -> &str {
    match name {
        "OBJ" => "Object",
        "OBJTYPE" => "Object type",
        "OBJID" => "Object identifier",
        "LIB" => "Library",
        "LIBL" => "Library list",
        "CURLIB" => "Current library",
        "AUT" => "Authority",
        "USRPRF" => "User profile",
        "USER" => "User",
        "PGM" => "Program",
        "PARM" => "Parameters",
        "DSPMODE" => "Display mode",
        "SRCFILE" => "Source file",
        "SRCMBR" => "Source member",
        "MBR" => "Member",
        "FILE" => "File",
        "CMD" => "Command",
        "JOB" => "Job",
        "JOBQ" => "Job queue",
        "JOBD" => "Job description",
        "JOBPTY" => "Job priority",
        "SBS" => "Subsystem",
        "SPLF" => "Spooled file",
        "OUTQ" => "Output queue",
        "MSG" => "Message",
        "MSGQ" => "Message queue",
        "MSGID" => "Message identifier",
        "MSGF" => "Message file",
        "SAVF" => "Save file",
        "CONFIRM" => "Confirm operation",
        "TEXT" => "Description",
        "FILTER" => "Filter",
        "OPTION" => "Option",
        "MENU" => "Menu",
        "STMT" => "SQL statement",
        _ => name,
    }
}

impl CommandLine {
    pub(super) fn visible_fields(&self) -> Vec<usize> {
        self.prompt_fields
            .iter()
            .enumerate()
            .filter(|(_, f)| self.show_additional || !f.additional)
            .map(|(i, _)| i)
            .collect()
    }

    pub(super) fn focus_field(&mut self, index: usize) {
        if let Some(field) = self.prompt_fields.get(index) {
            self.prompt_index = index;
            self.prompt_cursor = field.value.len();
            self.show_additional |= field.additional;
        }
    }

    pub(super) fn page_fields(&mut self, up: bool) {
        let visible = self.visible_fields();
        let Some(current) = visible.iter().position(|&i| i == self.prompt_index) else {
            return;
        };
        let step = self.prompt_page_size;
        let next = if up {
            current.saturating_sub(step)
        } else {
            (current + step).min(visible.len() - 1)
        };
        let first = next / step * step;
        let page = &visible[first..(first + step).min(visible.len())];
        if let Some(index) = page
            .iter()
            .copied()
            .filter(|&i| {
                !self
                    .protected_parameters
                    .contains(&self.prompt_fields[i].name)
            })
            .min_by_key(|&i| i.abs_diff(visible[next]))
        {
            self.focus_field(index);
        }
    }

    pub(super) fn message_help(&self) -> Vec<String> {
        let line = if self.prompt_command.is_some() {
            self.prompt_error.as_deref()
        } else if self.show_output && self.command.is_empty() {
            self.output
                .iter()
                .map(String::as_str)
                .find(|line| line.starts_with("CPF"))
        } else {
            None
        };
        let Some(line) = line else { return vec![] };
        let Some(code) = line
            .get(..7)
            .filter(|s| s.starts_with("CPF") && s[3..].bytes().all(|c| c.is_ascii_digit()))
        else {
            return vec![];
        };
        let (cause, recovery) = match code {
            "CPF0000" => return vec![],
            "CPF0001" if self.prompt_command.is_some() => (
                "A required parameter is missing.",
                "Enter a value in the selected field and press Enter.",
            ),
            "CPF0002" => (
                "The value does not match a supported choice.",
                "Check Values below and correct the selected field.",
            ),
            "CPF0006" => (
                "The command or parameter syntax is invalid.",
                "Check keywords, quotes and parentheses. Specify each keyword once.",
            ),
            "CPF2204" => (
                "The current profile lacks access or the target is unavailable.",
                "Check the library, object type and effective authority with the administrator.",
            ),
            "CPF3202" => (
                "A resource is in use.",
                "Inspect active jobs and waits. Check the last outcome before retrying.",
            ),
            "CPF9802" => (
                "The requested object is unavailable or its type does not match.",
                "Use WRKOBJ to check the library, type and access rights.",
            ),
            _ => (
                "The command reported the diagnostic above.",
                "Review the job log and committed effects before retrying.",
            ),
        };
        vec![
            line.into(),
            format!("Cause: {cause}"),
            format!("Recovery: {recovery}"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{screens::Screen, session::SessionContext};
    use crossterm::event::{KeyCode, KeyEvent};
    use ratatui::{Terminal, backend::TestBackend};

    fn key(screen: &mut CommandLine, code: KeyCode) {
        screen.handle_key(KeyEvent::from(code));
    }
    fn draw(screen: &mut CommandLine, terminal: &mut Terminal<TestBackend>) -> String {
        terminal.draw(|frame| screen.render(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn prompt_modes_are_lossless_in_both_geometries() {
        for (w, h) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let original = "SBMJOB CMD(CALL PGM(T)) JOB(FIRST)";
            let mut screen = CommandLine::with_command(
                SessionContext::with_runtime(8, "unused".into()),
                Some(original),
                true,
            );
            let basic = draw(&mut screen, &mut terminal);
            assert!(
                basic.contains("Command ")
                    && basic.contains("F10=Additional")
                    && basic.contains("F11=Keywords")
            );
            assert!(!basic.contains("TIMEZONE"));
            key(&mut screen, KeyCode::F(10));
            key(&mut screen, KeyCode::F(11));
            let all = draw(&mut screen, &mut terminal);
            assert!(all.contains("CMD ") && all.contains("TIMEZONE") && all.contains("F11=Labels"));
            let zone = screen
                .prompt_fields
                .iter()
                .position(|f| f.name == "TIMEZONE")
                .unwrap();
            screen.focus_field(zone);
            for c in "UTC".chars() {
                key(&mut screen, KeyCode::Char(c));
            }
            key(&mut screen, KeyCode::F(10));
            assert!(!screen.prompt_fields[screen.prompt_index].additional);
            key(&mut screen, KeyCode::F(10));
            assert!(draw(&mut screen, &mut terminal).contains("UTC"));
            key(&mut screen, KeyCode::F(12));
            assert_eq!(screen.command, original);
            assert!(screen.prompt_command.is_none());
        }
    }

    #[test]
    fn bad_fields_never_drop_or_inject_an_argument() {
        for original in [
            "CALL PGM(A) PGM(B)",
            "CALL PGM(X) UNKNOWN(Y)",
            "CALL A PGM(B)",
            "CALL PGM(",
        ] {
            let mut screen = CommandLine::new();
            screen.command = original.into();
            screen.start_prompt();
            assert!(screen.prompt_command.is_none());
            assert!(screen.output[0].contains("CPF0006"));
            assert_eq!(screen.command, original);
        }
        let mut screen = CommandLine::new();
        screen.command = "CALL TEST".into();
        screen.start_prompt();
        assert_eq!(screen.prompt_fields[0].value, "TEST");
        screen.prompt_fields[0].value = "TEST) PARM(X".into();
        assert!(!screen.finish_prompt());
        assert_eq!(screen.command, "CALL TEST");
        let help = screen.contextual_help().join("\n");
        assert!(help.contains("CPF0006") && help.contains("Cause:") && help.contains("Recovery:"));
    }

    #[test]
    fn every_catalog_form_can_expose_each_parameter_without_dispatch() {
        for entry in l400::cmd::COMMAND_METADATA {
            let mut screen = CommandLine::with_command(
                SessionContext::with_runtime(8, "unused".into()),
                Some(entry.name),
                true,
            );
            let metadata = l400::cmd::runtime_command_metadata(entry.name).unwrap();
            assert_eq!(screen.prompt_command.as_deref(), Some(entry.name));
            assert!(
                screen
                    .visible_fields()
                    .iter()
                    .all(|&i| !screen.prompt_fields[i].additional)
            );
            key(&mut screen, KeyCode::F(10));
            assert_eq!(screen.visible_fields().len(), metadata.parameters.len());
            let mut names = std::collections::BTreeSet::new();
            for field in &screen.prompt_fields {
                assert!(names.insert(field.name), "{} {}", entry.name, field.name);
            }
            assert!(screen.take_runtime_call().is_none());
        }
    }
}
