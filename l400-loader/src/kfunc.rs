//! Resolve the allowlisted kernel function calls missing from Rust BTF.
//! Only ELF64 little-endian BPF relocatable objects and R_BPF_64_32 calls qualify.
//! All offsets and instructions are validated before changing the in-memory image.
use anyhow::{Context, Result, ensure};

fn u16_at(b: &[u8], p: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(p..p + 2).context("ELF truncado")?.try_into()?,
    ))
}
fn u32_at(b: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(p..p + 4).context("ELF truncado")?.try_into()?,
    ))
}
fn u64_at(b: &[u8], p: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(
        b.get(p..p + 8).context("ELF truncado")?.try_into()?,
    ))
}
#[derive(Clone, Copy)]
struct Section {
    header: usize,
    kind: u32,
    flags: u64,
    start: usize,
    len: usize,
    link: usize,
    info: usize,
    entry: usize,
}
fn section(b: &[u8], header: usize) -> Result<Section> {
    let start = usize::try_from(u64_at(b, header + 24)?)?;
    let len = usize::try_from(u64_at(b, header + 32)?)?;
    let kind = u32_at(b, header + 4)?;
    if kind != 8 {
        ensure!(
            start.checked_add(len).is_some_and(|end| end <= b.len()),
            "ELF: sección fuera del archivo"
        );
    }
    Ok(Section {
        header,
        kind,
        flags: u64_at(b, header + 8)?,
        start,
        len,
        link: u32_at(b, header + 40)? as usize,
        info: u32_at(b, header + 44)? as usize,
        entry: usize::try_from(u64_at(b, header + 56)?)?,
    })
}
pub const NAMES: [&str; 2] = ["bpf_get_file_xattr", "bpf_get_dentry_xattr"];

