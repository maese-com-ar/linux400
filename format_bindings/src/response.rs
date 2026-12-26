//! Versioned, bounded CF/CA response bytes for program bindings, entirely in memory.
mod c;
mod cobol;
pub mod exchange;
mod ffi;
pub mod validation;
use crate::{BindingError, Kind, RecordBinding, Status, error};
pub use l400_dspf::{FunctionKey, FunctionKind, FunctionResponse};
use l400_dspf::{Record, Submission};
use std::collections::{BTreeMap, BTreeSet};

pub const HEADER_BYTES: usize = 28;
pub const NONE_SELECTED: usize = 65535;
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
const MAGIC: &[u8; 8] = b"L4DRSP1\0";

#[derive(Debug, Clone)]
pub struct ResponseBinding {
    source: String,
    format: String,
    row_format: Option<String>,
    max_rows: usize,
    main: RecordBinding,
    row: Option<RecordBinding>,
    keys: BTreeMap<u8, FunctionKey>,
    max_bytes: usize,
}
impl ResponseBinding {
    /// Bind the existing main-format key table and optional subfile record/capacity.
    /// No installed object or display session is opened.
    pub fn compile(
        source: &str,
        format: &str,
        rows: Option<(&str, usize)>,
    ) -> Result<Self, BindingError> {
        let definition =
            l400_dspf::parse(source).map_err(|e| error(Status::InvalidSource, e.to_string()))?;
        let main_format = definition
            .formats()
            .get(format)
            .ok_or_else(|| error(Status::UnknownFormat, "Unknown main format"))?;
        if main_format.function_keys().is_empty() {
            return Err(error(
                Status::InvalidSource,
                "Response binding requires declared CF/CA on the main format",
            ));
        }
        let main = RecordBinding::compile(Kind::Display, source, format)?;
        let (row_format, max_rows, row) = if let Some((name, capacity)) = rows {
            if name == format || !(1..=4096).contains(&capacity) {
                return Err(error(
                    Status::InvalidArgument,
                    "Subfile requires a different format and capacity1..4096",
                ));
            }
            let record = definition
                .formats()
                .get(name)
                .ok_or_else(|| error(Status::UnknownFormat, "Unknown subfile format"))?;
            if !record.function_keys().is_empty() {
                return Err(error(
                    Status::InvalidSource,
                    "Subfile rows cannot declare CF/CA",
                ));
            }
            (
                Some(name.into()),
                capacity,
                Some(RecordBinding::compile(Kind::Display, source, name)?),
            )
        } else {
            (None, 0, None)
        };
        let max_bytes = HEADER_BYTES
            + main.record_len()
            + max_rows * row.as_ref().map_or(0, |r| 11 + r.record_len());
        if max_bytes > MAX_RESPONSE_BYTES {
            return Err(error(Status::Capacity, "Response capacity exceeds16MiB"));
        }
        Ok(Self {
            source: source.into(),
            format: format.into(),
            row_format,
            max_rows,
            main,
            row,
            keys: main_format.function_keys().clone(),
            max_bytes,
        })
    }
    pub fn main(&self) -> &RecordBinding {
        &self.main
    }
    pub fn row(&self) -> Option<&RecordBinding> {
        self.row.as_ref()
    }
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }
    pub fn max_rows(&self) -> usize {
        self.max_rows
    }
    /// Logical binding compatibility, not source identity/authority. Includes
    /// main/subfile layouts, capacity and the complete declared key metadata.
    pub fn contract(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "L4DRSP1|MAIN:{}|ROW:{}|MAX:{}",
            self.main.signature(),
            self.row.as_ref().map_or("-", |r| r.signature()),
            self.max_rows
        );
        for key in self.keys.values() {
            write!(
                out,
                "|K:{}:{}:{}:",
                key.number,
                if key.kind == FunctionKind::Command {
                    1
                } else {
                    2
                },
                key.indicator.unwrap_or(0)
            )
            .unwrap();
            if let Some(text) = &key.text {
                for byte in text.bytes() {
                    write!(out, "{byte:02X}").unwrap();
                }
            }
        }
        out
    }

    pub fn encode(&self, response: &FunctionResponse) -> Result<Vec<u8>, BindingError> {
        if self.keys.get(&response.key.number) != Some(&response.key) {
            return Err(error(
                Status::InvalidRecord,
                "Response key metadata differs from the compiled format",
            ));
        }
        let command = response.key.kind == FunctionKind::Command;
        if command != response.data.is_some() {
            return Err(error(
                Status::InvalidRecord,
                "CF requires data and CA must not contain input data",
            ));
        }
        let mut wire = vec![0; HEADER_BYTES];
        wire[..8].copy_from_slice(MAGIC);
        wire[8] = response.key.number;
        wire[9] = if command { 1 } else { 2 };
        wire[10] = response.key.indicator.unwrap_or(0);
        wire[11] = u8::from(command);
        put16(&mut wire, 14, NONE_SELECTED);
        if let Some(data) = &response.data {
            if data.rows.len() > self.max_rows {
                return Err(error(
                    Status::Capacity,
                    "Too many subfile rows for response binding",
                ));
            }
            let selected = match (data.rows.is_empty(), &data.selected_id) {
                (true, None) => NONE_SELECTED,
                (false, Some(id)) => data
                    .rows
                    .iter()
                    .position(|r| &r.id == id)
                    .ok_or_else(|| error(Status::InvalidRecord, "Selected row is missing"))?,
                _ => {
                    return Err(error(
                        Status::InvalidRecord,
                        "Selected row must match a nonempty subfile",
                    ));
                }
            };
            put16(&mut wire, 12, data.rows.len());
            put16(&mut wire, 14, selected);
            put32(&mut wire, 16, self.main.record_len());
            put32(
                &mut wire,
                20,
                self.row.as_ref().map_or(0, RecordBinding::record_len),
            );
            wire.extend(self.main.encode(&data.values)?);
            for record in &data.rows {
                if !id(&record.id) {
                    return Err(error(Status::InvalidRecord, "Invalid subfile row ID"));
                }
                wire.push(record.id.len() as u8);
                wire.extend(record.id.bytes());
                wire.resize(wire.len() + 10 - record.id.len(), 0);
                wire.extend(
                    self.row
                        .as_ref()
                        .ok_or_else(|| {
                            error(Status::InvalidRecord, "Rows without a subfile binding")
                        })?
                        .encode(&record.values)?,
                );
            }
        }
        let length = wire.len();
        put32(&mut wire, 24, length);
        // One decoder owns the canonical structural and logical checks.
        self.decode(&wire)?;
        Ok(wire)
    }
    /// No output bytes change unless the complete response passes validation and fits.
    pub fn encode_into(
        &self,
        response: &FunctionResponse,
        out: &mut [u8],
    ) -> Result<usize, BindingError> {
        let wire = self.encode(response)?;
        if wire.len() > out.len() {
            return Err(error(Status::Capacity, "Response output is too short"));
        }
        out[..wire.len()].copy_from_slice(&wire);
        Ok(wire.len())
    }
    pub fn decode(&self, wire: &[u8]) -> Result<FunctionResponse, BindingError> {
        let bad = || {
            error(
                Status::InvalidRecord,
                "Invalid or incompatible L4DRSP1 response",
            )
        };
        if wire.len() < HEADER_BYTES || wire.len() > self.max_bytes || &wire[..8] != MAGIC {
            return Err(bad());
        }
        let key = self.keys.get(&wire[8]).ok_or_else(bad)?.clone();
        let command = key.kind == FunctionKind::Command;
        if wire[9] != if command { 1 } else { 2 }
            || wire[10] != key.indicator.unwrap_or(0)
            || wire[11] != u8::from(command)
            || read32(wire, 24) != wire.len()
        {
            return Err(bad());
        }
        let count = read16(wire, 12);
        let selected = read16(wire, 14);
        let main_bytes = read32(wire, 16);
        let row_bytes = read32(wire, 20);
        if !command {
            if wire.len() != HEADER_BYTES
                || count != 0
                || selected != NONE_SELECTED
                || main_bytes != 0
                || row_bytes != 0
            {
                return Err(bad());
            }
            return Ok(FunctionResponse { key, data: None });
        }
        if count > self.max_rows
            || main_bytes != self.main.record_len()
            || row_bytes != self.row.as_ref().map_or(0, RecordBinding::record_len)
            || HEADER_BYTES + main_bytes + count * (11 + row_bytes) != wire.len()
            || (count == 0 && selected != NONE_SELECTED)
            || (count > 0 && selected >= count)
        {
            return Err(bad());
        }
        let values = self
            .main
            .decode(&wire[HEADER_BYTES..HEADER_BYTES + main_bytes])?;
        let mut rows = Vec::with_capacity(count);
        let mut ids = BTreeSet::new();
        let mut offset = HEADER_BYTES + main_bytes;
        for _ in 0..count {
            let length = usize::from(wire[offset]);
            if !(1..=10).contains(&length)
                || wire[offset + 1 + length..offset + 11]
                    .iter()
                    .any(|b| *b != 0)
            {
                return Err(bad());
            }
            let name =
                std::str::from_utf8(&wire[offset + 1..offset + 1 + length]).map_err(|_| bad())?;
            if !id(name) || !ids.insert(name) {
                return Err(bad());
            }
            let values = self
                .row
                .as_ref()
                .ok_or_else(bad)?
                .decode(&wire[offset + 11..offset + 11 + row_bytes])?;
            rows.push(Record {
                id: name.into(),
                values,
            });
            offset += 11 + row_bytes;
        }
        let selected_id = if selected == NONE_SELECTED {
            None
        } else {
            Some(rows[selected].id.clone())
        };
        Ok(FunctionResponse {
            key,
            data: Some(Submission {
                values,
                rows,
                selected_id,
            }),
        })
    }
}
fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 10
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn put16(w: &mut [u8], p: usize, n: usize) {
    w[p..p + 2].copy_from_slice(&(n as u16).to_le_bytes());
}
fn put32(w: &mut [u8], p: usize, n: usize) {
    w[p..p + 4].copy_from_slice(&(n as u32).to_le_bytes());
}
fn read16(w: &[u8], p: usize) -> usize {
    u16::from_le_bytes(w[p..p + 2].try_into().unwrap()) as usize
}
fn read32(w: &[u8], p: usize) -> usize {
    u32::from_le_bytes(w[p..p + 4].try_into().unwrap()) as usize
}
