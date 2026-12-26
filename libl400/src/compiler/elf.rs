//! Pure native ELF header shape shared by compiler producers and the importer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeArtifact {
    Program,
    Module,
}

/// Native ELF header sanity only. The linker/loader must validate the rest;
/// neither this predicate nor a constructor manifest certifies an ABI/signature.
pub fn native_elf(bytes: &[u8], kind: NativeArtifact) -> bool {
    let machine = if cfg!(target_arch = "x86_64") {
        62
    } else if cfg!(target_arch = "aarch64") {
        183
    } else {
        return false;
    };
    bytes.len() >= 64
        && &bytes[..7] == b"\x7fELF\x02\x01\x01"
        && u16::from_le_bytes([bytes[18], bytes[19]]) == machine
        && u32::from_le_bytes(bytes[20..24].try_into().unwrap()) == 1
        && u16::from_le_bytes([bytes[52], bytes[53]]) == 64
        && match kind {
            NativeArtifact::Program => {
                matches!(u16::from_le_bytes([bytes[16], bytes[17]]), 2 | 3)
            }
            NativeArtifact::Module => u16::from_le_bytes([bytes[16], bytes[17]]) == 1,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn header(kind: u16) -> [u8; 64] {
        let mut h = [0; 64];
        h[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        h[16..18].copy_from_slice(&kind.to_le_bytes());
        let machine: u16 = if cfg!(target_arch = "aarch64") {
            183
        } else {
            62
        };
        h[18..20].copy_from_slice(&machine.to_le_bytes());
        h[20..24].copy_from_slice(&1u32.to_le_bytes());
        h[52..54].copy_from_slice(&64u16.to_le_bytes());
        h
    }
    #[test]
    fn original_program_and_relocatable_shapes_stay_distinct() {
        for kind in [1, 2, 3, 4] {
            assert_eq!(native_elf(&header(kind), NativeArtifact::Module), kind == 1);
            assert_eq!(
                native_elf(&header(kind), NativeArtifact::Program),
                kind == 2 || kind == 3
            );
        }
    }
    #[test]
    fn truncation_class_endianness_version_machine_and_header_size_remain_rejected() {
        let good = header(1);
        for length in 0..64 {
            assert!(!native_elf(&good[..length], NativeArtifact::Module));
        }
        for index in [0, 4, 5, 6, 18, 20, 52] {
            let mut bad = good;
            bad[index] ^= 0xff;
            assert!(!native_elf(&bad, NativeArtifact::Module));
        }
    }
}