pub fn resolve(bytes: &mut [u8], ids: [u32; 2]) -> Result<usize> {
    ensure!(
        ids.iter().all(|&id| id > 0 && id <= i32::MAX as u32) && ids[0] != ids[1],
        "IDs BTF inválidos"
    );
    ensure!(
        bytes.get(..7) == Some(b"\x7fELF\x02\x01\x01"),
        "Se requiere ELF64 little-endian"
    );
    ensure!(
        u16_at(bytes, 16)? == 1 && u16_at(bytes, 18)? == 247,
        "Se requiere objeto relocatable BPF"
    );
    ensure!(u16_at(bytes, 58)? == 64, "Tabla ELF no soportada");
    let start = usize::try_from(u64_at(bytes, 40)?)?;
    let count = u16_at(bytes, 60)? as usize;
    ensure!(
        count > 0
            && start
                .checked_add(count * 64)
                .is_some_and(|end| end <= bytes.len()),
        "Tabla ELF truncada"
    );
    let sections = (0..count)
        .map(|i| section(bytes, start + i * 64))
        .collect::<Result<Vec<_>>>()?;
    let mut calls = Vec::new();
    let mut seen = [false; 2];
    let mut edits = Vec::new();
    for rel in sections.iter().filter(|s| s.kind == 9) {
        ensure!(
            rel.entry == 16 && rel.len % 16 == 0,
            "Relocación ELF inválida"
        );
        let target = sections.get(rel.info).context("Sección destino ausente")?;
        let symbols = sections
            .get(rel.link)
            .context("Tabla de símbolos ausente")?;
        ensure!(
            symbols.kind == 2 && symbols.entry == 24 && symbols.len % 24 == 0,
            "Tabla de símbolos inválida"
        );
        let strings = sections
            .get(symbols.link)
            .context("Tabla de textos ausente")?;
        ensure!(strings.kind == 3, "Tabla de textos inválida");
        let mut retained = Vec::new();
        for r in (rel.start..rel.start + rel.len).step_by(16) {
            let info = u64_at(bytes, r + 8)?;
            let symbol = (info >> 32) as usize;
            ensure!(symbol < symbols.len / 24, "Símbolo fuera de rango");
            let sym = symbols.start + symbol * 24;
            let name = u32_at(bytes, sym)? as usize;
            ensure!(name < strings.len, "Nombre fuera de rango");
            let tail = &bytes[strings.start + name..strings.start + strings.len];
            let end = tail
                .iter()
                .position(|&v| v == 0)
                .context("Nombre sin terminador")?;
            let Some(index) = NAMES
                .iter()
                .position(|name| name.as_bytes() == &tail[..end])
            else {
                retained.extend_from_slice(&bytes[r..r + 16]);
                continue;
            };
            ensure!(
                u16_at(bytes, sym + 6)? == 0,
                "La kfunc no debe estar definida en el objeto"
            );
            ensure!(
                info as u32 == 10 && target.kind == 1 && target.flags & 4 != 0,
                "Relocación de kfunc no ejecutable"
            );
            let offset = usize::try_from(u64_at(bytes, r)?)?;
            ensure!(
                offset % 8 == 0 && offset.checked_add(8).is_some_and(|v| v <= target.len),
                "Call fuera de rango"
            );
            let instruction = target.start + offset;
            ensure!(
                bytes[instruction] == 0x85
                    && matches!(bytes[instruction + 1], 0 | 0x10)
                    && u16_at(bytes, instruction + 2)? == 0,
                "Se esperaba instrucción BPF CALL"
            );
            ensure!(
                !calls.iter().any(|&(pos, _)| pos == instruction),
                "Relocación duplicada"
            );
            calls.push((instruction, ids[index]));
            seen[index] = true;
        }
        if retained.len() != rel.len {
            edits.push((*rel, retained));
        }
    }
    ensure!(
        seen.iter().all(|seen| *seen),
        "Artefacto sin todas las kfuncs del contrato"
    );
    for &(call, btf_id) in &calls {
        bytes[call + 1] = 0x20; // BPF_PSEUDO_KFUNC_CALL
        bytes[call + 4..call + 8].copy_from_slice(&btf_id.to_le_bytes());
    }
    for (rel, retained) in edits {
        bytes[rel.start..rel.start + rel.len].fill(0);
        bytes[rel.start..rel.start + retained.len()].copy_from_slice(&retained);
        bytes[rel.header + 32..rel.header + 40]
            .copy_from_slice(&(retained.len() as u64).to_le_bytes());
    }
    Ok(calls.len())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut b = vec![0_u8; 640];
        b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        b[16..18].copy_from_slice(&1_u16.to_le_bytes());
        b[18..20].copy_from_slice(&247_u16.to_le_bytes());
        b[40..48].copy_from_slice(&64_u64.to_le_bytes());
        b[58..60].copy_from_slice(&64_u16.to_le_bytes());
        b[60..62].copy_from_slice(&5_u16.to_le_bytes());
        for (i, kind, flags, start, len, link, info, entry) in [
            (1, 1_u32, 4_u64, 384_u64, 24_u64, 0_u32, 0_u32, 0_u64),
            (2, 2, 0, 416, 72, 3, 0, 24),
            (3, 3, 0, 488, 48, 0, 0, 0),
            (4, 9, 0, 544, 32, 2, 1, 16),
        ] {
            let h = 64 + i * 64;
            b[h + 4..h + 8].copy_from_slice(&kind.to_le_bytes());
            b[h + 8..h + 16].copy_from_slice(&flags.to_le_bytes());
            b[h + 24..h + 32].copy_from_slice(&start.to_le_bytes());
            b[h + 32..h + 40].copy_from_slice(&len.to_le_bytes());
            b[h + 40..h + 44].copy_from_slice(&link.to_le_bytes());
            b[h + 44..h + 48].copy_from_slice(&info.to_le_bytes());
            b[h + 56..h + 64].copy_from_slice(&entry.to_le_bytes());
        }
        b[384] = 0x85;
        b[385] = 0x10;
        b[392] = 0x85;
        b[400] = 0x95;
        b[440..444].copy_from_slice(&1_u32.to_le_bytes());
        b[464..468].copy_from_slice(&20_u32.to_le_bytes());
        b[489..489 + b"bpf_get_file_xattr\0".len()].copy_from_slice(b"bpf_get_file_xattr\0");
        b[508..508 + b"bpf_get_dentry_xattr\0".len()].copy_from_slice(b"bpf_get_dentry_xattr\0");
        b[552..560].copy_from_slice(&((1_u64 << 32) | 10).to_le_bytes());
        b[560..568].copy_from_slice(&8_u64.to_le_bytes());
        b[568..576].copy_from_slice(&((2_u64 << 32) | 10).to_le_bytes());
        b
    }
    #[test]
    fn resolves_only_the_exact_call_and_consumes_relocation() {
        let mut bytes = fixture();
        assert_eq!(resolve(&mut bytes, [12345, 12346]).unwrap(), 2);
        assert_eq!(bytes[385], 0x20);
        assert_eq!(u32_at(&bytes, 388).unwrap(), 12345);
        assert_eq!(u64_at(&bytes, 64 + 4 * 64 + 32).unwrap(), 0);
        assert_eq!(bytes[400], 0x95);
        assert_eq!(u32_at(&bytes, 396).unwrap(), 12346);
        assert!(resolve(&mut bytes, [12345, 12346]).is_err());
    }
    #[test]
    fn malformed_relocations_never_change_the_image() {
        for (offset, value) in [
            (384, 0),
            (385, 0x30),
            (544, 1),
            (552, 1),
            (556, 3),
            (446, 1),
            (440, 255),
            (568, 1),
            (464, 1),
            (392, 0),
        ] {
            let mut bytes = fixture();
            bytes[offset] = value;
            let original = bytes.clone();
            assert!(
                resolve(&mut bytes, [12345, 12346]).is_err(),
                "offset {offset}"
            );
            assert_eq!(bytes, original);
        }
        for id in [0, u32::MAX] {
            assert!(resolve(&mut fixture(), [id, 12346]).is_err());
        }
    }
    #[test]
    fn unrelated_relocation_is_preserved() {
        let mut bytes = fixture();
        bytes[352..360].copy_from_slice(&48_u64.to_le_bytes());
        bytes[576..584].copy_from_slice(&16_u64.to_le_bytes());
        bytes[584..592].copy_from_slice(&1_u64.to_le_bytes());
        let unrelated = bytes[576..592].to_vec();
        assert_eq!(resolve(&mut bytes, [11, 22]).unwrap(), 2);
        assert_eq!(&bytes[544..560], unrelated);
        assert_eq!(u64_at(&bytes, 352).unwrap(), 16);
        assert!(bytes[560..592].iter().all(|&v| v == 0));
    }
    #[test]
    fn incomplete_contract_and_duplicate_call_are_atomic_errors() {
        for variant in 0..4 {
            let mut bytes = fixture();
            match variant {
                0 => bytes[508] = b'x', // similar, but not the allowlisted function
                1 => bytes[560..568].copy_from_slice(&0_u64.to_le_bytes()),
                2 => bytes[352..360].copy_from_slice(&16_u64.to_le_bytes()),
                _ => bytes[470..472].copy_from_slice(&1_u16.to_le_bytes()),
            }
            let original = bytes.clone();
            assert!(resolve(&mut bytes, [11, 22]).is_err(), "variant {variant}");
            assert_eq!(bytes, original);
        }
        assert!(resolve(&mut fixture(), [11, 11]).is_err());
    }
    #[test]
    fn invalid_object_is_unchanged() {
        for mut bytes in [vec![], vec![0; 64], b"\x7fELF\x02\x01\x01".to_vec()] {
            let original = bytes.clone();
            assert!(resolve(&mut bytes, [1, 2]).is_err());
            assert_eq!(bytes, original);
        }
    }
}
