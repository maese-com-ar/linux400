//! Explicit interpreted parameter-bearing format. This is not native approval.
use super::{Fault, Template};

pub const ATTRIBUTE: &str = "CLJOB2";
const MAGIC: &[u8] = b"L400CLJOB2\n";

fn parse(source: &str) -> Result<Template, Fault> {
    let program = Template::parse(source)?;
    if program.parameter_count() == 0 {
        return Err(Fault::ArgumentCount);
    }
    Ok(program)
}
pub fn encode(source: &str) -> Result<Vec<u8>, Fault> {
    parse(source)?;
    Ok([MAGIC, source.as_bytes()].concat())
}
pub fn decode(bytes: &[u8]) -> Result<Template, Fault> {
    let source = bytes.strip_prefix(MAGIC).ok_or(Fault::Unsupported)?;
    parse(std::str::from_utf8(source).map_err(|_| Fault::Unsupported)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str =
        "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nCHGVAR VAR(&N) VALUE(&N + 1)\nENDPGM";
    #[test]
    fn parameter_artifact_preserves_validated_source_and_parameter_contract() {
        let bytes = encode(SOURCE).unwrap();
        assert_eq!(&bytes[MAGIC.len()..], SOURCE.as_bytes());
        assert_eq!(decode(&bytes).unwrap().parameter_count(), 1);
    }
    #[test]
    fn parameter_artifact_rejects_unknown_version_encoding_and_unbounded_input() {
        for bytes in [
            b"L400CLJOB1\n".as_slice(),
            b"L400CLJOB2\n\xff",
            b"L400CLJOB2\nPGM\0",
        ] {
            assert!(decode(bytes).is_err());
        }
        assert!(encode(&" ".repeat(65537)).is_err());
    }
    #[test]
    fn parameter_artifact_requires_parameters_and_full_supported_source() {
        for source in [
            "PGM\nENDPGM",
            "PGM PARM(&N)\nENDPGM",
            "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT) LEN(8)\nENDPGM",
            "PGM PARM(&N)\nDCL VAR(&N) TYPE(*INT)\nIF COND(1 EQ 2) THEN(CALL PGM(APP/X))\nENDPGM",
        ] {
            assert!(encode(source).is_err(), "{source}");
        }
    }
}
