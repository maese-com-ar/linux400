//! Resolve the small kernel layout used by the policy from the running kernel's BTF.
//! No distribution-specific struct offsets are compiled into the BPF artifact.
use anyhow::{Context, Result, bail, ensure};
use l400_ebpf_common::POLICY_CONFIG_WORDS;

struct Type<'a> {
    name: &'a str,
    kind: u32,
    flags: bool,
    size_type: u32,
    data: &'a [u8],
}
struct Btf<'a> {
    strings: &'a [u8],
    types: Vec<Type<'a>>,
}
fn word(bytes: &[u8], pos: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        bytes
            .get(pos..pos + 4)
            .context("Truncated BTF")?
            .try_into()?,
    ))
}
fn string(bytes: &[u8], pos: u32) -> Result<&str> {
    let tail = bytes
        .get(pos as usize..)
        .context("BTF: invalid string offset")?;
    let end = tail
        .iter()
        .position(|&b| b == 0)
        .context("BTF: unterminated string")?;
    Ok(std::str::from_utf8(&tail[..end])?)
}
impl<'a> Btf<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self> {
        ensure!(
            bytes.get(..4) == Some(&[0x9f, 0xeb, 1, 0]),
            "BTF: little-endian v1 format required"
        );
        let hdr = word(bytes, 4)? as usize;
        ensure!(hdr >= 24 && hdr <= bytes.len(), "BTF: invalid header");
        let section = |off, len| -> Result<&'a [u8]> {
            let start = hdr
                .checked_add(word(bytes, off)? as usize)
                .context("BTF: overflow")?;
            let end = start
                .checked_add(word(bytes, len)? as usize)
                .context("BTF: overflow")?;
            bytes.get(start..end).context("BTF: truncated section")
        };
        let mut raw = section(8, 12)?;
        let strings = section(16, 20)?;
        ensure!(strings.first() == Some(&0), "BTF: invalid string table");
        let mut types = Vec::new();
        while !raw.is_empty() {
            let name = string(strings, word(raw, 0)?)?;
            let info = word(raw, 4)?;
            let size_type = word(raw, 8)?;
            let kind = (info >> 24) & 31;
            let count = (info & 0xffff) as usize;
            let size = match kind {
                1 | 14 | 17 => 4,
                3 => 12,
                4 | 5 | 15 | 19 => count * 12,
                6 | 13 => count * 8,
                2 | 7..=12 | 16 | 18 => 0,
                _ => bail!("BTF: unsupported type {kind}"),
            };
            let data = raw.get(12..12 + size).context("BTF: truncated type")?;
            types.push(Type {
                name,
                kind,
                flags: info >> 31 != 0,
                size_type,
                data,
            });
            raw = &raw[12 + size..];
        }
        Ok(Self { strings, types })
    }
    fn resolved(&self, mut id: u32) -> Result<&Type<'a>> {
        for _ in 0..32 {
            let ty = self
                .types
                .get(id.checked_sub(1).context("BTF: void type")? as usize)
                .context("BTF: missing type")?;
            if matches!(ty.kind, 8..=11 | 18) {
                id = ty.size_type;
            } else {
                return Ok(ty);
            }
        }
        bail!("BTF: cyclic references")
    }
    fn member(&self, structure: &str, name: &str, expected: u32) -> Result<u32> {
        let mut candidates = self
            .types
            .iter()
            .filter(|t| t.kind == 4 && t.name == structure);
        let ty = candidates
            .next()
            .with_context(|| format!("BTF: missing struct {structure}"))?;
        ensure!(
            candidates.next().is_none(),
            "BTF: ambiguous struct {structure}"
        );
        for member in ty.data.as_chunks::<12>().0 {
            if string(self.strings, word(member, 0)?)? != name {
                continue;
            }
            let bits = word(member, 8)?;
            ensure!(!ty.flags || bits >> 24 == 0, "BTF: unsupported bitfield");
            ensure!(bits % 8 == 0, "BTF: unaligned member");
            let field = self.resolved(word(member, 4)?)?;
            if expected == 8 {
                ensure!(field.kind == 2, "BTF: {structure}.{name} is not a pointer");
            } else if expected == 0 {
                ensure!(
                    field.kind == 3 && word(field.data, 8)? == 0,
                    "BTF: expected a flexible array"
                );
                let element = self.resolved(word(field.data, 0)?)?;
                ensure!(
                    element.size_type == 4 && element.kind == 4,
                    "BTF: GID must be 32 bits"
                );
            } else {
                ensure!(
                    matches!(field.kind, 1 | 4) && field.size_type == expected,
                    "BTF: incorrect size for {structure}.{name}"
                );
            }
            let offset = bits / 8;
            ensure!(
                offset
                    .checked_add(expected)
                    .is_some_and(|end| end <= ty.size_type),
                "BTF: member outside struct"
            );
            return Ok(offset);
        }
        bail!("BTF: missing {structure}.{name}")
    }
}
pub fn policy_config(bytes: &[u8], service_uid: Option<u32>) -> Result<[u32; POLICY_CONFIG_WORDS]> {
    ensure!(
        cfg!(target_pointer_width = "64") && cfg!(target_endian = "little"),
        "Policy requires 64-bit little-endian Linux"
    );
    let btf = Btf::parse(bytes)?;
    // The policy reads kuid_t/kgid_t as u32. Verify the scalar is at offset zero.
    ensure!(
        btf.member("kuid_t", "val", 4)
            .or_else(|_| wrapper_member(&btf, "kuid_t"))?
            == 0,
        "BTF: kuid_t incompatible"
    );
    ensure!(
        wrapper_member(&btf, "kgid_t")? == 0,
        "BTF: kgid_t incompatible"
    );
    Ok([
        btf.member("task_struct", "cred", 8)?,
        btf.member("cred", "euid", 4)?,
        btf.member("cred", "egid", 4)?,
        btf.member("cred", "group_info", 8)?,
        btf.member("group_info", "ngroups", 4)?,
        btf.member("group_info", "gid", 0)?,
        btf.member("file", "f_flags", 4)?,
        service_uid.unwrap_or(0),
        u32::from(service_uid.is_some()),
        btf.member("dentry", "d_inode", 8)?,
        0, // Set only after an exclusive scan of the complete installed dataset.
    ])
}
fn wrapper_member(btf: &Btf<'_>, name: &str) -> Result<u32> {
    let alias = btf
        .types
        .iter()
        .find(|t| t.kind == 8 && t.name == name)
        .context("BTF: identity missing typedef")?;
    let ty = btf.resolved(alias.size_type)?;
    ensure!(
        ty.kind == 4 && ty.size_type == 4 && ty.data.len() == 12,
        "BTF: incompatible identity"
    );
    let field = btf.resolved(word(ty.data, 4)?)?;
    ensure!(
        field.kind == 1 && field.size_type == 4 && word(ty.data, 8)? == 0,
        "BTF: nonscalar identity"
    );
    Ok(0)
}

