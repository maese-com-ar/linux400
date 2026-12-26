//! Explicit managed profile, separate from the freestanding C admission path.
use super::*;
use crate::compiler::service::image::Requirements;
use std::collections::{BTreeMap, BTreeSet};
fn bad() -> Error {
    Error::Invalid("Unsupported/malformed managed language image")
}
fn span(b: &[u8], a: usize, n: usize) -> Result<&[u8], Error> {
    b.get(a..a.checked_add(n).ok_or_else(bad)?).ok_or_else(bad)
}
fn u16n(b: &[u8], a: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(span(b, a, 2)?.try_into().unwrap()))
}
fn u32n(b: &[u8], a: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(span(b, a, 4)?.try_into().unwrap()))
}
fn u64n(b: &[u8], a: usize) -> Result<u64, Error> {
    Ok(u64::from_le_bytes(span(b, a, 8)?.try_into().unwrap()))
}
fn text(b: &[u8], a: usize) -> Result<&str, Error> {
    let b = b.get(a..).ok_or_else(bad)?;
    let n = b.iter().position(|b| *b == 0).ok_or_else(bad)?;
    std::str::from_utf8(&b[..n]).map_err(|_| bad())
}
struct Section {
    name: usize,
    kind: u32,
    flags: u64,
    address: u64,
    offset: usize,
    size: usize,
    link: usize,
    entry: usize,
}
struct Load {
    address: u64,
    memory: u64,
    offset: usize,
    size: usize,
    flags: u32,
}
struct Symbol {
    name: String,
    binding: u8,
    kind: u8,
    section: u16,
    address: u64,
    size: u64,
}
struct View<'a> {
    sections: Vec<Section>,
    loads: Vec<Load>,
    tags: BTreeMap<u64, u64>,
    needed: Vec<u64>,
    strings: &'a [u8],
    names: &'a [u8],
    symbols: Vec<Symbol>,
    tls: bool,
}
impl<'a> View<'a> {
    fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < 64
            || bytes.len() > 64 * 1024 * 1024
            || &bytes[..7] != b"\x7fELF\x02\x01\x01"
            || !matches!(bytes[7], 0 | 3)
            || u16n(bytes, 16)? != 3
            || u16n(bytes, 52)? != 64
            || u16n(bytes, 54)? != 56
            || u16n(bytes, 58)? != 64
        {
            return Err(bad());
        }
        let machine = if cfg!(target_arch = "x86_64") {
            62
        } else if cfg!(target_arch = "aarch64") {
            183
        } else {
            return Err(bad());
        };
        if u16n(bytes, 18)? != machine || u32n(bytes, 20)? != 1 {
            return Err(bad());
        }
        let ph = u64n(bytes, 32)? as usize;
        let pn = u16n(bytes, 56)? as usize;
        let sh = u64n(bytes, 40)? as usize;
        let sn = u16n(bytes, 60)? as usize;
        if pn == 0 || pn > 64 || sn == 0 || sn > 512 {
            return Err(bad());
        }
        span(bytes, ph, pn * 56)?;
        span(bytes, sh, sn * 64)?;
        let mut loads = vec![];
        let mut dynamic = None;
        let mut tls = false;
        for i in 0..pn {
            let p = ph + i * 56;
            let kind = u32n(bytes, p)?;
            let flags = u32n(bytes, p + 4)?;
            let offset = u64n(bytes, p + 8)? as usize;
            let address = u64n(bytes, p + 16)?;
            let size = u64n(bytes, p + 32)? as usize;
            let memory = u64n(bytes, p + 40)?;
            span(bytes, offset, size)?;
            if memory < size as u64 {
                return Err(bad());
            }
            match kind {
                1 => loads.push(Load {
                    address,
                    memory,
                    offset,
                    size,
                    flags,
                }),
                2 => {
                    if dynamic.replace((address, offset, size)).is_some() {
                        return Err(bad());
                    }
                }
                7 => tls = true,
                _ => {}
            }
        }
        let mut sections = vec![];
        for i in 0..sn {
            let p = sh + i * 64;
            let s = Section {
                name: u32n(bytes, p)? as usize,
                kind: u32n(bytes, p + 4)?,
                flags: u64n(bytes, p + 8)?,
                address: u64n(bytes, p + 16)?,
                offset: u64n(bytes, p + 24)? as usize,
                size: u64n(bytes, p + 32)? as usize,
                link: u32n(bytes, p + 40)? as usize,
                entry: u64n(bytes, p + 56)? as usize,
            };
            if s.kind != 8 {
                span(bytes, s.offset, s.size)?;
            }
            sections.push(s);
        }
        let names = sections.get(u16n(bytes, 62)? as usize).ok_or_else(bad)?;
        if names.kind != 3 {
            return Err(bad());
        }
        let names = span(bytes, names.offset, names.size)?;
        let (address, at, size) = dynamic.ok_or_else(bad)?;
        let mapped = |address: u64, offset: usize, size: usize| {
            loads.iter().any(|l| {
                address >= l.address
                    && address
                        .checked_sub(l.address)
                        .and_then(|v| v.checked_add(size as u64))
                        .is_some_and(|n| n <= l.size as u64)
                    && address
                        .checked_sub(l.address)
                        .and_then(|v| v.checked_add(l.offset as u64))
                        == Some(offset as u64)
            })
        };
        if size == 0 || size % 16 != 0 || size > 16384 || !mapped(address, at, size) {
            return Err(bad());
        }
        let mut tags = BTreeMap::new();
        let mut needed = vec![];
        let mut ended = false;
        for p in (at..at + size).step_by(16) {
            let t = u64n(bytes, p)?;
            let v = u64n(bytes, p + 8)?;
            if t == 0 {
                ended = true;
                continue;
            }
            if ended {
                return Err(bad());
            }
            if t == 1 {
                needed.push(v);
            } else if tags.insert(t, v).is_some() {
                return Err(bad());
            }
        }
        if !ended {
            return Err(bad());
        }
        let table = sections.iter().find(|s| s.kind == 11).ok_or_else(bad)?;
        let strings = sections.get(table.link).ok_or_else(bad)?;
        if table.entry != 24
            || table.size % 24 != 0
            || table.size > 4096 * 24
            || strings.kind != 3
            || tags.get(&6) != Some(&table.address)
            || tags.get(&5) != Some(&strings.address)
            || tags.get(&10) != Some(&(strings.size as u64))
            || tags.get(&11) != Some(&24)
            || !mapped(table.address, table.offset, table.size)
            || !mapped(strings.address, strings.offset, strings.size)
        {
            return Err(bad());
        }
        let strings = span(bytes, strings.offset, strings.size)?;
        let mut symbols = vec![];
        for p in (table.offset..table.offset + table.size).step_by(24) {
            let info = bytes[p + 4];
            symbols.push(Symbol {
                name: text(strings, u32n(bytes, p)? as usize)?.into(),
                binding: info >> 4,
                kind: info & 15,
                section: u16n(bytes, p + 6)?,
                address: u64n(bytes, p + 8)?,
                size: u64n(bytes, p + 16)?,
            });
        }
        Ok(Self {
            sections,
            loads,
            tags,
            needed,
            strings,
            names,
            symbols,
            tls,
        })
    }
    fn requirements(&self) -> Result<Requirements, Error> {
        let mut needed = self
            .needed
            .iter()
            .map(|&v| text(self.strings, v as usize).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        needed.sort();
        if needed.windows(2).any(|p| p[0] == p[1]) {
            return Err(bad());
        }
        let mut imports = vec![];
        let mut weak_imports = vec![];
        for s in &self.symbols {
            if s.section == 0 && !s.name.is_empty() {
                if !matches!(s.kind, 0..=2) {
                    return Err(bad());
                }
                match s.binding {
                    1 => imports.push(s.name.clone()),
                    2 => weak_imports.push(s.name.clone()),
                    _ => return Err(bad()),
                }
            }
        }
        imports.sort();
        weak_imports.sort();
        let r = Requirements {
            needed,
            imports,
            weak_imports,
        };
        r.validate()?;
        Ok(r)
    }
    fn memory(&self, address: u64, size: u64, execute: bool) -> bool {
        self.loads.iter().any(|l| {
            address >= l.address
                && address
                    .checked_add(size)
                    .is_some_and(|e| e <= l.address + l.memory)
                && (!execute || l.flags & 1 != 0 && l.flags & 2 == 0)
        })
    }
}
pub(super) fn requirements(bytes: &[u8]) -> Result<Requirements, Error> {
    View::new(bytes)?.requirements()
}
pub(super) fn runtime_dependencies(bytes: &[u8]) -> Result<Vec<String>, Error> {
    let v = View::new(bytes)?;
    v.needed
        .iter()
        .map(|&n| text(v.strings, n as usize).map(str::to_owned))
        .collect()
}
pub(super) fn soname(bytes: &[u8]) -> Result<String, Error> {
    let v = View::new(bytes)?;
    let at = *v.tags.get(&14).ok_or_else(bad)?;
    Ok(text(v.strings, at as usize)?.into())
}
pub(super) fn inspect(bytes: &[u8], manifest: &Manifest) -> Result<elf::Info, Error> {
    let profile = manifest.runtime.as_ref().ok_or_else(bad)?;
    profile.validate()?;
    inspect_contract(
        bytes,
        &manifest.bytes()?,
        &manifest.symbols(),
        &profile.language,
        &profile.requirements,
    )
}
pub(super) fn inspect_contract(
    bytes: &[u8],
    metadata: &[u8],
    symbols: &[String],
    language: &str,
    requirements: &Requirements,
) -> Result<elf::Info, Error> {
    if !matches!(language, "cobol" | "rpg" | "rust") {
        return Err(bad());
    }
    requirements.validate()?;
    let v = View::new(bytes)?;
    if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
        || u64n(bytes, 24)? != 0
        || v.requirements()? != *requirements
    {
        return Err(bad());
    }
    let rust_managed = matches!(language, "rpg" | "rust");
    if !rust_managed && v.tls {
        return Err(bad());
    }
    let mut total = 0u64;
    for l in &v.loads {
        total = total.checked_add(l.memory).ok_or_else(bad)?;
        if l.flags & 3 == 3 || total > 64 * 1024 * 1024 || l.address.checked_add(l.memory).is_none()
        {
            return Err(bad());
        }
    }
    for (&tag, &value) in &v.tags {
        match tag {
            2..=11
            | 14
            | 16
            | 20
            | 21
            | 23..=28
            | 0x6ffffef5
            | 0x6ffffff0
            | 0x6ffffff9
            | 0x6ffffffa
            | 0x6ffffffe
            | 0x6fffffff => {}
            12 | 13 if rust_managed => {}
            30 if value & !26 == 0 => {}
            0x6ffffffb if value & !9 == 0 => {}
            _ => return Err(bad()),
        }
        if !rust_managed && matches!(tag, 12 | 13 | 26 | 28) && value != 0 {
            return Err(bad());
        }
    }
    let mut found = false;
    for s in &v.sections {
        if text(v.names, s.name)? == ".l400.service" {
            if found
                || s.flags & 2 == 0
                || s.flags & !(2 | 0x200000) != 0
                || span(bytes, s.offset, s.size)? != metadata
                || !v.memory(s.address, s.size as u64, false)
            {
                return Err(bad());
            }
            found = true;
        }
        if !rust_managed && (s.flags & 1024 != 0 || matches!(s.kind, 15 | 16) && s.size != 0) {
            return Err(bad());
        }
        if s.kind == 19 && s.size != 0 {
            return Err(bad());
        } // RELR is not silently generalized.
        if matches!(s.kind, 4 | 9) && s.flags & 2 != 0 && s.size > 0 {
            if s.kind != 4 || s.entry != 24 || s.size % 24 != 0 || s.size > 16384 * 24 {
                return Err(bad());
            }
            for p in (s.offset..s.offset + s.size).step_by(24) {
                let address = u64n(bytes, p)?;
                let info = u64n(bytes, p + 8)?;
                let symbol = (info >> 32) as usize;
                let kind = info as u32;
                let allowed = if cfg!(target_arch = "x86_64") {
                    matches!(kind, 1 | 6 | 7 | 8 | 16 | 17 | 18)
                } else {
                    matches!(kind, 257 | 1025 | 1026 | 1027 | 1028 | 1029 | 1030)
                };
                if !allowed || symbol >= v.symbols.len() || !v.memory(address, 8, false) {
                    return Err(bad());
                }
            }
        }
    }
    if !rust_managed {
        let init = v.sections.iter().find(|s| s.kind == 14).ok_or_else(bad)?;
        if init.size != 8 || v.tags.get(&25) != Some(&init.address) || v.tags.get(&27) != Some(&8) {
            return Err(bad());
        }
        let syms = v.sections.iter().find(|s| s.kind == 2).ok_or_else(bad)?;
        let strs = v.sections.get(syms.link).ok_or_else(bad)?;
        let strings = span(bytes, strs.offset, strs.size)?;
        let mut target = None;
        if syms.entry != 24 || syms.size % 24 != 0 {
            return Err(bad());
        }
        for p in (syms.offset..syms.offset + syms.size).step_by(24) {
            if text(strings, u32n(bytes, p)? as usize)? == "gc_module_so_init" {
                target = Some(u64n(bytes, p + 8)?);
            }
        }
        let target = target.ok_or_else(bad)?;
        let mut matched = false;
        for s in &v.sections {
            if s.kind == 4 && s.flags & 2 != 0 {
                for p in (s.offset..s.offset + s.size).step_by(24) {
                    if u64n(bytes, p)? == init.address {
                        let kind = u64n(bytes, p + 8)? as u32;
                        let expected = if cfg!(target_arch = "x86_64") {
                            8
                        } else {
                            1027
                        };
                        if kind != expected || u64n(bytes, p + 16)? != target {
                            return Err(bad());
                        }
                        matched = true;
                    }
                }
            }
        }
        if !matched {
            return Err(bad());
        }
    }
    if !found {
        return Err(bad());
    }
    let expected = symbols.iter().cloned().collect::<BTreeSet<_>>();
    let mut exports = BTreeMap::new();
    for s in &v.symbols {
        if s.name.is_empty() {
            continue;
        }
        if s.section == 0 {
            continue;
        }
        if s.kind == 10 {
            return Err(bad());
        }
        if !expected.contains(&s.name)
            || s.binding != 1
            || s.kind != 2
            || s.size == 0
            || !v.memory(s.address, s.size, true)
            || exports.insert(s.name.clone(), s.address as usize).is_some()
        {
            return Err(bad());
        }
    }
    if exports.keys().cloned().collect::<BTreeSet<_>>() != expected {
        return Err(bad());
    }
    Ok(elf::Info { symbols: exports })
}
