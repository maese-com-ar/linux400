//! Keep the whole form in catalog order. F10 and F11 only change its projection.
use super::{CommandLine, PromptField};
use l400::cl::named_argument;

pub(super) fn fields(
    meta: l400::CommandMetadata,
    args: &[String],
) -> Result<Vec<PromptField>, String> {
    let mut supplied = std::collections::BTreeMap::new();
    let args = if meta.name == "STRSQL" && !args.is_empty() {
        supplied.insert(
            "STMT".to_string(),
            l400::cl::sql_statement(&args.join(" ")).map_err(|e| e.to_string())?,
        );
        &[][..]
    } else {
        args
    };
    for (position, arg) in args.iter().enumerate() {
        let named = named_argument(arg).map_err(|e| e.to_string())?;
        let (key, raw) = match named {
            Some(pair) => pair,
            None if position == 0 && !meta.parameters.is_empty() => {
                let key = match meta.name {
                    "DSPMSG" => "MSGQ",
                    "WRKOUTQ" => "OUTQ",
                    "WRKJOB" => "JOB",
                    _ => meta.parameters[0].name,
                };
                (key.into(), arg.clone())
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
    // Always expose the fields needed for a reviewed receiver action.
    // The editable OP can still change. The service validates the final set.
    let receiver_op = (meta.name == "L400JRNRCV")
        .then(|| supplied.get("OP").map(|s| s.to_ascii_uppercase()))
        .flatten()
        .unwrap_or_default();
    Ok(meta
        .parameters
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let explicit = supplied.remove(p.name);
            PromptField {
                name: p.name,
                required: p.required,
                additional: index >= 4
                    && !p.required
                    && explicit.is_none()
                    && p.name != "CONFIRM"
                    && !matches!(
                        (receiver_op.as_str(), p.name),
                        ("POINTS" | "DELETE" | "RECOVER", "RCVID")
                            | ("RECOVER", "TOFILE" | "ATUTC")
                    ),
                value: explicit.unwrap_or_else(|| p.default.into()),
            }
        })
        .collect())
}

pub(super) fn label(name: &str) -> &str {
    match name {
        "ACTION" => "Action",
        "ADDRESS" => "Network address",
        "AFTER" => "Start after",
        "AGESTEP" => "Aging interval",
        "ARG1" => "Argument 1",
        "ARG2" => "Argument 2",
        "ARG3" => "Argument 3",
        "ARG4" => "Argument 4",
        "ARG5" => "Argument 5",
        "ARG6" => "Argument 6",
        "ARG7" => "Argument 7",
        "ARG8" => "Argument 8",
        "ASMB" => "Address space (MiB)",
        "AT" => "Start date and time",
        "ATUTC" => "Commit cutoff (UTC)",
        "ATTENDED" => "Acknowledged",
        "AUT" => "Authority",
        "AUTH" => "Authority filter",
        "AUTL" => "Authorization list",
        "BEFORE" => "Before",
        "BNDDIR" => "Binding directory",
        "CLASS" => "Event class",
        "CLS" => "Job class",
        "CLSDIGEST" => "Class digest",
        "CLSID" => "Class identifier",
        "CMD" => "Command",
        "CMPVAL" => "Comparison value",
        "CONFIRM" => "Confirm operation",
        "CONTRACT" => "Service contract",
        "COUNT" => "Occurrences",
        "CPUSEC" => "CPU seconds",
        "CPUUS" => "CPU microseconds",
        "CPUWGT" => "CPU weight",
        "CURLIB" => "Current library",
        "CUROWNAUT" => "Current owner authority",
        "CURSOR" => "Cursor",
        "DATA" => "Data",
        "DATAHEX" => "Hexadecimal data",
        "DDS" => "File description",
        "DEST" => "Destination",
        "DETAIL" => "Detail level",
        "DIGEST" => "Digest",
        "DISPLAY" => "Display option",
        "DNS" => "Name server",
        "DOMAIN" => "Domain",
        "DSPF" => "Display file",
        "DSPMODE" => "Display mode",
        "DTAARA" => "Data area",
        "DTAQ" => "Data queue",
        "ENTRY" => "Entry",
        "EXPORT" => "Export",
        "FIELDS" => "Fields",
        "FILE" => "File",
        "FILTER" => "Filter",
        "FOLD" => "Repeated hour",
        "FROM" => "From",
        "FROMCLS" => "Source class",
        "FROMFILE" => "Source file",
        "FROMID" => "Starting identifier",
        "FROMJOBD" => "Source job description",
        "FROMMBR" => "Source member",
        "FROMSEQ" => "Starting sequence",
        "GATEWAY" => "Gateway",
        "GEN" => "Pool generation",
        "GRACE" => "Grace period",
        "GROUP" => "Group profile",
        "HIGHMB" => "Memory high (MiB)",
        "IDENTITY" => "Identity policy",
        "IFC" => "Network interface",
        "INCSRCFILE" => "Include source file",
        "INCSRCMBR" => "Include source member",
        "INLLIBL" => "Initial library list",
        "INLMNU" => "Initial menu",
        "IOWGT" => "I/O weight",
        "JOB" => "Job",
        "JOBD" => "Job description",
        "JOBPTY" => "Job priority",
        "JOBQ" => "Job queue",
        "KEEP" => "Entries to keep",
        "KEY" => "Key",
        "KEYHEX" => "Hexadecimal key",
        "KEYLEN" => "Key length",
        "KEYORDER" => "Key comparison",
        "LEN" => "Length",
        "LIB" => "Library",
        "LIBID" => "Library identifier",
        "LIBL" => "Library list",
        "LIMIT" => "Result limit",
        "LVL" => "Call level",
        "MAPUSER" => "Mapped profile",
        "MAXACT" => "Maximum active jobs",
        "MAXACTIVE" => "Active attempt limit",
        "MAXBYTES" => "Maximum bytes",
        "MAXENT" => "Maximum entries",
        "MAXENTRIES" => "Entry limit",
        "MAXLEN" => "Maximum length",
        "MBR" => "Member",
        "MBROPT" => "Member option",
        "MEMMB" => "Memory (MiB)",
        "MENU" => "Menu",
        "MISSED" => "Missed occurrence",
        "MODULE" => "Module",
        "MRGOVR" => "Merge overrides",
        "MSG" => "Message",
        "MSGF" => "Message file",
        "MSGID" => "Message identifier",
        "MSGKEY" => "Message key",
        "MSGQ" => "Message queue",
        "MSGTYPE" => "Message type",
        "NAME" => "Name",
        "NEWNAME" => "New name",
        "NEWOBJ" => "New object",
        "NEWOWN" => "New owner",
        "OBJ" => "Object",
        "OBJATTR" => "Object attribute",
        "OBJID" => "Object identifier",
        "OBJTYPE" => "Object type",
        "OP" => "Operation",
        "OPTION" => "Option",
        "OPTIONS" => "Menu options",
        "OUTPUT" => "Output",
        "OUTQ" => "Output queue",
        "OUTQID" => "Output queue identifier",
        "OVRSCOPE" => "Override scope",
        "PARENT" => "Parent pool",
        "PARGEN" => "Parent generation",
        "PARM" => "Parameters",
        "PARMS" => "Parameter count",
        "PARMVAR" => "Parameter variables",
        "PEEK" => "Peek only",
        "PGM" => "Program",
        "PIDS" => "Process limit",
        "PLAN" => "Plan",
        "POOL" => "Pool",
        "POS" => "Starting position",
        "POSITION" => "Position",
        "PRTF" => "Printer file",
        "QUEUEID" => "Queue identifier",
        "RCDFMT" => "Record format",
        "RCDLEN" => "Record length",
        "RCDSRCFILE" => "Record source file",
        "RCDSRCMBR" => "Record source member",
        "RCV" => "Receiver",
        "RCVFMT" => "Receive format",
        "RCVID" => "Receiver identifier",
        "REPAIR" => "Repair",
        "REPEAT" => "Repeat",
        "REPLACE" => "Replace",
        "RESULTVAR" => "Result variable",
        "RETAIN" => "Retention days",
        "REV" => "Revision",
        "REVIEW" => "Review token",
        "REVISION" => "Revision",
        "RMV" => "Remove",
        "ROUTING" => "Routing",
        "RPTSRCFILE" => "Report source file",
        "RPTSRCMBR" => "Report source member",
        "RPY" => "Reply",
        "RTG" => "Routing entry",
        "RTGDTA" => "Routing data",
        "RTNDAYS" => "Retention days",
        "RUNPTY" => "Run priority",
        "SAVF" => "Save file",
        "SBS" => "Subsystem",
        "SBSID" => "Subsystem identifier",
        "SCOPE" => "Scope",
        "SEQ" => "Sequence",
        "SERIES" => "Series",
        "SESSION" => "Session",
        "SEV" => "Severity",
        "SHA256" => "SHA-256 digest",
        "SPCAUT" => "Special authority",
        "SPLF" => "Spooled file",
        "SQLPREFIX" => "SQL prefix",
        "SRCFILE" => "Source file",
        "SRCFMT" => "Source format",
        "SRCLIB" => "Source library",
        "SRCMBR" => "Source member",
        "SRCTYPE" => "Source type",
        "SRVPGM" => "Service program",
        "STATE" => "State",
        "STATUS" => "Status",
        "SQL" | "STMT" => "SQL statement",
        "SYSVAL" => "System value",
        "TEXT" => "Description",
        "TIMEOUT" => "Time limit",
        "TIMEZONE" => "Time zone",
        "TOFILE" => "Target file",
        "TOLIB" => "Target library",
        "TOMBR" => "Target member",
        "TOMSGQ" => "Target message queue",
        "TOOBJ" => "Target object",
        "TOREVISION" => "Target revision",
        "TYPE" => "Type",
        "UID" => "User identifier",
        "USER" => "User",
        "USRPRF" => "User profile",
        "UNIQUE" => "Unique key",
        "VALUES" => "Record values",
        "RRN" => "Relative record number",
        "LOCK" => "Record lock",
        "VALUE" => "Value",
        "WAIT" => "Wait time",
        "WINDOW" => "Scheduling window",
        "WTR" => "Writer",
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
    fn application_command_prompt_keeps_qualified_name_and_quoted_arguments() {
        for (w, h) in [(80, 24), (132, 27)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let original = "APP/SHOW PARM('two words' 'O''Brien')";
            let mut screen = CommandLine::with_command(
                SessionContext::with_runtime(8, "unused".into()),
                Some(original),
                true,
            );
            key(&mut screen, KeyCode::F(11));
            let frame = draw(&mut screen, &mut terminal);
            assert!(frame.contains("PARM"));
            assert!(screen.finish_prompt());
            assert_eq!(screen.command, original);
        }
        for bad in [
            "QSYS/SHOW",
            "QTEMP/SHOW",
            "APP/../PROGRAM",
            "APP/*",
            "/A",
            "B/",
            "APP/LONGCOMMAND",
        ] {
            assert!(l400::cmd::application_command(bad).is_none());
        }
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
    fn sql_and_positional_queue_prompts_keep_the_intended_parameter() {
        let sql = "SELECT  coalesce('D''Ángelo', $$A  B$$) WHERE 1=1";
        for input in [
            format!("STRSQL {sql}"),
            format!("strsql stmt({})", l400::cl::quote_value(sql)),
        ] {
            let mut screen = CommandLine::with_command(
                SessionContext::with_runtime(8, "unused".into()),
                Some(&input),
                true,
            );
            assert_eq!(screen.prompt_fields[0].value, sql);
            assert!(screen.finish_prompt());
            assert_eq!(screen.command, format!("STRSQL {sql}"));
            assert_eq!(
                crate::cl_parser::checked_command(&screen.command).unwrap()[1],
                sql
            );
        }
        let screen = CommandLine::with_command(
            SessionContext::with_runtime(8, "unused".into()),
            Some("DSPMSG QSYS/QSYSOPR"),
            true,
        );
        assert_eq!(
            screen
                .prompt_fields
                .iter()
                .find(|p| p.name == "MSGQ")
                .unwrap()
                .value,
            "QSYS/QSYSOPR"
        );
    }

    #[test]
    fn every_runtime_example_can_be_opened_without_losing_arguments() {
        let mut failures = Vec::new();
        for entry in l400::cmd::COMMAND_METADATA {
            let examples = l400::cmd::runtime_command_examples(entry.name);
            assert!(!examples.is_empty(), "Missing example for {}", entry.name);
            for example in examples {
                let mut form = CommandLine::with_command(
                    SessionContext::with_runtime(8, "unused".into()),
                    Some(example),
                    true,
                );
                if form.prompt_command.as_deref() != Some(entry.name) {
                    failures.push(format!("{example}: {:?}", form.output));
                    continue;
                }
                let fields: Vec<_> = form
                    .prompt_fields
                    .iter()
                    .map(|p| (p.name, p.value.clone()))
                    .collect();
                key(&mut form, KeyCode::F(10));
                key(&mut form, KeyCode::F(11));
                assert!(form.take_runtime_call().is_none());
                if !form.finish_prompt() {
                    failures.push(format!("{example}: {:?}", form.prompt_error));
                    continue;
                }
                form.start_prompt();
                let after: Vec<_> = form
                    .prompt_fields
                    .iter()
                    .map(|p| (p.name, p.value.clone()))
                    .collect();
                if fields != after {
                    failures.push(format!("{example} changed to {}", form.command));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{}",
            failures.join(
                "
"
            )
        );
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
                let caption = label(field.name);
                assert_ne!(caption, field.name, "Missing label for {}", field.name);
                assert!(caption.len() <= 24, "{caption}");
            }
            assert!(screen.take_runtime_call().is_none());
        }
    }
}