/// Resolve a kernel function by its BTF FUNC entry, never by a guessed ID.
pub fn xattr_kfunc_ids(bytes: &[u8]) -> Result<[u32; 2]> {
    let btf = Btf::parse(bytes)?;
    let mut ids = [0; 2];
    for (name, id) in crate::kfunc::NAMES.iter().zip(&mut ids) {
        let mut found = btf
            .types
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind == 12 && t.name == *name);
        let (index, _) = found
            .next()
            .with_context(|| format!("Kernel missing {name}"))?;
        ensure!(found.next().is_none(), "BTF: ambiguous function");
        *id = u32::try_from(index + 1)?;
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_btf_is_rejected() {
        for bytes in [&[][..], &[0; 24], &[0x9f, 0xeb, 1, 0]] {
            assert!(Btf::parse(bytes).is_err());
        }
        let mut header = vec![0; 24];
        header[..4].copy_from_slice(&[0x9f, 0xeb, 1, 0]);
        header[4..8].copy_from_slice(&24_u32.to_le_bytes());
        header[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Btf::parse(&header).is_err());
    }
    #[test]
    fn running_kernel_layout_when_available() {
        if let Ok(bytes) = std::fs::read("/sys/kernel/btf/vmlinux") {
            let config = policy_config(&bytes, Some(4242)).expect("running kernel BTF contract");
            assert!(config[0] > 0);
            assert!(config[9] > 0);
            let ids = xattr_kfunc_ids(&bytes).unwrap();
            assert!(ids[0] > 0 && ids[1] > 0 && ids[0] != ids[1]);
            assert_eq!(&config[7..9], &[4242, 1]);
            assert_eq!(&policy_config(&bytes, None).unwrap()[7..9], &[0, 0]);
        }
    }
}
