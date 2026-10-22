use crate::{CompiledFile, ErrorCode, FileName, Kind, MAX_MANIFEST_BYTES, ModelError, error};
use std::fmt::Write;

const VERSION: &str = "L400FMTFILE1";

impl CompiledFile {
    /// Canonical, source-bearing description for future catalog storage. This
    /// does not write a file or publish an object. Source is length delimited.
    pub fn manifest(&self) -> Vec<u8> {
        let mut out = format!(
            "{VERSION}\nFILE {} {}\nTYPE *FILE\nATTRIBUTE {}\nPROFILE L400TXT1\nSOURCE {}\n",
            self.file.library(),
            self.file.object(),
            self.attribute(),
            self.source.len()
        );
        out.push_str(&self.source);
        writeln!(out, "\nFORMATS {}", self.records.len()).expect("String write");
        for (name, binding) in &self.records {
            let (height, width) = self.dimensions(name);
            writeln!(
                out,
                "FORMAT {name} {height} {width} {} {}",
                binding.record_len(),
                binding.signature().len()
            )
            .expect("String write");
            writeln!(out, "{}", binding.signature()).expect("String write");
        }
        out.push_str("END\n");
        out.into_bytes()
    }

    /// Recompile source using the real parsers, then require every manifest byte
    /// to match regenerated metadata. Never trust supplied offsets/descriptors.
    pub fn from_manifest(input: &[u8]) -> Result<Self, ModelError> {
        if input.len() > MAX_MANIFEST_BYTES {
            return Err(error(
                ErrorCode::Capacity,
                "Compiled-file manifest exceeds 262144 bytes",
            ));
        }
        let text = std::str::from_utf8(input)
            .map_err(|_| error(ErrorCode::InvalidManifest, "Manifest must be UTF-8 text"))?;
        let mut cursor = Cursor { rest: text };
        if cursor.line()? != VERSION {
            return Err(error(
                ErrorCode::UnsupportedVersion,
                "Unsupported compiled-file manifest version",
            ));
        }
        let file_line = cursor.line()?;
        let names = file_line
            .strip_prefix("FILE ")
            .and_then(|s| s.split_once(' '))
            .ok_or_else(|| error(ErrorCode::InvalidManifest, "Expected FILE library object"))?;
        let file = FileName::new(names.0, names.1)?;
        if cursor.line()? != "TYPE *FILE" {
            return Err(error(
                ErrorCode::InvalidManifest,
                "Manifest requires TYPE *FILE",
            ));
        }
        let kind = match cursor.line()? {
            "ATTRIBUTE DSPF" => Kind::Display,
            "ATTRIBUTE PRTF" => Kind::Printer,
            _ => {
                return Err(error(
                    ErrorCode::InvalidManifest,
                    "Manifest requires ATTRIBUTE DSPF or PRTF",
                ));
            }
        };
        if cursor.line()? != "PROFILE L400TXT1" {
            return Err(error(
                ErrorCode::UnsupportedVersion,
                "Unsupported record profile",
            ));
        }
        let source_bytes = cursor
            .line()?
            .strip_prefix("SOURCE ")
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or_else(|| error(ErrorCode::InvalidManifest, "Invalid source length"))?;
        if source_bytes > 65536 {
            return Err(error(
                ErrorCode::Capacity,
                "Manifest DDS source exceeds 65536 bytes",
            ));
        }
        let source = cursor.rest.get(..source_bytes).ok_or_else(|| {
            error(
                ErrorCode::InvalidManifest,
                "Incomplete source or invalid text boundary",
            )
        })?;
        let compiled = Self::compile(file, kind, source)?;
        if compiled.manifest() != input {
            return Err(error(
                ErrorCode::InvalidManifest,
                "Manifest metadata, ordering or source length does not match compiled file",
            ));
        }
        Ok(compiled)
    }
}

struct Cursor<'a> {
    rest: &'a str,
}
impl<'a> Cursor<'a> {
    fn line(&mut self) -> Result<&'a str, ModelError> {
        let (line, rest) = self
            .rest
            .split_once('\n')
            .ok_or_else(|| error(ErrorCode::InvalidManifest, "Incomplete manifest header"))?;
        self.rest = rest;
        Ok(line)
    }
}
