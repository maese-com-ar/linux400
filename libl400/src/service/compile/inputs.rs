//! Explicit cataloged include snapshots. Not an automatic dependency graph.
use super::{invalid, io};
use crate::service::source::{self, CompilationMember};
use std::collections::{BTreeMap, BTreeSet};

fn names(value: &str) -> io::Result<Vec<String>> {
    let names: Vec<_> = value
        .split_whitespace()
        .map(str::to_ascii_uppercase)
        .collect();
    if names.is_empty() || names.len() > 8 {
        return Err(invalid("INCSRCMBR requires 1..8 explicit member names"));
    }
    let mut unique = BTreeSet::new();
    for name in &names {
        crate::object::validate_object_name(name).map_err(invalid)?;
        if !unique.insert(name) {
            return Err(invalid("Duplicate include member name"));
        }
    }
    Ok(names)
}

pub(super) fn read(
    fields: &BTreeMap<String, String>,
    command: &str,
) -> io::Result<Vec<CompilationMember>> {
    let spec = match (fields.get("INCSRCFILE"), fields.get("INCSRCMBR")) {
        (None, None) => return Ok(Vec::new()),
        (Some(file), Some(_)) if !matches!(command, "CRTCLPGM" | "CRTCLMOD") => {
            file.to_ascii_uppercase()
        }
        _ => {
            return Err(invalid(
                "INCSRCFILE and INCSRCMBR are required together; applies only to C/COBOL",
            ));
        }
    };
    let parts: Vec<_> = spec.split('/').collect();
    if parts.len() != 2
        || parts
            .iter()
            .any(|part| crate::object::validate_object_name(part).is_err())
    {
        return Err(invalid("Explicit LIB/SRCFILE required for includes"));
    }
    names(&fields["INCSRCMBR"])?
        .into_iter()
        .map(|member| source::read_for_compilation(&spec, &member).map_err(invalid))
        .collect()
}

pub(super) fn manifest(
    main: &CompilationMember,
    includes: &[CompilationMember],
) -> io::Result<Option<String>> {
    input_manifest(main, includes, false)
}
pub(super) fn manifest_with_main(
    main: &CompilationMember,
    includes: &[CompilationMember],
) -> io::Result<Option<String>> {
    input_manifest(main, includes, true)
}
pub(super) fn revalidate(
    fields: &BTreeMap<String, String>,
    command: &str,
    main: &CompilationMember,
    includes: &[CompilationMember],
) -> io::Result<()> {
    let current =
        source::read_for_compilation(&fields["SRCFILE"], &fields["SRCMBR"]).map_err(invalid)?;
    let headers = read(fields, command)?;
    let same = |a: &CompilationMember, b: &CompilationMember| {
        a.reference == b.reference && a.file_id == b.file_id && a.content == b.content
    };
    if !same(main, &current)
        || headers.len() != includes.len()
        || !headers.iter().zip(includes).all(|(a, b)| same(a, b))
    {
        return Err(invalid(
            "Source identity or contents changed before publication; rebuild explicitly",
        ));
    }
    Ok(())
}
fn input_manifest(
    main: &CompilationMember,
    includes: &[CompilationMember],
    force_main: bool,
) -> io::Result<Option<String>> {
    if includes.is_empty() && !force_main {
        return Ok(None);
    }
    let mut result = format!("inputs_version=1\ninput_count={}\n", includes.len() + 1);
    for (index, member) in std::iter::once(main).chain(includes.iter()).enumerate() {
        result.push_str(&format!(
            "input_{index}_source={}\ninput_{index}_file_id={}\ninput_{index}_sha256={}\n",
            member.reference,
            member.file_id,
            crate::spool::digest(member.content.as_bytes())
        ));
    }
    if result.len() > 2048 {
        return Err(invalid("Declared input manifest exceeds 2048 bytes"));
    }
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_names_reject_ambiguous_aliases_and_paths() {
        assert_eq!(names("hello COPY1 A.h").unwrap(), ["HELLO", "COPY1", "A.H"]);
        for value in ["", "a A", "../SECRET", "A/B", "*ALL", "A B C D E F G H I"] {
            assert!(names(value).is_err(), "{value}");
        }
    }
    #[test]
    fn fingerprints_cover_declared_main_and_includes_without_payload() {
        let main = CompilationMember {
            name: "MAIN".into(),
            reference: "QGPL/S(MAIN)".into(),
            file_id: "source-id".into(),
            content: "int main(void) {}".into(),
        };
        assert!(manifest(&main, &[]).unwrap().is_none());
        let explicit = manifest_with_main(&main, &[]).unwrap().unwrap();
        assert!(
            explicit.contains(
                "input_count=1\ninput_0_source=QGPL/S(MAIN)\ninput_0_file_id=source-id\n"
            )
        );
        assert!(explicit.contains(&format!(
            "input_0_sha256={}\n",
            crate::spool::digest(main.content.as_bytes())
        )));
        let include = CompilationMember {
            name: "HEADER".into(),
            reference: "QGPL/I(HEADER)".into(),
            file_id: "include-id".into(),
            content: "private body".into(),
        };
        let result = manifest(&main, &[include]).unwrap().unwrap();
        assert!(result.contains("input_count=2\n"));
        assert!(result.contains("input_1_file_id=include-id\n"));
        assert!(result.contains(&format!(
            "input_1_sha256={}\n",
            crate::spool::digest(b"private body")
        )));
        assert!(!result.contains("private body"));
    }
}
