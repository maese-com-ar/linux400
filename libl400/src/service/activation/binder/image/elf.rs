//! Bounded ELF64 little-endian freestanding profile, not a general ELF verifier.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
fn bad() -> Error {
    Error::Invalid("Unsupported/malformed freestanding C image")
}
fn span(b: &[u8], at: usize, n: usize) -> Result<&[u8], Error> {
    b.get(at..at.checked_add(n).ok_or_else(bad)?)
        .ok_or_else(bad)
}
fn n16(b: &[u8], at: usize) -> Result<u16, Error> {
    Ok(u16::from_le_bytes(span(b, at, 2)?.try_into().unwrap()))
}
fn n32(b: &[u8], at: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(span(b, at, 4)?.try_into().unwrap()))
}
fn n64(b: &[u8], at: usize) -> Result<u64, Error> {
    Ok(u64::from_le_bytes(span(b, at, 8)?.try_into().unwrap()))
}
fn usize64(b: &[u8], at: usize) -> Result<usize, Error> {
    n64(b, at)?.try_into().map_err(|_| bad())
}
// GNU ld advertises x86 control-flow protection in a read-only property note.
// Accept only the fixed ELF64 FEATURE_1_AND record with IBT and/or SHSTK.
fn x86_cet(note: &[u8]) -> bool {
    note.len() == 32
        && note[..24] == *b"\x04\0\0\0\x10\0\0\0\x05\0\0\0GNU\0\x02\0\0\xc0\x04\0\0\0"
        && matches!(note[24], 1..=3)
        && note[25..] == [0; 7]
}
fn text(b: &[u8], at: usize) -> Result<&str, Error> {
    let b = b.get(at..).ok_or_else(bad)?;
    let end = b.iter().position(|b| *b == 0).ok_or_else(bad)?;
    std::str::from_utf8(&b[..end]).map_err(|_| bad())
}
#[derive(Clone)]
struct Section {
    name: usize,
    kind: u32,
    flags: u64,
    address: u64,
    offset: usize,
    len: usize,
    link: usize,
    entry: usize,
}
pub(super) struct Info {
    pub symbols: BTreeMap<String, usize>,
}
pub(super) fn inspect(bytes: &[u8], manifest: &Manifest) -> Result<Info, Error> {
    inspect_contract(bytes, &manifest.bytes()?, &manifest.symbols())
}
pub(super) fn inspect_contract(
    bytes: &[u8],
    metadata: &[u8],
    symbols: &[String],
) -> Result<Info, Error> {
    if bytes.len() > crate::compiler::MAX_NATIVE_MODULE
        || bytes.len() < 64
        || &bytes[..7] != b"\x7fELF\x02\x01\x01"
        || !matches!(bytes[7], 0 | 3)
        || bytes[8..16].iter().any(|b| *b != 0)
        || n16(bytes, 16)? != 3
        || n16(bytes, 52)? != 64
        || n64(bytes, 24)? != 0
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
    if n16(bytes, 18)? != machine
        || n32(bytes, 20)? != 1
        || n16(bytes, 54)? != 56
        || n16(bytes, 58)? != 64
    {
        return Err(bad());
    }
    let ph = usize64(bytes, 32)?;
    let pn = n16(bytes, 56)? as usize;
    let sh = usize64(bytes, 40)?;
    let sn = n16(bytes, 60)? as usize;
    if !(1..=32).contains(&pn) || !(1..=256).contains(&sn) {
        return Err(bad());
    }
    span(bytes, ph, pn * 56)?;
    span(bytes, sh, sn * 64)?;
    let mut loads = vec![];
    let mut dynamic = None;
    let mut cet = None;
    let mut total = 0u64;
    let mut stack = false;
    for i in 0..pn {
        let p = ph + i * 56;
        let kind = n32(bytes, p)?;
        let flags = n32(bytes, p + 4)?;
        let offset = usize64(bytes, p + 8)?;
        let address = n64(bytes, p + 16)?;
        let file = usize64(bytes, p + 32)?;
        let mem = n64(bytes, p + 40)?;
        span(bytes, offset, file)?;
        if mem < file as u64 || flags & !7 != 0 {
            return Err(bad());
        }
        match kind {
            1 => {
                let end = address.checked_add(mem).ok_or_else(bad)?;
                total = total.checked_add(mem).ok_or_else(bad)?;
                if flags & 3 == 3
                    || end > 32 * 1024 * 1024
                    || total > 32 * 1024 * 1024
                    || loads
                        .iter()
                        .any(|&(start, stop, _, _, _)| address < stop && start < end)
                {
                    return Err(bad());
                }
                loads.push((address, end, flags, offset, file));
            }
            2 => {
                if dynamic.replace((offset, file, address)).is_some() {
                    return Err(bad());
                }
            }
            0x6474e551 => {
                if flags & 1 != 0 || stack {
                    return Err(bad());
                }
                stack = true;
            }
            0x6474e553 if machine == 62 => {
                if flags != 4
                    || mem != 32
                    || n64(bytes, p + 48)? != 8
                    || !offset.is_multiple_of(8)
                    || !address.is_multiple_of(8)
                    || !x86_cet(span(bytes, offset, file)?)
                    || cet.replace((offset, address)).is_some()
                {
                    return Err(bad());
                }
            }
            0 | 4 | 6 | 0x6474e550 | 0x6474e552 => {}
            _ => return Err(bad()), // No interpreter, TLS or processor extensions.
        }
    }
    if !stack || loads.is_empty() {
        return Err(bad());
    }
    let (at, len, address) = dynamic.ok_or_else(bad)?;
    let mapped = |address: u64, offset: usize, len: usize, readonly: bool| {
        loads.iter().any(|&(a, _, f, off, file)| {
            address >= a
                && address
                    .checked_sub(a)
                    .and_then(|v| v.checked_add(len as u64))
                    .is_some_and(|n| n <= file as u64)
                && address
                    .checked_sub(a)
                    .and_then(|v| v.checked_add(off as u64))
                    == Some(offset as u64)
                && (!readonly || f & 2 == 0)
        })
    };
    if !mapped(address, at, len, false) {
        return Err(bad());
    }
    if let Some((off, addr)) = cet
        && !mapped(addr, off, 32, true)
    {
        return Err(bad());
    }
    if len == 0 || len % 16 != 0 || len > 4096 {
        return Err(bad());
    }
    let mut ended = false;
    let mut tags = BTreeMap::new();
    for p in (at..at + len).step_by(16) {
        let tag = n64(bytes, p)?;
        let value = n64(bytes, p + 8)?;
        if tag == 0 {
            ended = true;
            continue;
        }
        if ended || tags.insert(tag, value).is_some() {
            return Err(bad());
        }
        match tag {
            4 | 5 | 6 | 10 | 11 | 0x6ffffef5 => {}
            16 if value == 0 => {}       // DT_SYMBOLIC emitted by -Bsymbolic.
            30 if value & !10 == 0 => {} // SYMBOLIC/BIND_NOW only.
            0x6ffffffb if value & !1 == 0 => {}
            _ => return Err(bad()), // No NEEDED, paths, init/fini, relocations, audit.
        }
    }
    if !ended
        || !tags.contains_key(&5)
        || !tags.contains_key(&6)
        || !tags.contains_key(&10)
        || !tags.contains_key(&11)
    {
        return Err(bad());
    }
    let mut sections = vec![];
    for i in 0..sn {
        let p = sh + i * 64;
        let s = Section {
            name: n32(bytes, p)? as usize,
            kind: n32(bytes, p + 4)?,
            flags: n64(bytes, p + 8)?,
            address: n64(bytes, p + 16)?,
            offset: usize64(bytes, p + 24)?,
            len: usize64(bytes, p + 32)?,
            link: n32(bytes, p + 40)? as usize,
            entry: usize64(bytes, p + 56)?,
        };
        if s.kind != 8 {
            span(bytes, s.offset, s.len)?;
        }
        if s.flags & 1024 != 0 || matches!(s.kind, 4 | 9 | 14 | 15 | 16 | 19) && s.len != 0 {
            return Err(bad());
        }
        sections.push(s);
    }
    let names = sections.get(n16(bytes, 62)? as usize).ok_or_else(bad)?;
    if names.kind != 3 {
        return Err(bad());
    }
    let names = span(bytes, names.offset, names.len)?;
    let mut found = false;
    let mut table = None;
    for s in &sections {
        if text(names, s.name)? == ".l400.service" {
            if found
                || s.kind != 1
                || s.flags != 2
                || span(bytes, s.offset, s.len)? != metadata
                || !mapped(s.address, s.offset, s.len, true)
            {
                return Err(bad());
            }
            found = true;
        }
        if s.kind == 11 && table.replace(s).is_some() {
            return Err(bad());
        }
    }
    if !found {
        return Err(bad());
    }
    let table = table.ok_or_else(bad)?;
    if table.entry != 24 || table.len % 24 != 0 || table.len > 256 * 24 {
        return Err(bad());
    }
    let strings = sections.get(table.link).ok_or_else(bad)?;
    if strings.kind != 3 {
        return Err(bad());
    }
    if tags.get(&6) != Some(&table.address)
        || tags.get(&5) != Some(&strings.address)
        || tags.get(&10) != Some(&(strings.len as u64))
        || tags.get(&11) != Some(&24)
        || !mapped(table.address, table.offset, table.len, true)
        || !mapped(strings.address, strings.offset, strings.len, true)
    {
        return Err(bad());
    }
    for (tag, kind) in [(4, 5), (0x6ffffef5, 0x6ffffff6)] {
        if let Some(&address) = tags.get(&tag) {
            let mut matching = sections.iter().filter(|s| {
                s.kind == kind
                    && s.address == address
                    && s.len > 0
                    && mapped(s.address, s.offset, s.len, true)
            });
            if matching.next().is_none() || matching.next().is_some() {
                return Err(bad());
            }
        }
    }
    let strings = span(bytes, strings.offset, strings.len)?;
    let expected = symbols.iter().cloned().collect::<BTreeSet<_>>();
    if table.len / 24 != expected.len() + 1 {
        return Err(bad());
    }
    let mut symbols = BTreeMap::new();
    for p in (table.offset..table.offset + table.len).step_by(24) {
        let name = text(strings, n32(bytes, p)? as usize)?;
        let info = bytes[p + 4];
        let visibility = bytes[p + 5];
        let section = n16(bytes, p + 6)?;
        if p == table.offset && span(bytes, p, 24)?.iter().all(|b| *b == 0) {
            continue;
        }
        let value = n64(bytes, p + 8)?;
        let size = n64(bytes, p + 16)?;
        if info != 0x12
            || visibility != 0
            || section == 0
            || size == 0
            || !expected.contains(name)
            || symbols.insert(name.into(), value as usize).is_some()
            || !loads.iter().any(|&(a, b, f, _, _)| {
                f & 1 != 0
                    && f & 2 == 0
                    && value >= a
                    && value.checked_add(size).is_some_and(|e| e <= b)
            })
        {
            return Err(bad());
        }
    }
    if symbols.keys().cloned().collect::<BTreeSet<_>>() != expected {
        return Err(bad());
    }
    Ok(Info { symbols })
}
