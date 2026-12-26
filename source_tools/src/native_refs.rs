//! Direct external-symbol candidates from explicit GNU readelf observations.
//! No artifact execution, filesystem/catalog lookup, ABI or authority inference.
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
pub const MAX_OBSERVATION: usize = 2 * 1024 * 1024;
pub const MAX_UNITS: usize = 32;
pub const MAX_SYMBOLS: usize = 65536;
pub const MAX_REPORT: usize = 8 * 1024 * 1024;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
fn fail(message: impl Into<String>) -> Error {
    Error(message.into())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    C,
    Cl,
    Cobol,
    Rpg,
}
impl Language {
    pub fn parse(value: &str) -> Result<Self, Error> {
        match value {
            "c" => Ok(Self::C),
            "cl" => Ok(Self::Cl),
            "cobol" => Ok(Self::Cobol),
            "rpg" => Ok(Self::Rpg),
            _ => Err(fail(
                "Language label requires c/cl/cobol/rpg; it is caller-declared",
            )),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Architecture {
    pub class: String,
    pub data: String,
    pub machine: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Global,
    Weak,
    Unique,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Section {
    Undefined,
    Common,
    Absolute,
    Number(u32),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub binding: Binding,
    pub visibility: String,
    pub section: Section,
    pub value: u64,
    pub size: u64,
}
impl Symbol {
    fn ordinary_definition(&self) -> bool {
        self.binding == Binding::Global
            && matches!(self.section, Section::Number(_) | Section::Absolute)
            && matches!(self.kind.as_str(), "FUNC" | "OBJECT" | "NOTYPE" | "TLS")
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    label: String,
    language: Language,
    architecture: Architecture,
    symbols: BTreeMap<String, Symbol>,
    local_count: usize,
    observation_bytes: usize,
}
impl Unit {
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn language(&self) -> Language {
        self.language
    }
    pub fn architecture(&self) -> &Architecture {
        &self.architecture
    }
    pub fn symbols(&self) -> &BTreeMap<String, Symbol> {
        &self.symbols
    }
    pub fn local_count(&self) -> usize {
        self.local_count
    }
    /// Parse `LC_ALL=C readelf -h -s -W --sym-base=16 --no-demangle unit.o`.
    /// This validates the observation profile, not the artifact or its provenance.
    pub fn from_readelf(label: &str, language: Language, text: &str) -> Result<Self, Error> {
        if !label_ok(label) {
            return Err(fail(
                "Unit label requires 1..64 ASCII letters/digits/._-, starting with a letter",
            ));
        }
        if text.len() > MAX_OBSERVATION
            || !text
                .bytes()
                .all(|b| b.is_ascii() && (b >= 32 || matches!(b, b'\n' | b'\r' | b'\t')))
        {
            return Err(fail("Readelf observation requires ASCII within 2MiB"));
        }
        let mut header = BTreeMap::new();
        let mut elf_headers = 0;
        let mut table_count = None;
        let mut table_header = false;
        let mut rows = 0;
        let mut locals = 0;
        let mut symbols = BTreeMap::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            if line == "ELF Header:" {
                elf_headers += 1;
                if elf_headers != 1 || table_count.is_some() {
                    return Err(fail(
                        "Exactly one ELF header is required; archives are unsupported",
                    ));
                }
                continue;
            }
            if line.starts_with("File:") {
                return Err(fail("Archives/multiple-file observations are unsupported"));
            }
            if line.starts_with("Symbol table ") {
                if table_count.is_some() {
                    return Err(fail("Exactly one .symtab is required"));
                }
                let count = line
                    .strip_prefix("Symbol table '.symtab' contains ")
                    .and_then(|s| s.strip_suffix(" entries:"))
                    .ok_or_else(|| fail("Only one full .symtab observation is supported"))?;
                let count = count
                    .parse::<usize>()
                    .map_err(|_| fail("Invalid .symtab count"))?;
                if count == 0 || count > MAX_SYMBOLS {
                    return Err(fail("Symbol table requires 1..65536 entries"));
                }
                table_count = Some(count);
                continue;
            }
            if table_count.is_none() {
                if let Some((key, value)) = line.split_once(':')
                    && ["Class", "Data", "Type", "Machine"].contains(&key)
                    && header.insert(key, value.trim()).is_some()
                {
                    return Err(fail("Duplicate ELF observation field"));
                }
                continue;
            }
            if !table_header {
                if line.split_whitespace().collect::<Vec<_>>()
                    != [
                        "Num:", "Value", "Size", "Type", "Bind", "Vis", "Ndx", "Name",
                    ]
                {
                    return Err(fail("Unexpected readelf symbol column header"));
                }
                table_header = true;
                continue;
            }
            let fields = line.split_whitespace().collect::<Vec<_>>();
            if fields.len() < 7 {
                return Err(fail("Truncated symbol row"));
            }
            let number = fields[0]
                .strip_suffix(':')
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or_else(|| fail("Invalid symbol row number"))?;
            if number != rows {
                return Err(fail("Symbol rows missing, reordered or duplicated"));
            }
            rows += 1;
            if rows > table_count.unwrap() {
                return Err(fail("Extra symbol rows"));
            }
            let value = hex(fields[1])?;
            let size = hex(fields[2]
                .strip_prefix("0x")
                .ok_or_else(|| fail("Size requires --sym-base=16 (0x prefix)"))?)?;
            if fields[4] == "LOCAL" {
                locals += 1;
                continue;
            }
            if fields.len() != 8 || !symbol_ok(fields[7]) {
                return Err(fail(
                    "External symbol requires one complete ASCII linker name, at most 1024 bytes; no demangling or truncation",
                ));
            }
            let binding = match fields[4] {
                "GLOBAL" => Binding::Global,
                "WEAK" => Binding::Weak,
                "UNIQUE" => Binding::Unique,
                _ => return Err(fail("Unsupported symbol binding")),
            };
            let section = match fields[6] {
                "UND" => Section::Undefined,
                "COM" => Section::Common,
                "ABS" => Section::Absolute,
                n => Section::Number(
                    n.parse::<u32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or_else(|| fail("Unsupported symbol section index"))?,
                ),
            };
            if !fields[3]
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b == b'_')
                || fields[3].len() > 32
            {
                return Err(fail("Unsupported symbol type representation"));
            }
            if !["DEFAULT", "HIDDEN", "PROTECTED", "INTERNAL"].contains(&fields[5]) {
                return Err(fail("Unsupported symbol visibility"));
            }
            let symbol = Symbol {
                name: fields[7].into(),
                kind: fields[3].into(),
                binding,
                visibility: fields[5].into(),
                section,
                value,
                size,
            };
            if symbols.insert(symbol.name.clone(), symbol).is_some() {
                return Err(fail("Duplicate external symbol name within a unit"));
            }
        }
        if elf_headers != 1 || !table_header || table_count != Some(rows) {
            return Err(fail(
                "Missing/stripped/truncated symbol table; no empty-dependency claim",
            ));
        }
        let get = |key| {
            header
                .get(key)
                .copied()
                .ok_or_else(|| fail(format!("Missing ELF field {key}")))
        };
        let class = get("Class")?;
        if !["ELF32", "ELF64"].contains(&class) {
            return Err(fail("Unsupported ELF class"));
        }
        let data = get("Data")?;
        if ![
            "2's complement, little endian",
            "2's complement, big endian",
        ]
        .contains(&data)
        {
            return Err(fail("Unsupported ELF byte order"));
        }
        if get("Type")? != "REL (Relocatable file)" {
            return Err(fail(
                "Only relocatable observations are supported, not programs/shared libraries",
            ));
        }
        let machine = get("Machine")?;
        if machine.is_empty()
            || machine.len() > 128
            || !machine.bytes().all(|b| (32..=126).contains(&b))
        {
            return Err(fail("Invalid observed machine"));
        }
        Ok(Self {
            label: label.into(),
            language,
            architecture: Architecture {
                class: class.into(),
                data: data.into(),
                machine: machine.into(),
            },
            symbols,
            local_count: locals,
            observation_bytes: text.len(),
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    UniqueCandidate(String),
    Missing,
    Ambiguous(Vec<String>),
    NeedsLinker(Vec<String>),
    WeakReference(Vec<String>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub from: String,
    pub name: String,
    pub kind: String,
    pub resolution: Resolution,
}
#[derive(Debug, Clone)]
pub struct Index {
    units: BTreeMap<String, Unit>,
    references: Vec<Reference>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reachable {
    pub units: Vec<String>,
    pub frontier: Vec<Reference>,
}
impl Index {
    /// Explicit same-architecture candidate scope; never searches a host/catalog.
    pub fn new(units: Vec<Unit>) -> Result<Self, Error> {
        if units.is_empty() || units.len() > MAX_UNITS {
            return Err(fail("Candidate scope requires 1..32 units"));
        }
        if units.iter().map(|u| u.observation_bytes).sum::<usize>() > 8 * 1024 * 1024
            || units
                .iter()
                .map(|u| u.symbols.len() + u.local_count)
                .sum::<usize>()
                > MAX_SYMBOLS
        {
            return Err(fail("Aggregate observation/symbol budget exceeded"));
        }
        let architecture = &units[0].architecture;
        let mut map = BTreeMap::new();
        for unit in &units {
            if &unit.architecture != architecture {
                return Err(fail(
                    "Candidate class/byte-order/machine observations differ; separate the scopes",
                ));
            }
        }
        for unit in units {
            if map.insert(unit.label.clone(), unit).is_some() {
                return Err(fail("Duplicate unit label"));
            }
        }
        let mut definitions: BTreeMap<String, Vec<(&str, &Symbol)>> = BTreeMap::new();
        for unit in map.values() {
            for symbol in unit
                .symbols
                .values()
                .filter(|s| s.section != Section::Undefined)
            {
                definitions
                    .entry(symbol.name.clone())
                    .or_default()
                    .push((&unit.label, symbol));
            }
        }
        let mut references = vec![];
        for unit in map.values() {
            for symbol in unit
                .symbols
                .values()
                .filter(|s| s.section == Section::Undefined)
            {
                let candidates = definitions.get(&symbol.name).cloned().unwrap_or_default();
                let labels = candidates
                    .iter()
                    .map(|(id, _)| id.to_string())
                    .collect::<Vec<_>>();
                let resolution = if symbol.binding == Binding::Weak {
                    Resolution::WeakReference(labels)
                } else if symbol.binding == Binding::Unique
                    || !matches!(symbol.kind.as_str(), "FUNC" | "OBJECT" | "NOTYPE" | "TLS")
                {
                    Resolution::NeedsLinker(labels)
                } else if candidates.is_empty() {
                    Resolution::Missing
                } else if candidates.iter().any(|(_, s)| !s.ordinary_definition()) {
                    Resolution::NeedsLinker(labels)
                } else if candidates.len() == 1 {
                    Resolution::UniqueCandidate(labels[0].clone())
                } else {
                    Resolution::Ambiguous(labels)
                };
                references.push(Reference {
                    from: unit.label.clone(),
                    name: symbol.name.clone(),
                    kind: symbol.kind.clone(),
                    resolution,
                });
            }
        }
        Ok(Self {
            units: map,
            references,
        })
    }
    pub fn units(&self) -> &BTreeMap<String, Unit> {
        &self.units
    }
    pub fn references(&self) -> &[Reference] {
        &self.references
    }
    pub fn references_to<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Reference> {
        self.references.iter().filter(move |r| r.name == name)
    }
    /// Follows unique-name candidate edges only. Frontier keeps all other imports;
    /// this is not a runtime call graph or a complete static-link verification.
    pub fn reachable_candidates(&self, root: &str) -> Result<Reachable, Error> {
        if !self.units.contains_key(root) {
            return Err(fail("Unknown exact root unit"));
        }
        let mut seen = BTreeSet::new();
        let mut pending = vec![root.to_string()];
        while let Some(unit) = pending.pop() {
            if !seen.insert(unit.clone()) {
                continue;
            }
            for r in self.references.iter().filter(|r| r.from == unit) {
                if let Resolution::UniqueCandidate(target) = &r.resolution {
                    pending.push(target.clone());
                }
            }
        }
        let frontier = self
            .references
            .iter()
            .filter(|r| {
                seen.contains(&r.from) && !matches!(r.resolution, Resolution::UniqueCandidate(_))
            })
            .cloned()
            .collect();
        Ok(Reachable {
            units: seen.into_iter().collect(),
            frontier,
        })
    }
    pub fn listing(&self, filter: Option<&str>) -> Result<String, Error> {
        if let Some(name) = filter
            && (!symbol_ok(name) || !self.units.values().any(|u| u.symbols.contains_key(name)))
        {
            return Err(fail("Unknown exact linker symbol"));
        }
        use std::fmt::Write;
        let partial = self
            .references
            .iter()
            .any(|r| !matches!(r.resolution, Resolution::UniqueCandidate(_)));
        let mut out = format!(
            "L400-NATIVE-XREF1 STATIC_OBSERVATIONS_NOT_ABI_AUTHORITY_OR_LINK_SUCCESS\nCOVERAGE {}\n",
            if partial {
                "PARTIAL"
            } else if self.references.is_empty() {
                "NO_OBSERVED_EXTERNAL_IMPORTS"
            } else {
                "ALL_OBSERVED_IMPORT_NAMES_HAVE_SINGLE_CANDIDATE"
            }
        );
        for unit in self.units.values() {
            writeln!(
                out,
                "UNIT\t{}\t{:?}\t{}\t{}\t{}\tlocals={}",
                unit.label,
                unit.language,
                unit.architecture.class,
                unit.architecture.data,
                unit.architecture.machine,
                unit.local_count
            )
            .unwrap();
            if out.len() > MAX_REPORT {
                return Err(fail("Reference report exceeds 8MiB"));
            }
        }
        for unit in self.units.values() {
            for symbol in unit
                .symbols
                .values()
                .filter(|s| s.section != Section::Undefined && filter.is_none_or(|f| f == s.name))
            {
                writeln!(
                    out,
                    "DEF\t{}\t{}\t{}\t{:?}\t{}\t{:?}",
                    unit.label,
                    symbol.name,
                    symbol.kind,
                    symbol.binding,
                    symbol.visibility,
                    symbol.section
                )
                .unwrap();
                if out.len() > MAX_REPORT {
                    return Err(fail("Reference report exceeds 8MiB"));
                }
            }
        }
        for r in &self.references {
            if filter.is_none_or(|f| f == r.name) {
                writeln!(
                    out,
                    "REF\t{}\t{}\t{}\t{:?}",
                    r.from, r.name, r.kind, r.resolution
                )
                .unwrap();
                if out.len() > MAX_REPORT {
                    return Err(fail("Reference report exceeds 8MiB"));
                }
            }
        }
        Ok(out)
    }
}
fn hex(value: &str) -> Result<u64, Error> {
    let s = value.strip_prefix("0x").unwrap_or(value);
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(fail(
            "Expected hexadecimal symbol value/size (--sym-base=16)",
        ));
    }
    u64::from_str_radix(s, 16).map_err(|_| fail("Symbol integer exceeds 64 bits"))
}
fn label_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn symbol_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.$@".contains(&b))
}
