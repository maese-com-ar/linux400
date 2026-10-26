//! Canonical RPG entry descriptor. Data only: no parser, filesystem or runtime.
pub const MAX_BINDINGS: usize = 8192;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDescriptor {
    pub profile: String,
    pub prefix: String,
    pub source_sha256: String,
    pub parameters: Vec<String>,
    pub results: Vec<String>,
}

pub fn sha256_text(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn names(value: &str) -> Result<Vec<String>, String> {
    if value == "-" {
        return Ok(vec![]);
    }
    let names = value.split(',').map(str::to_owned).collect::<Vec<_>>();
    if names.len() > 64
        || names.iter().any(|n| {
            n.is_empty()
                || n.len() > 65
                || !n
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
        })
        || names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != names.len()
    {
        return Err("Invalid/duplicate entry names".into());
    }
    Ok(names)
}
impl EntryDescriptor {
    /// Check the same canonical wire format on either side of the worker boundary.
    pub fn validate(&self) -> Result<(), String> {
        let decoded = Self::from_manifest(&self.manifest())?;
        if decoded != *self {
            return Err("Noncanonical entry bindings".into());
        }
        Ok(())
    }
    pub fn manifest(&self) -> String {
        let list = |v: &[String]| {
            if v.is_empty() {
                "-".into()
            } else {
                v.join(",")
            }
        };
        format!(
            "L400RPGARGV1\nPROFILE {}\nPREFIX {}\nSOURCE_SHA256 {}\nPARAMETERS {}\nRESULTS {}\nEND\n",
            self.profile,
            self.prefix,
            self.source_sha256,
            list(&self.parameters),
            list(&self.results)
        )
    }
    pub fn from_manifest(text: &str) -> Result<Self, String> {
        if text.len() > MAX_BINDINGS {
            return Err("Entry bindings exceed8KiB".into());
        }
        let lines = text.split('\n').collect::<Vec<_>>();
        if lines.len() != 8
            || lines[0] != "L400RPGARGV1"
            || lines[6] != "END"
            || !lines[7].is_empty()
        {
            return Err("Invalid entry bindings envelope".into());
        }
        let field = |n: usize, key: &str| {
            lines[n]
                .strip_prefix(key)
                .ok_or_else(|| "Missing or unordered entry binding field".to_string())
        };
        let profile = field(1, "PROFILE ")?;
        if !matches!(profile, "free" | "column" | "records") {
            return Err("Unknown entry profile".into());
        }
        let prefix = field(2, "PREFIX ")?;
        if prefix.is_empty()
            || prefix.len() > 64
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err("Invalid entry prefix".into());
        }
        let source_sha256 = field(3, "SOURCE_SHA256 ")?;
        if !sha256_text(source_sha256) {
            return Err("Invalid source SHA256".into());
        }
        let out = Self {
            profile: profile.into(),
            prefix: prefix.into(),
            source_sha256: source_sha256.into(),
            parameters: names(field(4, "PARAMETERS ")?)?,
            results: names(field(5, "RESULTS ")?)?,
        };
        if out.manifest() != text {
            return Err("Noncanonical entry bindings".into());
        }
        Ok(out)
    }
}
