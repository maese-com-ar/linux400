//! Bounded relocatable verifier, no linking/loading/execution or ABI proof.
use super::*;
use std::collections::BTreeSet;
fn invalid_elf() -> io::Error {
    invalid("Malformed/unsupported resource ELF module or required function symbols")
}
fn span(b: &[u8], at: usize, len: usize) -> io::Result<&[u8]> {
    b.get(at..at.checked_add(len).ok_or_else(invalid_elf)?)
        .ok_or_else(invalid_elf)
}
fn n16(b: &[u8], at: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(span(b, at, 2)?.try_into().unwrap()))
}
fn n32(b: &[u8], at: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(span(b, at, 4)?.try_into().unwrap()))
}
fn n64(b: &[u8], at: usize) -> io::Result<usize> {
    usize::try_from(u64::from_le_bytes(span(b, at, 8)?.try_into().unwrap()))
        .map_err(|_| invalid_elf())
}
struct Section {
    kind: u32,
    flags: usize,
    offset: usize,
    size: usize,
    link: usize,
    entry: usize,
}
pub(super) fn validate(b: &[u8], required: &[String]) -> io::Result<()> {
    if b.len() > crate::compiler::MAX_NATIVE_MODULE
        || !crate::compiler::native_elf(b, crate::compiler::NativeArtifact::Module)
        || n16(b, 58)? != 64
        || n16(b, 56)? != 0
    {
        return Err(invalid_elf());
    }
    let offset = n64(b, 40)?;
    let count = n16(b, 60)? as usize;
    if !(1..=1024).contains(&count) {
        return Err(invalid_elf());
    }
    span(b, offset, count * 64)?;
    let mut sections = vec![];
    for i in 0..count {
        let at = offset + i * 64;
        let s = Section {
            kind: n32(b, at + 4)?,
            flags: n64(b, at + 8)?,
            offset: n64(b, at + 24)?,
            size: n64(b, at + 32)?,
            link: n32(b, at + 40)? as usize,
            entry: n64(b, at + 56)?,
        };
        if s.kind != 8 {
            span(b, s.offset, s.size)?;
        }
        sections.push(s);
    }
    let expected: BTreeSet<_> = required.iter().map(String::as_str).collect();
    if expected.len() != required.len() {
        return Err(invalid_elf());
    }
    let mut found = BTreeSet::new();
    for s in &sections {
        if s.kind != 2 {
            continue;
        }
        if s.entry != 24 || s.size % 24 != 0 || s.link >= sections.len() {
            return Err(invalid_elf());
        }
        let strings = &sections[s.link];
        if strings.kind != 3 {
            return Err(invalid_elf());
        }
        let names = span(b, strings.offset, strings.size)?;
        for index in 0..s.size / 24 {
            let at = s.offset + index * 24;
            let name = n32(b, at)? as usize;
            let rest = names.get(name..).ok_or_else(invalid_elf)?;
            let end = rest.iter().position(|v| *v == 0).ok_or_else(invalid_elf)?;
            let name = std::str::from_utf8(&rest[..end]).map_err(|_| invalid_elf())?;
            if !expected.contains(name) {
                continue;
            }
            let info = span(b, at + 4, 1)?[0];
            let section = n16(b, at + 6)? as usize;
            if info >> 4 != 1
                || info & 15 != 2
                || section == 0
                || section >= sections.len()
                || sections[section].flags & 4 == 0
                || n64(b, at + 16)? == 0
                || n64(b, at + 8)?
                    .checked_add(n64(b, at + 16)?)
                    .is_none_or(|end| end > sections[section].size)
                || !found.insert(name)
            {
                return Err(invalid_elf());
            }
        }
    }
    if found != expected {
        return Err(invalid_elf());
    }
    Ok(())
}
