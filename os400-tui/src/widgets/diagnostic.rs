//! F1 guidance for the diagnostic already on the screen. Do not read a job
//! log, query another session or execute a command to supply this text.
use super::sanitize_runtime_message;

pub(crate) fn help(status: &str, prompting: bool) -> Vec<String> {
    let Some((code, text)) = status.split_once([' ', ':']) else {
        return Vec::new();
    };
    if code.len() != 7
        || !code.starts_with("CPF")
        || !code[3..].bytes().all(|c| c.is_ascii_digit())
        || code == "CPF0000"
    {
        return Vec::new();
    }
    // Interpret only the service's structured prefix. Tokens in a parameter
    // value or free-form user message are not SQL diagnostics.
    let sqlstate = (code == "CPF0001" && !prompting)
        .then(|| text.strip_prefix("SQLSTATE ")?.split_whitespace().next())
        .flatten();
    let (cause, recovery) = match (code, sqlstate) {
        (_, Some("02000")) => (
            "The request no longer matches a current row.",
            "Use F5 to read the current data. Check the record and any other changes before editing again.",
        ),
        (_, Some("42P01")) | ("CPF9801", _) => (
            "The selected file or object could not be found.",
            "Use WRKOBJ to check the qualified name and type. QTEMP belongs to the current job.",
        ),
        (_, Some("23505")) => (
            "The write would create a duplicate key.",
            "Review the existing record and the last commit. Check the key before entering another write.",
        ),
        (_, Some("23502" | "23503" | "23514")) => (
            "The record violates a data constraint.",
            "Use DSPFFD to check required fields and review related records before correcting the input.",
        ),
        (_, Some("25P01")) => (
            "The current job has no active transaction.",
            "Use STRCMTCTL in this job before requesting record locks. End with COMMIT or ROLLBACK.",
        ),
        (_, Some("25P02")) => (
            "A previous operation failed in this transaction.",
            "Read the first diagnostic. Review uncommitted work before using ROLLBACK to discard it.",
        ),
        (_, Some("40001" | "40P01")) => (
            "A conflict between concurrent transactions interrupted this operation.",
            "Check transaction state and the job log. Reconcile previous effects before restarting the unit of work.",
        ),
        (_, Some("40003" | "08007")) => (
            "The outcome of the request is unknown.",
            "Check the journal and committed records with the operator. Do not submit the request again until reconciled.",
        ),
        ("CPF0001", _) if prompting => (
            "A required parameter is missing.",
            "Enter a value in the selected field and press Enter.",
        ),
        ("CPF0002", _) if prompting => (
            "The value does not match a supported choice.",
            "Check Values below and correct the selected field.",
        ),
        ("CPF0006", _) => (
            "The command or parameter syntax is invalid.",
            "Check keywords, quotes and parentheses. Specify each keyword once.",
        ),
        ("CPF2204" | "CPF9802", _) | (_, Some("42501")) => (
            "The target is unavailable or the current profile lacks access.",
            "Check the qualified name and type with WRKOBJ. Ask the administrator to review effective authority.",
        ),
        ("CPF3202", _) | (_, Some("55P03")) => (
            "A resource is in use.",
            "Inspect active jobs and waits with WRKACTJOB. Check the last outcome before retrying.",
        ),
        _ => (
            "The command reported the diagnostic above.",
            "Review the job log and committed effects before retrying.",
        ),
    };
    let first_line = status.lines().next().unwrap_or_default();
    let line = sanitize_runtime_message(first_line)
        .chars()
        .filter(|c| !c.is_control())
        .take(1024)
        .collect();
    vec![
        line,
        format!("Cause: {cause}"),
        format!("Recovery: {recovery}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlstate_prefix_selects_guidance_without_interpreting_arbitrary_text() {
        for (state, instruction) in [
            ("02000", "F5"),
            ("42P01", "QTEMP"),
            ("23505", "key"),
            ("23514", "DSPFFD"),
            ("25P01", "STRCMTCTL"),
            ("25P02", "ROLLBACK"),
            ("40001", "unit of work"),
            ("40P01", "unit of work"),
            ("40003", "Do not submit"),
            ("08007", "Do not submit"),
            ("42501", "authority"),
            ("55P03", "WRKACTJOB"),
        ] {
            let text = format!("CPF0001 SQLSTATE {state} (Session/NotSent): sample");
            let h = help(&text, false);
            assert_eq!(h[0], text);
            assert!(h[1].starts_with("Cause: ") && h[2].contains(instruction));
            assert!(help(&text, true)[1].contains("parameter"));
        }
        let arbitrary = help("CPF0001 value SQLSTATE 25P02\u{1b}\nother", false);
        assert!(!arbitrary[0].contains(['\u{1b}', '\n']));
        assert!(!arbitrary[2].contains("ROLLBACK"));
        for status in [
            "CPF0000 SQLSTATE 25P02",
            "CPF0001A other",
            "CPF０01 x",
            "error",
        ] {
            assert!(help(status, false).is_empty());
        }
    }
}
