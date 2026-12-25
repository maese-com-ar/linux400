//! Fixed-scale decimal text, never floating point or implicit rounding.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Specification {
    pub(super) precision: u8,
    pub(super) scale: u8,
}
impl Specification {
    fn new(precision: u8, scale: u8) -> Result<Self> {
        // Same bounded precision/scale domain as the existing PF/SQL engine.
        if !(1..=63).contains(&precision) || scale > precision {
            return Err(invalid("DEC requires precision1..63 and scale0..precision"));
        }
        Ok(Self { precision, scale })
    }
    pub(super) fn parse(raw: &str) -> Result<Self> {
        if !raw.is_ascii() {
            return Err(invalid("DEC LEN requires ASCII precision and scale"));
        }
        let parts: Vec<_> = raw.split_ascii_whitespace().collect();
        if parts.len() != 2 || parts.iter().any(|p| !p.bytes().all(|b| b.is_ascii_digit())) {
            return Err(invalid(
                "DEC LEN requires two explicit integers: LEN(precision scale)",
            ));
        }
        Self::new(
            parts[0].parse().map_err(invalid)?,
            parts[1].parse().map_err(invalid)?,
        )
    }
    pub(super) fn normalize(self, value: &str) -> Result<Vec<u8>> {
        if value.is_empty() || value.len() > LIMIT {
            return Err(invalid("DEC VALUE requires1..2000 ASCII bytes"));
        }
        let (negative, unsigned) = if let Some(v) = value.strip_prefix('-') {
            (true, v)
        } else {
            (false, value.strip_prefix('+').unwrap_or(value))
        };
        let mut parts = unsigned.split('.');
        let integer = parts.next().unwrap_or("");
        let fraction = parts.next();
        if parts.next().is_some()
            || integer.is_empty()
            || !integer.bytes().all(|b| b.is_ascii_digit())
            || fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid(
                "DEC VALUE requires signed plain decimal digits; no whitespace or exponent",
            ));
        }
        let integer = integer.trim_start_matches('0');
        let fraction = fraction.unwrap_or("");
        if integer.len() > usize::from(self.precision - self.scale)
            || fraction.len() > usize::from(self.scale)
        {
            return Err(invalid(
                "DEC VALUE exceeds precision/scale; no rounding or truncation",
            ));
        }
        let nonzero = !integer.is_empty() || fraction.bytes().any(|b| b != b'0');
        let mut result = Vec::with_capacity(usize::from(self.precision) + 3);
        if negative && nonzero {
            result.push(b'-');
        }
        result.extend_from_slice(if integer.is_empty() {
            b"0"
        } else {
            integer.as_bytes()
        });
        if self.scale > 0 {
            result.push(b'.');
            result.extend_from_slice(fraction.as_bytes());
            result.resize(
                result.len() + usize::from(self.scale) - fraction.len(),
                b'0',
            );
        }
        Ok(result)
    }
    pub(super) fn encode(self, value: &[u8]) -> Vec<u8> {
        let mut bytes = b"L4A3D".to_vec();
        bytes.extend([self.precision, self.scale]);
        bytes.extend_from_slice(&(value.len() as u16).to_be_bytes());
        bytes.extend_from_slice(value);
        bytes
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Area> {
        if bytes.len() < 9 || !bytes.starts_with(b"L4A3D") {
            return Err(invalid("Corrupt decimal data area header"));
        }
        let spec = Self::new(bytes[5], bytes[6])?;
        let length = usize::from(u16::from_be_bytes([bytes[7], bytes[8]]));
        if length > 66 || bytes.len() != 9 + length {
            return Err(invalid("Corrupt decimal data area length"));
        }
        let value = std::str::from_utf8(&bytes[9..]).map_err(invalid)?;
        let canonical = spec.normalize(value)?;
        if canonical != bytes[9..] {
            return Err(invalid(
                "Noncanonical decimal data area; no automatic repair",
            ));
        }
        Ok(Area(canonical, Kind::Decimal(spec)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_values_beyond_float_range_sign_padding_and_negative_zero() {
        let spec = Specification::parse("18 2").unwrap();
        for (input, expected) in [
            ("9007199254740992.03", "9007199254740992.03"),
            ("-9007199254740992.03", "-9007199254740992.03"),
            ("+0001.2", "1.20"),
            ("-000.00", "0.00"),
            ("0", "0.00"),
        ] {
            let value = spec.normalize(input).unwrap();
            assert_eq!(value, expected.as_bytes());
            let decoded = Specification::decode(&spec.encode(&value)).unwrap();
            assert_eq!(decoded, Area(value, Kind::Decimal(spec)));
        }
    }
    #[test]
    fn every_supported_precision_scale_accepts_its_exact_boundary_without_coercion() {
        for precision in 1..=63 {
            for scale in 0..=precision {
                let spec = Specification::new(precision, scale).unwrap();
                let integer = if scale == precision {
                    "0".into()
                } else {
                    "9".repeat(usize::from(precision - scale))
                };
                let maximum = if scale == 0 {
                    integer
                } else {
                    format!("{integer}.{}", "9".repeat(scale.into()))
                };
                for value in [maximum.clone(), format!("-{maximum}")] {
                    let canonical = spec.normalize(&value).unwrap();
                    assert_eq!(canonical, value.as_bytes());
                    assert_eq!(
                        Specification::decode(&spec.encode(&canonical)).unwrap().0,
                        canonical
                    );
                }
                let overflow = format!("1{}", "0".repeat(usize::from(precision - scale)));
                assert!(spec.normalize(&overflow).is_err());
                let excess = format!("0.{}", "0".repeat(usize::from(scale) + 1));
                assert!(spec.normalize(&excess).is_err());
            }
        }
    }
    #[test]
    fn malformed_specifications_and_values_are_explicit_errors() {
        for raw in [
            "",
            "1",
            "1 0 0",
            "0 0",
            "64 0",
            "2 3",
            "-1 0",
            "+1 0",
            "1 -1",
            "2 a",
            "2\u{a0}1",
            "9999999999999999999999 0",
        ] {
            assert!(Specification::parse(raw).is_err(), "{raw}");
        }
        let spec = Specification::new(4, 2).unwrap();
        for value in [
            "", "100", "99.999", "0.000", ".1", "1.", "+", "--1", "+-1", "1e0", "NaN", "Infinity",
            " 1", "1 ", "1,2", "１", "1\0", "1\n",
        ] {
            assert!(spec.normalize(value).is_err(), "{value:?}");
        }
        assert!(spec.normalize(&"0".repeat(2001)).is_err());
        assert_eq!(spec.normalize(&"0".repeat(2000)).unwrap(), b"0.00");
        assert!(Specification::new(3, 0).unwrap().normalize("1.0").is_err());
    }
    #[test]
    fn corrupt_or_noncanonical_storage_is_never_normalized_on_read() {
        let spec = Specification::new(4, 2).unwrap();
        let bytes = spec.encode(b"-1.20");
        for length in 0..bytes.len() {
            assert!(Area::decode(&bytes[..length]).is_err());
        }
        for (index, byte) in [
            (4, b'X'),
            (5, 0),
            (5, 64),
            (6, 5),
            (7, 1),
            (8, 1),
            (9, b'+'),
            (10, b'X'),
        ] {
            let mut bad = bytes.clone();
            bad[index] = byte;
            assert!(Area::decode(&bad).is_err());
        }
        for value in [
            b"01.20".as_slice(),
            b"+1.20",
            b"-0.00",
            b"1.2",
            b"1.200",
            b"1e0",
            b"\xff",
        ] {
            assert!(Area::decode(&spec.encode(value)).is_err());
        }
        let mut bad = bytes;
        bad.push(b'0');
        assert!(Area::decode(&bad).is_err());
    }
}
