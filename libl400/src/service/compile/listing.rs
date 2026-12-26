//! Bounded private compiler listing, independent of catalog publication.
use std::io;

fn section(output: &mut String, title: &str, text: &str, limit: usize) {
    output.push_str(title);
    output.push('\n');
    let start = output.len();
    for character in text.chars() {
        let character = if character.is_control() && !matches!(character, '\n' | '\t') {
            ' '
        } else {
            character
        };
        if output.len() - start + character.len_utf8() > limit {
            output.push_str("\n[Section truncated]\n");
            return;
        }
        output.push(character);
    }
    output.push('\n');
}

pub(super) fn render(
    command: &str,
    program: &str,
    source_reference: &str,
    inputs: Option<&str>,
    source: &str,
    format: &str,
    outcome: &io::Result<(Vec<u8>, String)>,
) -> String {
    let (result, artifact, diagnostics) = match outcome {
        Ok((bytes, diagnostics)) => (
            "ARTIFACT_READY",
            crate::spool::digest(bytes),
            diagnostics.clone(),
        ),
        Err(error) => ("ERROR", "NONE".into(), error.to_string()),
    };
    let mut output = format!(
        "LINUX400_COMPILER_LISTING_V1\nCOMMAND={command}\nPGM={program}\nSOURCE={source_reference}\nSRCFMT={format}\nSOURCE_BYTES={}\nSOURCE_SHA256={}\nCOMPILER_RESULT={result}\nARTIFACT_SHA256={artifact}\nPROGRAM_PUBLICATION=NOT_CERTIFIED\nSource and diagnostics below are bounded snapshots. No IBM listing compatibility.\n",
        source.len(),
        crate::spool::digest(source.as_bytes()),
    );
    if let Some(inputs) = inputs {
        output.push_str("DECLARED_INPUT_SNAPSHOTS\n");
        output.push_str(inputs);
    }
    section(&mut output, "--- SOURCE ---", source, 24 * 1024);
    section(&mut output, "--- DIAGNOSTICS ---", &diagnostics, 36 * 1024);
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listing_bounds_utf8_and_controls_but_hashes_complete_source() {
        let source = "é\u{1b}\n".repeat(30000);
        let outcome = Err(io::Error::other("例\u{7}".repeat(70000)));
        let result = render(
            "CRTPGM",
            "QGPL/P",
            "QGPL/S(M)",
            None,
            &source,
            "*FREE",
            &outcome,
        );
        assert!(result.len() < 65536);
        assert_eq!(result.matches("[Section truncated]").count(), 2);
        assert!(result.contains(&format!(
            "SOURCE_SHA256={}",
            crate::spool::digest(source.as_bytes())
        )));
        assert!(result.contains("COMPILER_RESULT=ERROR\nARTIFACT_SHA256=NONE"));
        assert!(
            !result
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        );
    }
    #[test]
    fn ready_artifact_is_not_a_program_publication_receipt() {
        let result = render(
            "CRTCLPGM",
            "QGPL/P",
            "QGPL/S(M)",
            None,
            "PGM\nENDPGM",
            "*FREE",
            &Ok((vec![1, 2, 3], "warning".into())),
        );
        assert!(result.contains("COMPILER_RESULT=ARTIFACT_READY"));
        assert!(result.contains(&format!(
            "ARTIFACT_SHA256={}",
            crate::spool::digest(&[1, 2, 3])
        )));
        assert!(result.contains("PROGRAM_PUBLICATION=NOT_CERTIFIED"));
    }
}
