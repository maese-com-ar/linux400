//! Managed COBOL construction records. No authority/signature/backend attestation.
use super::{compiler, invalid, io, object};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Descriptor {
    pub manifest_sha256: String,
}
fn take<'a>(fields: &mut BTreeMap<&str, &'a str>, key: &str) -> io::Result<&'a str> {
    fields
        .remove(key)
        .ok_or_else(|| invalid("Incomplete COBOL module construction record"))
}
fn number(text: &str, maximum: usize) -> io::Result<usize> {
    let n = text.parse::<usize>().map_err(invalid)?;
    if n > maximum || text != n.to_string() {
        return Err(invalid("Invalid COBOL module count/size"));
    }
    Ok(n)
}
fn sha(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn reference(text: &str) -> bool {
    text.split_once('(')
        .and_then(|(f, m)| Some((f.split_once('/')?, m.strip_suffix(')')?)))
        .is_some_and(|((l, f), m)| {
            [l, f, m]
                .into_iter()
                .all(|n| object::validate_object_name(n).is_ok())
        })
}
pub(super) fn parse(manifest: &str, actual_size: usize) -> io::Result<Descriptor> {
    if manifest.len() > 4096 {
        return Err(invalid("COBOL module descriptor exceeds 4096 bytes"));
    }
    let mut fields = BTreeMap::new();
    for line in manifest.lines() {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| invalid("Malformed COBOL module descriptor"))?;
        if fields.insert(key, value).is_some() {
            return Err(invalid("Duplicate COBOL module field"));
        }
    }
    if take(&mut fields, "manifest_version")? != "1"
        || take(&mut fields, "toolchain")? != "cob400c"
        || take(&mut fields, "inputs_version")? != "1"
        || take(&mut fields, "module_origin")? != "CRTCBLMOD"
        || take(&mut fields, "module_abi")? != compiler::COBOL_MODULE_ABI
        || !matches!(take(&mut fields, "module_format")?, "*FREE" | "*FIXED")
    {
        return Err(invalid(
            "COBOL module requires CRTCBLMOD native source record",
        ));
    }
    let version = take(&mut fields, "toolchain_version")?;
    let size = number(take(&mut fields, "size")?, compiler::MAX_NATIVE_MODULE)?;
    if version.is_empty()
        || version.len() > 64
        || !version.bytes().all(|b| b.is_ascii_graphic())
        || size < 64
        || size != actual_size
        || !sha(take(&mut fields, "checksum")?)
    {
        return Err(invalid("Invalid COBOL module constructor"));
    }
    let main = take(&mut fields, "source")?;
    let count = number(take(&mut fields, "input_count")?, 9)?;
    if count == 0 {
        return Err(invalid("COBOL module requires source snapshots"));
    }
    let mut references = BTreeSet::new();
    for i in 0..count {
        let source = take(&mut fields, &format!("input_{i}_source"))?;
        let id = take(&mut fields, &format!("input_{i}_file_id"))?;
        if !reference(source)
            || !references.insert(source)
            || (i == 0 && source != main)
            || id.is_empty()
            || id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_graphic() && b != b'=')
            || !sha(take(&mut fields, &format!("input_{i}_sha256"))?)
        {
            return Err(invalid("Invalid COBOL module source snapshot"));
        }
    }
    if !fields.is_empty() {
        return Err(invalid("Unknown or incomplete COBOL module fields"));
    }
    Ok(Descriptor {
        manifest_sha256: crate::spool::digest(manifest.as_bytes()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn valid() -> String {
        format!(
            "manifest_version=1\ntoolchain=cob400c\ntoolchain_version=0.2.0\nsize=64\nchecksum={}\nsource=L/S(M)\ninputs_version=1\ninput_count=2\ninput_0_source=L/S(M)\ninput_0_file_id=same-file-id\ninput_0_sha256={}\ninput_1_source=L/S(COPY)\ninput_1_file_id=same-file-id\ninput_1_sha256={}\nmodule_origin=CRTCBLMOD\nmodule_abi=gnucobol-native\nmodule_format=*FREE\n",
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64)
        )
    }
    #[test]
    fn exact_source_and_copy_records_preserve_whole_descriptor_digest() {
        let text = valid();
        assert_eq!(
            parse(&text, 64).unwrap().manifest_sha256,
            crate::spool::digest(text.as_bytes())
        );
        assert!(parse(&text.replace("*FREE", "*FIXED"), 64).is_ok());
        assert!(parse(&text, 65).is_err());
    }
    #[test]
    fn unsupported_ambiguous_and_incomplete_native_records_are_not_adopted() {
        let text = valid();
        for (from, to) in [
            ("module_origin=CRTCBLMOD", "module_origin=CLI"),
            ("module_abi=gnucobol-native", "module_abi=portable"),
            ("module_format=*FREE", "module_format=free"),
            ("input_count=2", "input_count=02"),
            ("input_count=2", "input_count=1"),
            ("input_count=2", "input_count=10"),
            ("source=L/S(M)\n", "source=L/S(OTHER)\n"),
            ("input_1_source=L/S(COPY)", "input_1_source=L/S(M)"),
            ("input_1_file_id=same-file-id", "input_1_file_id="),
            ("toolchain_version=0.2.0", "toolchain_version=bad version"),
            ("size=64", "size=63"),
        ] {
            assert!(parse(&text.replacen(from, to, 1), 64).is_err(), "{from}");
        }
        for extra in [
            "module_entry=INVENTED\n",
            "module_format=*FREE\n",
            "unknown=1\n",
        ] {
            assert!(parse(&(text.clone() + extra), 64).is_err());
        }
        assert!(parse(&"X".repeat(4097), 64).is_err());
    }
}
