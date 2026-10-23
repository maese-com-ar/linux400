//! Thin local build associations: explicit bytes and labels, no installed authority.
use crate::{native_refs::Error, source_refs};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
pub const MAX_FILE: usize = 32 * 1024 * 1024;
pub const MAX_TEXT: usize = 2 * 1024 * 1024;
pub const MAX_TOTAL: usize = 128 * 1024 * 1024;
pub const MAX_FILES: usize = 128;
fn err(s: impl Into<String>) -> Error {
    Error(s.into())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Revision([u8; 32]);
impl Revision {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }
    pub fn hex(self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
    pub fn from_hex(s: &str) -> Result<Self, Error> {
        if s.len() != 64
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(err("Expected canonical SHA256"));
        }
        let mut b = [0; 32];
        for (i, v) in b.iter_mut().enumerate() {
            *v = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| err("Invalid SHA256"))?;
        }
        Ok(Self(b))
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Source,
    Dependency,
    Generated,
    Artifact,
    Observation,
}
impl Role {
    pub fn parse(s: &str) -> Result<Self, Error> {
        match s {
            "SOURCE" => Ok(Self::Source),
            "DEPENDENCY" => Ok(Self::Dependency),
            "GENERATED" => Ok(Self::Generated),
            "ARTIFACT" => Ok(Self::Artifact),
            "OBSERVATION" => Ok(Self::Observation),
            _ => Err(err("Unknown build file role")),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Source => "SOURCE",
            Self::Dependency => "DEPENDENCY",
            Self::Generated => "GENERATED",
            Self::Artifact => "ARTIFACT",
            Self::Observation => "OBSERVATION",
        }
    }
    pub fn limit(self) -> usize {
        if self == Self::Artifact {
            MAX_FILE
        } else {
            MAX_TEXT
        }
    }
    pub fn navigable(self) -> bool {
        matches!(self, Self::Source | Self::Dependency | Self::Generated)
    }
}
#[derive(Clone, Copy)]
pub struct Content<'a> {
    pub id: &'a str,
    pub role: Role,
    pub bytes: &'a [u8],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub id: String,
    pub role: Role,
    pub bytes: usize,
    pub revision: Revision,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceGroup {
    pub unit: String,
    pub aux: String,
    pub graph: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    name: String,
    toolchain: String,
    files: BTreeMap<String, File>,
    aliases: BTreeMap<String, String>,
    groups: BTreeMap<String, SourceGroup>,
}
impl Receipt {
    pub fn capture(
        name: &str,
        toolchain: &str,
        files: &[Content<'_>],
        aliases: &[(String, String)],
        groups: &[SourceGroup],
    ) -> Result<Self, Error> {
        if files.len() > MAX_FILES {
            return Err(err("At most128 build files"));
        }
        let mut map = BTreeMap::new();
        let mut total = 0usize;
        for f in files {
            total = total
                .checked_add(f.bytes.len())
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or_else(|| err("Build byte budget exceeded"))?;
            if f.bytes.len() > f.role.limit() {
                return Err(err("Build file byte budget exceeded"));
            }
            let value = File {
                id: f.id.into(),
                role: f.role,
                bytes: f.bytes.len(),
                revision: Revision::of(f.bytes),
            };
            if map.insert(f.id.into(), value).is_some() {
                return Err(err("Duplicate build file id"));
            }
        }
        let mut links = BTreeMap::new();
        for (alias, id) in aliases {
            if links.insert(alias.clone(), id.clone()).is_some() {
                return Err(err("Duplicate source alias"));
            }
        }
        let mut refs = BTreeMap::new();
        for group in groups {
            if refs.insert(group.unit.clone(), group.clone()).is_some() {
                return Err(err("Duplicate source group"));
            }
        }
        let out = Self {
            name: name.into(),
            toolchain: toolchain.into(),
            files: map,
            aliases: links,
            groups: refs,
        };
        out.validate()?;
        Ok(out)
    }
    fn validate(&self) -> Result<(), Error> {
        if !label(&self.name)
            || !plain(&self.toolchain, 1024)
            || self.files.len() > MAX_FILES
            || self.aliases.len() > 256
            || self.groups.len() > 32
        {
            return Err(err("Invalid build receipt bounds/identity"));
        }
        if !self.files.values().any(|f| f.role == Role::Source)
            || !self.files.values().any(|f| f.role == Role::Artifact)
        {
            return Err(err("Build association requires a SOURCE and an ARTIFACT"));
        }
        let mut total = 0usize;
        for (id, file) in &self.files {
            if id != &file.id || !label(id) || file.bytes > file.role.limit() {
                return Err(err("Invalid build file record"));
            }
            total = total
                .checked_add(file.bytes)
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or_else(|| err("Build byte budget exceeded"))?;
        }
        for (alias, id) in &self.aliases {
            if !plain(alias, 4096) || !self.files.get(id).is_some_and(|f| f.role.navigable()) {
                return Err(err("Alias must bind an explicit navigable build file"));
            }
        }
        for (unit, g) in &self.groups {
            if unit != &g.unit
                || !label(unit)
                || g.aux == g.graph
                || ![&g.aux, &g.graph].into_iter().all(|id| {
                    self.files
                        .get(id)
                        .is_some_and(|f| f.role == Role::Observation)
                })
            {
                return Err(err("Source group requires distinct OBSERVATION file ids"));
            }
        }
        if self.manifest().len() > 65536 {
            return Err(err("Build receipt exceeds64KiB"));
        }
        Ok(())
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn files(&self) -> &BTreeMap<String, File> {
        &self.files
    }
    pub fn aliases(&self) -> &BTreeMap<String, String> {
        &self.aliases
    }
    pub fn groups(&self) -> &BTreeMap<String, SourceGroup> {
        &self.groups
    }
    pub fn revision(&self) -> Revision {
        Revision::of(self.manifest().as_bytes())
    }
    pub fn manifest(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "L400BUILD1\nNAME {}\nTOOL {}\n{}\n",
            self.name,
            self.toolchain.len(),
            self.toolchain
        );
        for f in self.files.values() {
            writeln!(
                out,
                "FILE {} {} {} {}",
                f.role.name(),
                f.id,
                f.bytes,
                f.revision.hex()
            )
            .unwrap();
        }
        for (alias, id) in &self.aliases {
            writeln!(out, "ALIAS {} {}\n{}", id, alias.len(), alias).unwrap();
        }
        for g in self.groups.values() {
            writeln!(out, "UNIT {} {} {}", g.unit, g.aux, g.graph).unwrap();
        }
        out.push_str("END\n");
        out
    }
    pub fn from_manifest(input: &str) -> Result<Self, Error> {
        if input.len() > 65536 {
            return Err(err("Build receipt exceeds64KiB"));
        }
        let mut c = Cursor(input);
        if c.line()? != "L400BUILD1" {
            return Err(err("Unknown build receipt version"));
        }
        let name = c
            .line()?
            .strip_prefix("NAME ")
            .ok_or_else(|| err("Missing build name"))?
            .to_string();
        let size = c
            .line()?
            .strip_prefix("TOOL ")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= 1024)
            .ok_or_else(|| err("Invalid tool label length"))?;
        let toolchain = c.take(size)?.into();
        if c.take(1)? != "\n" {
            return Err(err("Missing tool label separator"));
        }
        let mut files = BTreeMap::new();
        let mut aliases = BTreeMap::new();
        let mut groups = BTreeMap::new();
        loop {
            let line = c.line()?;
            if line == "END" {
                break;
            }
            let p = line.split(' ').collect::<Vec<_>>();
            match p.as_slice() {
                ["FILE", role, id, size, hash] => {
                    let file = File {
                        id: (*id).into(),
                        role: Role::parse(role)?,
                        bytes: size.parse().map_err(|_| err("Invalid build file size"))?,
                        revision: Revision::from_hex(hash)?,
                    };
                    if files.insert((*id).into(), file).is_some() {
                        return Err(err("Duplicate build file id"));
                    }
                }
                ["ALIAS", id, size] => {
                    let n = size
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n <= 4096)
                        .ok_or_else(|| err("Invalid alias length"))?;
                    let alias = c.take(n)?.to_string();
                    if c.take(1)? != "\n" || aliases.insert(alias, (*id).into()).is_some() {
                        return Err(err("Invalid/duplicate alias"));
                    }
                }
                ["UNIT", unit, aux, graph] => {
                    if groups
                        .insert(
                            (*unit).into(),
                            SourceGroup {
                                unit: (*unit).into(),
                                aux: (*aux).into(),
                                graph: (*graph).into(),
                            },
                        )
                        .is_some()
                    {
                        return Err(err("Duplicate source group"));
                    }
                }
                _ => return Err(err("Invalid build receipt row")),
            }
        }
        let receipt = Self {
            name,
            toolchain,
            files,
            aliases,
            groups,
        };
        receipt.validate()?;
        if !c.0.is_empty() || receipt.manifest() != input {
            return Err(err("Noncanonical/trailing build receipt data"));
        }
        Ok(receipt)
    }
    /// Compare the complete caller-supplied set. No filesystem reads or compiler-causality claim.
    pub fn verify<'a>(&self, contents: &'a [Content<'a>]) -> Result<Verified<'a>, Error> {
        let mut supplied = BTreeMap::new();
        for f in contents {
            if supplied.insert(f.id, *f).is_some() {
                return Err(err("Duplicate current file id"));
            }
        }
        if supplied.len() != self.files.len() {
            return Err(err("Current build set is incomplete or has extra files"));
        }
        for (id, f) in &self.files {
            let current = supplied
                .get(id.as_str())
                .ok_or_else(|| err(format!("Missing current file {id}")))?;
            if current.role != f.role
                || current.bytes.len() != f.bytes
                || Revision::of(current.bytes) != f.revision
            {
                return Err(err(format!("Changed current build file {id}")));
            }
        }
        Ok(Verified {
            receipt: self.clone(),
            contents: supplied,
        })
    }
}
pub struct Verified<'a> {
    receipt: Receipt,
    contents: BTreeMap<&'a str, Content<'a>>,
}
impl Verified<'_> {
    pub fn receipt(&self) -> &Receipt {
        &self.receipt
    }
    pub fn content(&self, id: &str) -> Result<&[u8], Error> {
        self.contents
            .get(id)
            .map(|f| f.bytes)
            .ok_or_else(|| err("Unknown verified file id"))
    }
    pub fn source_units(&self) -> Result<Vec<source_refs::Unit>, Error> {
        let mut units = vec![];
        let mut bytes = 0usize;
        let mut records = 0usize;
        for group in self.receipt.groups.values() {
            let aux = self.content(&group.aux)?;
            let graph = self.content(&group.graph)?;
            bytes += aux.len() + graph.len();
            if bytes > 8 * 1024 * 1024 {
                return Err(err("Source observations exceed8MiB"));
            }
            let unit = source_refs::Unit::from_gcc(
                &group.unit,
                std::str::from_utf8(aux).map_err(|_| err("Aux observation is not UTF8"))?,
                std::str::from_utf8(graph).map_err(|_| err("Graph observation is not UTF8"))?,
            )?;
            records += unit.declarations().len() + unit.nodes().len() + unit.calls().len();
            if records > crate::native_refs::MAX_SYMBOLS {
                return Err(err("Source observations exceed65536records"));
            }
            units.push(unit);
        }
        Ok(units)
    }
}
fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| (32..=126).contains(&b))
}
struct Cursor<'a>(&'a str);
impl<'a> Cursor<'a> {
    fn line(&mut self) -> Result<&'a str, Error> {
        let (a, b) = self
            .0
            .split_once('\n')
            .ok_or_else(|| err("Truncated build receipt"))?;
        self.0 = b;
        Ok(a)
    }
    fn take(&mut self, n: usize) -> Result<&'a str, Error> {
        let a = self
            .0
            .get(..n)
            .ok_or_else(|| err("Truncated build payload"))?;
        self.0 = &self.0[n..];
        Ok(a)
    }
}
// Keep this module independent of filesystem, jobs, installed catalog and runtime state.
