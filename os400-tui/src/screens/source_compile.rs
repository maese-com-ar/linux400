//! One source-type dispatch shared by PDM and SEU.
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
        "CLP" | "CLLE" => ("CRTCLPGM", "PGM"),
        "C" => ("CRTPGM", "PGM"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiling_programs_replaces_the_previous_generation() {
        for kind in ["C", "CLP", "CLLE", "CBL", "CBLLE", "COB", "COBOL"] {
            assert!(
                command("QGPL", "SRC", "MAIN", kind)
                    .unwrap()
                    .ends_with(" REPLACE(*YES)")
            );
        }
        for kind in ["PF", "LF"] {
            assert!(
                !command("QGPL", "SRC", "MAIN", kind)
                    .unwrap()
                    .contains("REPLACE")
            );
        }
        assert!(command("QGPL", "SRC", "MAIN", "UNKNOWN").is_none());
    }
}
