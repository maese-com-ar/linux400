//! Allocation-free wire policy shared with the kernel program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Authority {
    Exclude = 0,
    Use = 1,
    Change = 2,
    All = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolicyError;

#[inline(always)]
pub fn number(value: &[u8]) -> Option<u32> {
    if value.is_empty() || value.len() > 10 {
        return None;
    }
    let mut result = 0_u32;
    for &byte in value {
        if !byte.is_ascii_digit() {
            return None;
        }
        result = result
            .checked_mul(10)?
            .checked_add(u32::from(byte - b'0'))?;
    }
    Some(result)
}
#[inline(always)]
fn authority(value: &[u8]) -> Option<Authority> {
    match value {
        b"*EXCLUDE" | b"EXCLUDE" => Some(Authority::Exclude),
        b"*USE" | b"USE" => Some(Authority::Use),
        b"*CHANGE" | b"CHANGE" => Some(Authority::Change),
        b"*ALL" | b"ALL" => Some(Authority::All),
        _ => None,
    }
}
/// One validated entry in the flat numeric projection.
#[derive(Clone, Copy)]
pub struct Entry {
    pub kind: u8, // 1 UID, 2 GID, 3 public, 4 informational profile
    pub id: u32,
    pub authority: Authority,
}
/// Byte-at-a-time parser also used by the BPF loop callback. No nested scans.
#[derive(Clone, Copy, Default)]
pub struct Parser {
    head: [u8; 7],
    level: [u8; 8],
    head_len: u16,
    level_len: u8,
    digits: u8,
    phase: u8,
    kind: u8,
    id: u32,
}
impl Parser {
    pub const fn new() -> Self {
        Self {
            head: [0; 7],
            level: [0; 8],
            head_len: 0,
            level_len: 0,
            digits: 0,
            phase: 0,
            kind: 0,
            id: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, byte: u8) -> Result<Option<Entry>, PolicyError> {
        if byte == b',' {
            if self.phase == 0 || (self.kind <= 2 && self.phase != 2) {
                return Err(PolicyError);
            }
            let level = match self.level_len {
                3 => authority(&self.level[..3]),
                4 => authority(&self.level[..4]),
                6 => authority(&self.level[..6]),
                7 => authority(&self.level[..7]),
                8 => authority(&self.level[..8]),
                _ => None,
            }
            .ok_or(PolicyError)?;
            let entry = Entry {
                kind: self.kind,
                id: self.id,
                authority: level,
            };
            *self = Self::default();
            return Ok(Some(entry));
        }
        if byte == b':' {
            if self.phase == 0 {
                self.kind = if self.head_len == 3 && self.head[..3] == *b"UID" {
                    1
                } else if self.head_len == 3 && self.head[..3] == *b"GID" {
                    2
                } else if self.head_len == 7 && self.head == *b"*PUBLIC" {
                    3
                } else if self.head_len > 0 && self.head[0] != b'*' {
                    4
                } else {
                    return Err(PolicyError);
                };
                self.phase = 1;
            } else if self.phase == 1 && self.kind <= 2 && self.digits > 0 {
                self.phase = 2;
            } else {
                return Err(PolicyError);
            }
            return Ok(None);
        }
        if self.phase == 0 {
            if self.head_len >= 255
                || (self.head_len == 0 && byte == b'.')
                || !(byte.is_ascii_alphanumeric()
                    || matches!(byte, b'_' | b'-' | b'.' | b'@' | b'#' | b'$')
                    || (self.head_len == 0 && byte == b'*'))
            {
                return Err(PolicyError);
            }
            if self.head_len < 7 {
                self.head[self.head_len as usize] = byte;
            }
            self.head_len += 1;
        } else if self.phase == 1 && self.kind <= 2 {
            if self.digits >= 10 || !byte.is_ascii_digit() {
                return Err(PolicyError);
            }
            self.id = self
                .id
                .checked_mul(10)
                .and_then(|n| n.checked_add(u32::from(byte - b'0')))
                .ok_or(PolicyError)?;
            self.digits += 1;
        } else {
            if self.level_len >= 8 {
                return Err(PolicyError);
            }
            self.level[self.level_len as usize] = byte;
            self.level_len += 1;
        }
        Ok(None)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Accumulator {
    private: Option<Authority>,
    group: Option<Authority>,
    public: Option<Authority>,
}
impl Accumulator {
    pub const fn new() -> Self {
        Self {
            private: None,
            group: None,
            public: None,
        }
    }

    #[inline(always)]
    pub fn observe(&mut self, entry: Entry, uid: u32, member: bool) -> Result<(), PolicyError> {
        if entry.kind == 1 && entry.id == uid {
            if self.private.replace(entry.authority).is_some() {
                return Err(PolicyError);
            }
        } else if entry.kind == 2 && member {
            self.group = Some(
                self.group
                    .map_or(entry.authority, |previous| previous.max(entry.authority)),
            );
        } else if entry.kind == 3 && self.public.replace(entry.authority).is_some() {
            return Err(PolicyError);
        }
        Ok(())
    }
    #[inline(always)]
    pub fn result(&self, uid: u32, owner: u32) -> Authority {
        if uid == owner {
            Authority::All
        } else {
            self.private
                .or(self.group)
                .or(self.public)
                .unwrap_or(Authority::Exclude)
        }
    }
}
/// Validate every entry, including for the owner. Kernel and userspace share
/// this parser and accumulator; only the iteration mechanism differs.
pub fn evaluate(
    flat: &[u8],
    uid: u32,
    owner: u32,
    mut in_group: impl FnMut(u32) -> Result<bool, PolicyError>,
) -> Result<Authority, PolicyError> {
    if flat.len() > 4096 {
        return Err(PolicyError);
    }
    let mut parser = Parser::default();
    let mut result = Accumulator::default();
    if !flat.is_empty() {
        for byte in flat.iter().copied().chain(core::iter::once(b',')) {
            if let Some(entry) = parser.push(byte)? {
                let member = entry.kind == 2 && in_group(entry.id)?;
                result.observe(entry, uid, member)?;
            }
        }
    }
    Ok(result.result(uid, owner))
}
#[inline(always)]
pub fn object_type(value: &[u8]) -> Option<usize> {
    super::VALID_OBJ_TYPES
        .iter()
        .position(|t| value == t.name.as_bytes())
}
#[inline(always)]
pub fn executable_attribute(value: &[u8]) -> bool {
    matches!(value, b"C" | b"CL" | b"ELF")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_types_and_formats() {
        for (i, t) in crate::VALID_OBJ_TYPES.iter().enumerate() {
            assert_eq!(object_type(t.name.as_bytes()), Some(i));
        }
        assert_eq!(object_type(b"*MODULE"), Some(19));
        assert_eq!(object_type(b"*MENU"), Some(20));
        assert!(
            crate::STAT_OBJTYPE_BASE + crate::VALID_OBJ_TYPES.len() as u32
                <= crate::STAT_METADATA_DENIED
        );
        for bad in [b"*PGMX".as_slice(), b"*FIL", b"*FILE\0", b"", b"*LIBRARY"] {
            assert_eq!(object_type(bad), None);
        }
        for good in [b"C".as_slice(), b"CL", b"ELF"] {
            assert!(executable_attribute(good));
        }
        assert!(!executable_attribute(b"CLextra"));
    }
    #[test]
    fn identity_numbers_never_saturate() {
        assert_eq!(number(b"4294967295"), Some(u32::MAX));
        for bad in [
            b"4294967296".as_slice(),
            b"99999999999",
            b"",
            b"-1",
            b"+1",
            b"1x",
        ] {
            assert_eq!(number(bad), None);
        }
    }
    #[test]
    fn owner_user_group_public_precedence() {
        let flat = b"USER:*EXCLUDE,UID:1000:*EXCLUDE,*PUBLIC:*ALL,GID:42:*CHANGE,GID:43:*USE";
        assert_eq!(evaluate(flat, 1000, 1000, |_| Ok(true)), Ok(Authority::All));
        assert_eq!(
            evaluate(flat, 1000, 2000, |_| Ok(true)),
            Ok(Authority::Exclude)
        );
        assert_eq!(
            evaluate(flat, 1001, 2000, |g| Ok(g == 42)),
            Ok(Authority::Change)
        );
        assert_eq!(
            evaluate(flat, 1001, 2000, |_| Ok(false)),
            Ok(Authority::All)
        );
        assert_eq!(
            evaluate(b"GID:42:*EXCLUDE,*PUBLIC:*ALL", 1001, 2000, |_| Ok(true)),
            Ok(Authority::Exclude)
        );
        assert_eq!(
            evaluate(b"GID:42:*EXCLUDE,GID:43:*USE", 1001, 2000, |_| Ok(true)),
            Ok(Authority::Use)
        );
        assert_eq!(
            evaluate(b"UID:1001:*USE,GID:42:*EXCLUDE", 1001, 2000, |_| Ok(true)),
            Ok(Authority::Use)
        );
        assert_eq!(
            evaluate(b"", 1001, 2000, |_| Ok(false)),
            Ok(Authority::Exclude)
        );
    }
    #[test]
    fn malformed_or_failed_group_lookup_denies() {
        for bad in [
            b"UID:1:*USEjunk".as_slice(),
            b"XUID:1:*ALL",
            b"UID:1:*USE,UID:1:*ALL",
            b"*PUBLIC:*ALL,broken",
            b"*PUBLIC:*ALL,",
            b"GID:x:*ALL",
            b"*PUBLIC:*USE,*PUBLIC:*ALL",
        ] {
            assert!(evaluate(bad, 1, 1, |_| Ok(true)).is_err());
        }
        assert!(evaluate(b"GID:42:*USE,*PUBLIC:*ALL", 1, 2, |_| Err(PolicyError)).is_err());
    }
}
