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
            .context("BTF truncado")?
            .try_into()?,
    ))
}
fn string(bytes: &[u8], pos: u32) -> Result<&str> {
    let tail = bytes
        .get(pos as usize..)
        .context("BTF: offset de texto inválido")?;
    let end = tail
        .iter()
        .position(|&b| b == 0)
        .context("BTF: texto sin terminador")?;
    Ok(std::str::from_utf8(&tail[..end])?)
}
impl<'a> Btf<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self> {
        ensure!(
            bytes.get(..4) == Some(&[0x9f, 0xeb, 1, 0]),
            "BTF: se requiere formato v1 little-endian"
        );
        let hdr = word(bytes, 4)? as usize;
        ensure!(hdr >= 24 && hdr <= bytes.len(), "BTF: cabecera inválida");
        let section = |off, len| -> Result<&'a [u8]> {
            let start = hdr
                .checked_add(word(bytes, off)? as usize)
                .context("BTF: overflow")?;
            let end = start
                .checked_add(word(bytes, len)? as usize)
                .context("BTF: overflow")?;
            bytes.get(start..end).context("BTF: sección truncada")
        };
        let mut raw = section(8, 12)?;
        let strings = section(16, 20)?;
        ensure!(strings.first() == Some(&0), "BTF: tabla de textos inválida");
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
                _ => bail!("BTF: tipo {kind} no soportado"),
            };
            let data = raw.get(12..12 + size).context("BTF: tipo truncado")?;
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
                .get(id.checked_sub(1).context("BTF: tipo void")? as usize)
                .context("BTF: tipo ausente")?;
            if matches!(ty.kind, 8..=11 | 18) {
                id = ty.size_type;
            } else {
                return Ok(ty);
            }
        }
        bail!("BTF: referencias cíclicas")
    }
    fn member(&self, structure: &str, name: &str, expected: u32) -> Result<u32> {
        let mut candidates = self
            .types
            .iter()
            .filter(|t| t.kind == 4 && t.name == structure);
        let ty = candidates
            .next()
            .with_context(|| format!("BTF: falta struct {structure}"))?;
        ensure!(
            candidates.next().is_none(),
            "BTF: struct {structure} ambiguo"
        );
        for member in ty.data.as_chunks::<12>().0 {
            if string(self.strings, word(member, 0)?)? != name {
                continue;
            }
            let bits = word(member, 8)?;
            ensure!(!ty.flags || bits >> 24 == 0, "BTF: bitfield no soportado");
            ensure!(bits % 8 == 0, "BTF: miembro no alineado");
            let field = self.resolved(word(member, 4)?)?;
            if expected == 8 {
                ensure!(field.kind == 2, "BTF: {structure}.{name} no es puntero");
            } else if expected == 0 {
                ensure!(
                    field.kind == 3 && word(field.data, 8)? == 0,
                    "BTF: se esperaba un array flexible"
                );
                let element = self.resolved(word(field.data, 0)?)?;
                ensure!(
                    element.size_type == 4 && element.kind == 4,
                    "BTF: GID debe ocupar 32 bits"
                );
            } else {
                ensure!(
                    matches!(field.kind, 1 | 4) && field.size_type == expected,
                    "BTF: tamaño incorrecto de {structure}.{name}"
                );
            }
            let offset = bits / 8;
            ensure!(
                offset
                    .checked_add(expected)
                    .is_some_and(|end| end <= ty.size_type),
                "BTF: miembro fuera de struct"
            );
            return Ok(offset);
        }
        bail!("BTF: falta {structure}.{name}")
    }
}
pub fn policy_config(bytes: &[u8], service_uid: Option<u32>) -> Result<[u32; POLICY_CONFIG_WORDS]> {
    ensure!(
        cfg!(target_pointer_width = "64") && cfg!(target_endian = "little"),
        "Política disponible para Linux de 64 bits little-endian"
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
        .context("BTF: identidad sin typedef")?;
    let ty = btf.resolved(alias.size_type)?;
    ensure!(
        ty.kind == 4 && ty.size_type == 4 && ty.data.len() == 12,
        "BTF: identidad incompatible"
    );
    let field = btf.resolved(word(ty.data, 4)?)?;
    ensure!(
        field.kind == 1 && field.size_type == 4 && word(ty.data, 8)? == 0,
        "BTF: identidad no escalar"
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
        let (index, _) = found.next().with_context(|| format!("Kernel sin {name}"))?;
        ensure!(found.next().is_none(), "BTF: función ambigua");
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
