//! Source declarations and compiler call sites joined to explicit native candidates.
//! GNU C parses the program. These observation readers neither parse C nor prove ABI.
use crate::native_refs::{Error, Index, MAX_OBSERVATION, MAX_REPORT, MAX_SYMBOLS, MAX_UNITS};
use std::collections::BTreeMap;
fn bad(s: &str) -> Error {
    Error(s.into())
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: usize,
    pub column: usize,
}
impl Location {
    fn parse(s: &str) -> Result<Self, Error> {
        let (rest, col) = s
            .rsplit_once(':')
            .ok_or_else(|| bad("Missing compiler source column"))?;
        let (file, line) = rest
            .rsplit_once(':')
            .ok_or_else(|| bad("Missing compiler source line"))?;
        let number = |s: &str| {
            s.parse::<usize>()
                .ok()
                .filter(|n| *n > 0 && *n <= u32::MAX as usize)
                .ok_or_else(|| bad("Invalid source coordinate"))
        };
        if !field(file) || file.len() > 4096 {
            return Err(bad("Invalid observed source path"));
        }
        Ok(Self {
            file: file.into(),
            line: number(line)?,
            column: number(col)?,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// None means the opaque declaration has a complex declarator not mapped by this reader.
    pub name: Option<String>,
    pub file: String,
    pub line: usize,
    /// N=prototyped, O=unprototyped, I=implicit, as reported by GCC.
    pub form: char,
    pub definition: bool,
    pub local: bool,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub name: Option<String>,
    pub location: Option<Location>,
    pub external: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    pub caller: String,
    pub target: String,
    pub location: Location,
}
/// A compiler-generated edge without a navigable source position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinCall {
    pub caller: String,
    pub target: String,
}
#[derive(Debug, Clone)]
pub struct Unit {
    label: String,
    origin: String,
    declarations: Vec<Declaration>,
    nodes: BTreeMap<String, Node>,
    calls: Vec<CallSite>,
    builtin_calls: Vec<BuiltinCall>,
    bytes: usize,
}
impl Unit {
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }
    pub fn nodes(&self) -> &BTreeMap<String, Node> {
        &self.nodes
    }
    pub fn calls(&self) -> &[CallSite] {
        &self.calls
    }
    pub fn builtin_calls(&self) -> &[BuiltinCall] {
        &self.builtin_calls
    }
    pub(crate) fn observation_count(&self) -> usize {
        self.declarations.len() + self.nodes.len() + self.calls.len() + self.builtin_calls.len()
    }
    /// `gcc -O0 -fcallgraph-info -aux-info unit.aux -c unit.c -o unit.o`.
    /// Observations are explicit, editable inputs; no original-source/provenance claim.
    pub fn from_gcc(label: &str, aux: &str, graph: &str) -> Result<Self, Error> {
        if label.is_empty()
            || label.len() > 64
            || !label.as_bytes()[0].is_ascii_alphabetic()
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(bad("Invalid exact unit label"));
        }
        for text in [aux, graph] {
            if text.len() > MAX_OBSERVATION
                || !text
                    .bytes()
                    .all(|b| b.is_ascii() && (b >= 32 || matches!(b, b'\n' | b'\r' | b'\t')))
            {
                return Err(bad("GCC observation requires ASCII within2MiB"));
            }
        }
        let mut lines = aux.lines();
        let header = lines.next().ok_or_else(|| bad("Missing GCC aux header"))?;
        if !header.starts_with("/* compiled from: ") || !header.ends_with(" */") {
            return Err(bad("Missing GCC aux header"));
        }
        let mut declarations = vec![];
        for line in lines {
            if line.trim().is_empty() {
                continue;
            }
            let (at, text) = line
                .strip_prefix("/* ")
                .and_then(|s| s.split_once(" */ "))
                .ok_or_else(|| bad("Invalid aux declaration row"))?;
            let (rest, code) = at
                .rsplit_once(':')
                .ok_or_else(|| bad("Missing aux declaration kind"))?;
            let (file, line) = rest
                .rsplit_once(':')
                .ok_or_else(|| bad("Missing aux location"))?;
            if code.len() != 2
                || !b"NOI".contains(&code.as_bytes()[0])
                || !b"CF".contains(&code.as_bytes()[1])
            {
                return Err(bad("Unsupported aux declaration kind"));
            }
            let loc = Location::parse(&format!("{file}:{line}:1"))?;
            // ';' inside parameter comments is possible; the actual declaration ends ');'.
            let end = text
                .find(");")
                .ok_or_else(|| bad("Incomplete aux declaration"))?
                + 2;
            let declaration = &text[..end];
            let suffix = &text[end..];
            if !suffix.is_empty() && !(suffix.starts_with(" /* ") && suffix.ends_with(" */")) {
                return Err(bad("Unexpected aux trailing data"));
            }
            let local = if declaration.starts_with("static ") {
                true
            } else if declaration.starts_with("extern ") {
                false
            } else {
                return Err(bad("Unknown aux linkage"));
            };
            if !field(declaration) || declaration.len() > 16384 {
                return Err(bad("Aux declaration exceeds profile"));
            }
            // No type/signature equivalence is inferred. Complex return declarators stay opaque.
            let name = declaration
                .split_once(" (")
                .and_then(|(prefix, _)| prefix.split_whitespace().last())
                .map(|name| name.trim_start_matches('*'))
                .filter(|s| {
                    identifier(s)
                        && ![
                            "int",
                            "char",
                            "void",
                            "double",
                            "float",
                            "long",
                            "short",
                            "__attribute__",
                        ]
                        .contains(s)
                })
                .map(str::to_string);
            declarations.push(Declaration {
                name,
                file: loc.file,
                line: loc.line,
                form: code.as_bytes()[0] as char,
                definition: code.ends_with('F'),
                local,
                text: declaration.into(),
            });
            if declarations.len() > MAX_SYMBOLS {
                return Err(bad("Too many aux declarations"));
            }
        }
        let mut lines = graph.lines().filter(|l| !l.trim().is_empty());
        let first = lines.next().ok_or_else(|| bad("Missing GCC callgraph"))?;
        let mut c = Cursor(first);
        c.token("graph: {")?;
        c.token("title:")?;
        let origin = c.string()?;
        c.end()?;
        if !field(&origin) || origin.len() > 4096 {
            return Err(bad("Invalid compiler graph origin"));
        }
        let mut nodes = BTreeMap::new();
        let mut calls = vec![];
        let mut builtin_calls = vec![];
        let mut ended = false;
        for line in lines {
            if ended {
                return Err(bad("Trailing/multiple GCC graphs"));
            }
            if line.trim() == "}" {
                ended = true;
                continue;
            }
            let mut c = Cursor(line);
            if line.trim_start().starts_with("node:") {
                c.token("node: {")?;
                c.token("title:")?;
                let id = c.string()?;
                c.token("label:")?;
                let label = c.string()?;
                let external = if c.0.trim_start().starts_with("shape") {
                    c.token("shape")?;
                    c.token(":")?;
                    c.token("ellipse")?;
                    true
                } else {
                    false
                };
                c.token("}")?;
                c.end()?;
                if !field(&id) || id.len() > 8192 {
                    return Err(bad("Invalid compiler node id"));
                }
                let (name, location) = if id == "__indirect_call"
                    && label == "Indirect Call Placeholder"
                    && external
                {
                    (None, None)
                } else {
                    let (name, at) = label
                        .split_once('\n')
                        .ok_or_else(|| bad("Missing node source location"))?;
                    if !identifier(name) {
                        return Err(bad("Unsupported compiler function name"));
                    }
                    let location = if external && name == id && at == "<built-in>" {
                        None
                    } else {
                        Some(Location::parse(at)?)
                    };
                    (Some(name.into()), location)
                };
                if nodes
                    .insert(
                        id.clone(),
                        Node {
                            id,
                            name,
                            location,
                            external,
                        },
                    )
                    .is_some()
                {
                    return Err(bad("Duplicate compiler node"));
                }
            } else {
                c.token("edge: {")?;
                c.token("sourcename:")?;
                let caller = c.string()?;
                c.token("targetname:")?;
                let target = c.string()?;
                if c.0.trim_start().starts_with('}') {
                    // GCC can omit a label on a stack protector edge.
                    // Validate the target after collecting all nodes.
                    builtin_calls.push(BuiltinCall { caller, target });
                } else {
                    c.token("label:")?;
                    calls.push(CallSite {
                        caller,
                        target,
                        location: Location::parse(&c.string()?)?,
                    });
                }
                c.token("}")?;
                c.end()?;
            }
            if nodes.len() + calls.len() + builtin_calls.len() > MAX_SYMBOLS {
                return Err(bad("Compiler graph exceeds65536records"));
            }
        }
        if !ended {
            return Err(bad("Truncated GCC graph"));
        }
        let validate_edge = |caller: &str, target: &str| {
            let (Some(from), Some(to)) = (nodes.get(caller), nodes.get(target)) else {
                return Err(bad("Dangling compiler graph edge"));
            };
            if from.external {
                return Err(bad("External node cannot own an observed body"));
            }
            Ok(to)
        };
        for call in &calls {
            validate_edge(&call.caller, &call.target)?;
        }
        for call in &builtin_calls {
            let target = validate_edge(&call.caller, &call.target)?;
            if !target.external || target.name.is_none() || target.location.is_some() {
                return Err(bad("Missing location on a non-builtin compiler edge"));
            }
        }
        Ok(Self {
            label: label.into(),
            origin,
            declarations,
            nodes,
            calls,
            builtin_calls,
            bytes: aux.len() + graph.len(),
        })
    }
}
/// Append a complete source/native join, never inventing an object reference for
/// a compiler-only edge (inline/local/optimized/builtin differences remain explicit).
pub fn append_listing(
    native: &Index,
    units: &[Unit],
    filter: Option<&str>,
    out: &mut String,
) -> Result<(), Error> {
    use std::fmt::Write;
    bounded(out)?;
    if units.len() > MAX_UNITS
        || units.iter().map(|u| u.bytes).sum::<usize>() > 8 * 1024 * 1024
        || units.iter().map(Unit::observation_count).sum::<usize>() > MAX_SYMBOLS
    {
        return Err(bad("Aggregate source observation budget exceeded"));
    }
    let mut ordered = BTreeMap::new();
    for unit in units {
        if !native.units().contains_key(&unit.label) || ordered.insert(&unit.label, unit).is_some()
        {
            return Err(bad(
                "Source unit requires one existing exact native unit label",
            ));
        }
    }
    if units.is_empty() {
        return Ok(());
    }
    let imports = native
        .references()
        .iter()
        .map(|r| ((r.from.as_str(), r.name.as_str()), &r.resolution))
        .collect::<BTreeMap<_, _>>();
    out.push_str("L400-SOURCE-XREF1 GCC_OBSERVATIONS_NOT_SOURCE_PROVENANCE_OR_ABI\n");
    for unit in ordered.values() {
        let mut declaration_counts = BTreeMap::new();
        for d in &unit.declarations {
            *declaration_counts
                .entry((d.name.as_deref(), d.local))
                .or_insert(0usize) += 1;
        }
        writeln!(
            out,
            "SOURCEUNIT\t{}\t{}\tdeclarations={}\tnodes={}\tcalls={}",
            unit.label,
            unit.origin,
            unit.declarations.len(),
            unit.nodes.len(),
            unit.calls.len() + unit.builtin_calls.len()
        )
        .unwrap();
        bounded(out)?;
        for d in &unit.declarations {
            if filter.is_none_or(|s| d.name.as_deref() == Some(s)) {
                writeln!(
                    out,
                    "PROTOTYPE\t{}\t{}\t{}\t{}\t{}{}\t{}\t{}",
                    unit.label,
                    d.name.as_deref().unwrap_or("*OPAQUE"),
                    d.file,
                    d.line,
                    d.form,
                    if d.definition { 'F' } else { 'C' },
                    if d.local { "LOCAL" } else { "EXTERNAL" },
                    d.text
                )
                .unwrap();
                bounded(out)?;
            }
        }
        for call in &unit.builtin_calls {
            if filter.is_some_and(|name| name != call.target) {
                continue;
            }
            writeln!(
                out,
                "BUILTIN_CALL\t{}\t{}\t{}\tNO_SOURCE_POSITION",
                unit.label,
                unit.nodes[&call.caller]
                    .name
                    .as_deref()
                    .unwrap_or("*INDIRECT"),
                call.target
            )
            .unwrap();
            bounded(out)?;
        }
        for call in &unit.calls {
            let target = &unit.nodes[&call.target];
            if filter.is_some_and(|s| target.name.as_deref() != Some(s)) {
                continue;
            }
            let caller = &unit.nodes[&call.caller];
            let native_ref = target
                .name
                .as_deref()
                .and_then(|name| imports.get(&(unit.label.as_str(), name)));
            let status = if target.name.is_none() {
                "INDIRECT_UNRESOLVED".into()
            } else if !target.external {
                "LOCAL_COMPILER_NODE".into()
            } else {
                native_ref.map_or("NOT_OBSERVED_AS_NATIVE_IMPORT".into(), |r| format!("{r:?}"))
            };
            let declarations = declaration_counts
                .get(&(target.name.as_deref(), !target.external))
                .copied()
                .unwrap_or(0);
            writeln!(
                out,
                "CALLSITE\t{}\t{}\t{}\t{}\t{}\t{}\t{}\tdeclarations={}",
                unit.label,
                caller.name.as_deref().unwrap_or("*INDIRECT"),
                call.location.file,
                call.location.line,
                call.location.column,
                target.name.as_deref().unwrap_or("*INDIRECT"),
                status,
                declarations
            )
            .unwrap();
            bounded(out)?;
            if let Some(at) = &target.location {
                writeln!(
                    out,
                    "TARGET\t{}\t{}\t{}\t{}\t{}",
                    unit.label,
                    target.name.as_deref().unwrap_or("*INDIRECT"),
                    at.file,
                    at.line,
                    at.column
                )
                .unwrap();
                bounded(out)?;
            }
        }
    }
    Ok(())
}
fn bounded(out: &str) -> Result<(), Error> {
    if out.len() > MAX_REPORT {
        Err(bad("Reference report exceeds8MiB"))
    } else {
        Ok(())
    }
}
fn field(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| (32..=126).contains(&b))
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && (s.as_bytes()[0].is_ascii_alphabetic() || s.starts_with('_'))
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
struct Cursor<'a>(&'a str);
impl Cursor<'_> {
    fn token(&mut self, s: &str) -> Result<(), Error> {
        self.0 = self.0.trim_start();
        self.0 = self
            .0
            .strip_prefix(s)
            .ok_or_else(|| bad("Unsupported GCC graph syntax"))?;
        Ok(())
    }
    fn end(&self) -> Result<(), Error> {
        if self.0.trim().is_empty() {
            Ok(())
        } else {
            Err(bad("Trailing GCC graph fields"))
        }
    }
    fn string(&mut self) -> Result<String, Error> {
        self.token("\"")?;
        let mut out = String::new();
        let mut iter = self.0.char_indices();
        while let Some((i, ch)) = iter.next() {
            match ch {
                '"' => {
                    self.0 = &self.0[i + 1..];
                    return Ok(out);
                }
                '\\' => out.push(match iter.next().map(|(_, c)| c) {
                    Some('n') => '\n',
                    Some('"') => '"',
                    Some('\\') => '\\',
                    _ => return Err(bad("Unsupported GCC graph escape")),
                }),
                c => out.push(c),
            }
        }
        Err(bad("Unterminated GCC graph string"))
    }
}
