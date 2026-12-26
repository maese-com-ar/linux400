//! Captured references are build data. Loading requires real candidate models.
use crate::{
    Catalog, ErrorCode, FileName, FormatReference, Kind, MAX_MANIFEST_BYTES, ModelError, error,
    name,
};
const VERSION: &str = "L400FMTREF1";
impl FormatReference {
    /// Canonical dependency description, without DDS, paths or object authority.
    pub fn manifest(&self) -> Vec<u8> {
        format!(
            "{VERSION}\nFILE {} {}\nATTRIBUTE {}\nFORMAT {}\nRECORD {}\nSIGNATURE {}\n{}\nEND\n",
            self.file.library(),
            self.file.object(),
            if self.kind == Kind::Display {
                "DSPF"
            } else {
                "PRTF"
            },
            self.format,
            self.record_bytes,
            self.signature.len(),
            self.signature
        )
        .into_bytes()
    }
}
impl Catalog {
    /// Parse bounded canonical metadata and require an exact structural match
    /// against a real file in this candidate catalog before returning a reference.
    pub fn reference_from_manifest(&self, input: &[u8]) -> Result<FormatReference, ModelError> {
        let invalid = || {
            error(
                ErrorCode::InvalidManifest,
                "Invalid captured format reference",
            )
        };
        if input.len() > MAX_MANIFEST_BYTES {
            return Err(error(
                ErrorCode::Capacity,
                "Reference manifest exceeds262144 bytes",
            ));
        }
        let text = std::str::from_utf8(input).map_err(|_| invalid())?;
        let mut lines = text.split('\n');
        if lines.next() != Some(VERSION) {
            return Err(error(
                ErrorCode::UnsupportedVersion,
                "Unsupported captured-reference version",
            ));
        }
        let names = lines
            .next()
            .and_then(|s| s.strip_prefix("FILE "))
            .and_then(|s| s.split_once(' '))
            .ok_or_else(invalid)?;
        let file = FileName::new(names.0, names.1)?;
        let kind = match lines.next() {
            Some("ATTRIBUTE DSPF") => Kind::Display,
            Some("ATTRIBUTE PRTF") => Kind::Printer,
            _ => return Err(invalid()),
        };
        let format = lines
            .next()
            .and_then(|s| s.strip_prefix("FORMAT "))
            .filter(|s| name(s))
            .ok_or_else(invalid)?
            .to_string();
        let bytes = lines
            .next()
            .and_then(|s| s.strip_prefix("RECORD "))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n > 0 && *n <= 65535)
            .ok_or_else(invalid)?;
        let size = lines
            .next()
            .and_then(|s| s.strip_prefix("SIGNATURE "))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| *n <= 65535)
            .ok_or_else(invalid)?;
        let signature = lines
            .next()
            .filter(|s| s.len() == size && s.is_ascii())
            .ok_or_else(invalid)?
            .to_string();
        if lines.next() != Some("END") || lines.next() != Some("") || lines.next().is_some() {
            return Err(invalid());
        }
        let reference = FormatReference {
            file,
            kind,
            format,
            signature,
            record_bytes: bytes,
        };
        // Supplied sizes/signatures never become an executable layout.
        self.resolve(&reference)?;
        if reference.manifest() != input {
            return Err(invalid());
        }
        Ok(reference)
    }
}
