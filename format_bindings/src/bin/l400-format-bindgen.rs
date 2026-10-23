use l400_format_bindings::{Kind, RecordBinding, validate_c_prefix, validate_cobol_prefix};
use std::io::{Read, Write};

const HELP: &str = "Usage: l400-format-bindgen --kind dspf|prtf --format NAME --prefix name [--language c|cobol] [--part record|storage|procedures] < source.dds\nGenerate a C11 header (default), or free-format COBOL COPY parts with --language cobol --part.\nThe source is read from stdin only, at most 65536 bytes. No runtime connection.\n";

fn generate(args: &[String], input: &mut impl Read) -> Result<String, String> {
    if args == ["--help"] {
        return Ok(HELP.into());
    }
    let mut kind = None;
    let mut format = None;
    let mut prefix = None;
    let mut language = None;
    let mut part = None;
    for pair in args.chunks(2) {
        if pair.len() != 2 {
            return Err("Each option requires a value; use --help".into());
        }
        match pair[0].as_str() {
            "--kind" if kind.is_none() => {
                kind = Some(match pair[1].as_str() {
                    "dspf" => Kind::Display,
                    "prtf" => Kind::Printer,
                    _ => return Err("--kind requires dspf or prtf".into()),
                })
            }
            "--format" if format.is_none() => format = Some(pair[1].as_str()),
            "--prefix" if prefix.is_none() => prefix = Some(pair[1].as_str()),
            "--language" if language.is_none() => language = Some(pair[1].as_str()),
            "--part" if part.is_none() => part = Some(pair[1].as_str()),
            _ => return Err("Unknown or repeated option; use --help".into()),
        }
    }
    let kind = kind.ok_or("--kind is required")?;
    let format = format.ok_or("--format is required")?;
    let prefix = prefix.ok_or("--prefix is required")?;
    let language = language.unwrap_or("c");
    match (language, part) {
        ("c", None) => validate_c_prefix(prefix),
        ("cobol", Some("record" | "storage" | "procedures")) => validate_cobol_prefix(prefix),
        _ => return Err(
            "Use --language c without --part, or --language cobol --part record|storage|procedures"
                .into(),
        ),
    }
    .map_err(|e| e.to_string())?;
    if format.is_empty()
        || format.len() > 10
        || !format.as_bytes()[0].is_ascii_uppercase()
        || !format
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err("--format requires 1-10 A-Z/0-9/_ characters, starting with a letter".into());
    }
    let mut source = String::new();
    input
        .take(65537)
        .read_to_string(&mut source)
        .map_err(|e| format!("Cannot read source: {e}"))?;
    let binding = RecordBinding::compile(kind, &source, format).map_err(|e| e.to_string())?;
    if language == "c" {
        return binding.c_header(prefix).map_err(|e| e.to_string());
    }
    let generated = binding.cobol_bindings(prefix).map_err(|e| e.to_string())?;
    Ok(match part.expect("validated part") {
        "record" => generated.record,
        "storage" => generated.storage,
        _ => generated.procedures,
    })
}

fn main() -> std::process::ExitCode {
    let args = match std::env::args_os()
        .skip(1)
        .map(|s| s.into_string())
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(args) => args,
        Err(_) => {
            eprintln!("l400-format-bindgen: arguments must be text");
            return std::process::ExitCode::from(2);
        }
    };
    match generate(&args, &mut std::io::stdin().lock()) {
        Ok(text) => match std::io::stdout().lock().write_all(text.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("l400-format-bindgen: cannot write output: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("l400-format-bindgen: {e}");
            std::process::ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct NoRead;
    impl Read for NoRead {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("Arguments must be checked before stdin");
        }
    }
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn help_does_not_read_source() {
        assert!(
            generate(&args(&["--help"]), &mut NoRead)
                .unwrap()
                .contains("C11")
        );
    }
    #[test]
    fn invalid_options_are_rejected_before_reading_source() {
        for values in [
            vec![],
            vec!["--kind"],
            vec!["--kind", "c"],
            vec!["--kind", "dspf", "--kind", "prtf"],
            vec!["--wat", "x"],
            vec!["--kind", "dspf", "--format", "X", "--prefix", "BAD"],
            vec!["--kind", "dspf", "--format", "bad", "--prefix", "good"],
        ] {
            assert!(generate(&args(&values), &mut NoRead).is_err());
        }
    }
    #[test]
    fn real_source_is_compiled_into_a_header() {
        let source = include_bytes!("../../../examples/order_entry_memory/display.dds");
        let generated = generate(
            &args(&[
                "--kind",
                "dspf",
                "--format",
                "ITEM",
                "--prefix",
                "ordapp_item",
            ]),
            &mut source.as_slice(),
        )
        .unwrap();
        assert!(generated.contains("ordapp_item_record_v1"));
        assert!(generated.contains("ordapp_item_set_QTY"));
    }
    #[test]
    fn invalid_or_oversized_source_produces_no_header() {
        let options = args(&[
            "--kind",
            "dspf",
            "--format",
            "ITEM",
            "--prefix",
            "ordapp_item",
        ]);
        for source in [b"invalid".to_vec(), vec![b' '; 65537], vec![0xff]] {
            assert!(generate(&options, &mut source.as_slice()).is_err());
        }
    }
    #[test]
    fn cobol_requires_explicit_part_and_validates_options_before_stdin() {
        let base = ["--kind", "dspf", "--format", "ITEM", "--prefix", "ORD-ITEM"];
        for suffix in [
            vec!["--language", "cobol"],
            vec!["--language", "other"],
            vec!["--part", "record"],
            vec!["--language", "cobol", "--part", "bad"],
        ] {
            let mut values = base.to_vec();
            values.extend(suffix);
            assert!(generate(&args(&values), &mut NoRead).is_err());
        }
    }
    #[test]
    fn cobol_cli_selects_each_real_copy_part() {
        let source = include_bytes!("../../../examples/order_entry_memory/display.dds");
        for (part, expected) in [
            ("record", "01 ORD-ITEM-RECORD."),
            ("storage", "ORD-ITEM-EXPECTED-SCHEMA."),
            ("procedures", "ORD-ITEM-SET-QTY."),
        ] {
            let text = generate(
                &args(&[
                    "--kind",
                    "dspf",
                    "--format",
                    "ITEM",
                    "--prefix",
                    "ORD-ITEM",
                    "--language",
                    "cobol",
                    "--part",
                    part,
                ]),
                &mut source.as_slice(),
            )
            .unwrap();
            assert!(text.contains(expected));
        }
    }
}
