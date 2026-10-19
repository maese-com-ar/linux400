use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub(crate) const MAX_FILES: usize = 128;
#[derive(Debug)]
pub(crate) struct Input {
    pub source: PathBuf,
    pub destination: String,
    pub name: String,
    pub mode: u32,
}
#[derive(Debug)]
pub(crate) struct Options {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub target: String,
    pub release_date: String,
    pub files: Vec<Input>,
    pub output: PathBuf,
}
fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}
pub(crate) fn destination(value: &str) -> bool {
    value.starts_with('/')
        && value.len() <= 4096
        && !value.ends_with('/')
        && !value
            .chars()
            .any(|c| c.is_control() || ['"', '\\'].contains(&c))
        && value[1..]
            .split('/')
            .all(|v| !v.is_empty() && v != "." && v != "..")
}
fn date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| [4, 7].contains(&i) || b.is_ascii_digit())
    {
        return false;
    }
    let year = value[..4].parse::<u32>().unwrap();
    let month = value[5..7].parse::<usize>().unwrap();
    let day = value[8..].parse::<u32>().unwrap();
    if year == 0 || !(1..=12).contains(&month) {
        return false;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    day > 0 && day <= days[month - 1]
}
impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut values = BTreeMap::<String, String>::new();
        let mut raw_files = vec![];
        let mut at = 0;
        while at < args.len() {
            let key = &args[at];
            at += 1;
            if ![
                "--id",
                "--name",
                "--origin-version",
                "--target-version",
                "--release-date",
                "--files",
                "--output",
            ]
            .contains(&key.as_str())
                || values.contains_key(key)
            {
                return Err(format!("Unknown or duplicate option {key}"));
            }
            if key == "--files" {
                let first = at;
                while at < args.len() && !args[at].starts_with("--") {
                    raw_files.push(args[at].as_str());
                    at += 1;
                    if raw_files.len() > MAX_FILES {
                        return Err("At most128 files allowed".into());
                    }
                }
                if at == first {
                    return Err("--files requires source:destination[:mode]".into());
                }
                values.insert(key.clone(), String::new());
            } else {
                let value = args
                    .get(at)
                    .filter(|v| !v.is_empty() && !v.starts_with("--"))
                    .ok_or_else(|| format!("{key} requires a value"))?;
                values.insert(key.clone(), value.clone());
                at += 1;
            }
        }
        let required = |key: &str| {
            values
                .get(key)
                .cloned()
                .ok_or_else(|| format!("{key} is required"))
        };
        let id = required("--id")?;
        let name = required("--name")?;
        let target = required("--target-version")?;
        let output = PathBuf::from(required("--output")?);
        let origin = values.get("--origin-version").cloned().unwrap_or_default();
        let release_date = values.get("--release-date").cloned().unwrap_or_default();
        if !token(&id)
            || !token(&target)
            || (!origin.is_empty() && !token(&origin))
            || name.is_empty()
            || name.len() > 512
            || name.chars().any(char::is_control)
            || (!release_date.is_empty() && !date(&release_date))
        {
            return Err("Invalid package ID/name/version/date".into());
        }
        if raw_files.is_empty() {
            return Err("At least one source file required".into());
        }
        let mut files = vec![];
        let mut names = BTreeSet::new();
        let mut destinations = BTreeSet::new();
        for raw in raw_files {
            let parts = raw.split(':').collect::<Vec<_>>();
            if !(2..=3).contains(&parts.len()) || parts[0].is_empty() || !destination(parts[1]) {
                return Err("Each file requires source:absolute-normal-destination[:mode]".into());
            }
            let source = PathBuf::from(parts[0]);
            let name = source
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| token(n))
                .ok_or("Archive basename requires an ASCII token1..128")?
                .to_string();
            let mode_text = parts.get(2).copied().unwrap_or("644");
            if mode_text.is_empty()
                || mode_text.len() > 4
                || !mode_text.bytes().all(|b| (b'0'..=b'7').contains(&b))
            {
                return Err("File mode requires octal0000..0777".into());
            }
            let mode = u32::from_str_radix(mode_text, 8).map_err(|e| e.to_string())?;
            if mode > 0o777 {
                return Err("File mode cannot contain setid/sticky bits".into());
            }
            if !names.insert(name.clone()) || !destinations.insert(parts[1].to_string()) {
                return Err("Duplicate archive basename or destination".into());
            }
            files.push(Input {
                source,
                destination: parts[1].into(),
                name,
                mode,
            });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        if output.file_name().is_none()
            || output.as_os_str().len() > 4096
            || output == Path::new(".")
            || output.to_string_lossy().ends_with('/')
        {
            return Err("Output requires a package filename".into());
        }
        Ok(Self {
            id,
            name,
            origin,
            target,
            release_date,
            files,
            output,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args() -> Vec<String> {
        [
            "--id",
            "PTF1",
            "--name",
            "Fix \"read\" José",
            "--target-version",
            "0.2.1",
            "--files",
            "/tmp/source:/l400/QGPL/DEST:640",
            "--output",
            "/private/package.tar.gz",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }
    #[test]
    fn exact_mapping_modes_and_metadata_are_preserved_without_defaults_for_output_or_date() {
        let options = Options::parse(&args()).unwrap();
        assert_eq!(options.files[0].destination, "/l400/QGPL/DEST");
        assert_eq!(options.files[0].mode, 0o640);
        assert!(options.release_date.is_empty());
        let mut missing = args();
        missing.truncate(missing.len() - 2);
        assert!(Options::parse(&missing).is_err());
        let mut duplicate = args();
        duplicate.extend(["--id".into(), "OTHER".into()]);
        assert!(Options::parse(&duplicate).is_err());
    }
    #[test]
    fn paths_modes_aliases_dates_and_package_limits_reject_ambiguity() {
        for path in [
            "relative", "/", "/a/../b", "/a/./b", "//a", "/a//b", "/a/", "/a\nb", "/a\"b", "/a\\b",
        ] {
            assert!(!destination(path), "{path}");
        }
        for mode in ["888", "4755", "1755", "-1", ""] {
            let mut values = args();
            values[7] = format!("/tmp/source:/safe:{mode}");
            assert!(Options::parse(&values).is_err(), "{mode}");
        }
        for (value, valid) in [
            ("2024-02-29", true),
            ("2000-02-29", true),
            ("1900-02-29", false),
            ("2026-02-29", false),
            ("2026-13-01", false),
            ("0000-01-01", false),
        ] {
            assert_eq!(date(value), valid, "{value}");
        }
        let mut duplicate = args();
        duplicate.insert(8, "/other/source:/different".into());
        assert!(Options::parse(&duplicate).is_err());
        let mut duplicate = args();
        duplicate.insert(8, "/other/different:/l400/QGPL/DEST".into());
        assert!(Options::parse(&duplicate).is_err());
        let mut excess = args();
        for i in 0..MAX_FILES {
            excess.insert(8, format!("/tmp/file{i}:/safe/{i}"));
        }
        assert!(Options::parse(&excess).is_err());
    }
}
