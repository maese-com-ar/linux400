use super::*;
impl Program {
    pub(crate) fn decode(
        &self,
        bytes: &[u8],
        flags: &[u8],
    ) -> Result<BTreeMap<String, Option<String>>, Diagnostic> {
        self.decode_fields(bytes, flags, false)
    }
    /// A keyed READ consumes only RECORD KEY. Its key is nonnullable by contract;
    /// unrelated FD fields and their NULL indicators need not be initialized.
    pub(crate) fn decode_key(
        &self,
        bytes: &[u8],
    ) -> Result<BTreeMap<String, Option<String>>, Diagnostic> {
        self.decode_fields(bytes, &[], true)
    }
    fn decode_fields(
        &self,
        bytes: &[u8],
        flags: &[u8],
        key_only: bool,
    ) -> Result<BTreeMap<String, Option<String>>, Diagnostic> {
        if bytes.len() != self.length || (!key_only && flags.len() != self.flags_length()) {
            return Err(error("Native FD/indicator length differs"));
        }
        let mut nulls = BTreeSet::new();
        if !key_only {
            for (i, name) in self.config.nulls.keys().enumerate() {
                match &flags[i * 5..i * 5 + 5] {
                    b"0000+" => (),
                    b"0001-" => {
                        nulls.insert(name.as_str());
                    }
                    _ => return Err(error("NULL indicator must be exact signed DISPLAY -1 or0")),
                }
            }
        }
        let mut offset = 0;
        let mut values = BTreeMap::new();
        for f in self.binding.fields() {
            let len = match f.kind() {
                DataType::Character { length } => *length,
                DataType::Decimal { precision, .. } => *precision as usize + 1,
                _ => unreachable!(),
            };
            let b = &bytes[offset..offset + len];
            offset += len;
            if key_only && f.name() != self.config.key {
                continue;
            }
            let value = if nulls.contains(f.name()) {
                None
            } else {
                Some(match f.kind() {
                    DataType::Character { .. } => {
                        if b.iter().any(|c| !c.is_ascii() || c.is_ascii_control()) {
                            return Err(error("CHAR requires printable ASCII"));
                        }
                        std::str::from_utf8(b)
                            .map_err(|_| error("Invalid CHAR"))?
                            .trim_end_matches(' ')
                            .to_string()
                    }
                    DataType::Decimal { precision, scale } => {
                        if !b[..*precision as usize].iter().all(u8::is_ascii_digit)
                            || !matches!(b.last(), Some(b'+') | Some(b'-'))
                        {
                            return Err(error("Invalid signed DISPLAY decimal; no conversion"));
                        }
                        let coefficient = std::str::from_utf8(&b[..*precision as usize])
                            .unwrap()
                            .parse::<i128>()
                            .map_err(|_| error("DISPLAY coefficient exceeds precision"))?;
                        let kind = l400_prtf::DecimalType::new(*precision, *scale)
                            .map_err(|e| error(e.to_string()))?;
                        kind.encode(if b.last() == Some(&b'-') {
                            -coefficient
                        } else {
                            coefficient
                        })
                        .map_err(|e| error(e.to_string()))?
                    }
                    _ => unreachable!(),
                })
            };
            values.insert(f.name().to_string(), value);
        }
        Ok(values)
    }
    /// Stage all fields and indicators; NULL preserves the previous FD field.
    pub(crate) fn encode(
        &self,
        values: &BTreeMap<String, Option<String>>,
        old: &[u8],
    ) -> Result<(Vec<u8>, Vec<u8>), Diagnostic> {
        if old.len() != self.length || values.len() != self.binding.fields().len() {
            return Err(error("Returned record shape differs"));
        }
        let mut out = old.to_vec();
        let mut flags = vec![b'0'; self.flags_length()];
        for c in flags.as_chunks_mut::<5>().0 {
            c[4] = b'+';
        }
        let mut offset = 0;
        for f in self.binding.fields() {
            let len = match f.kind() {
                DataType::Character { length } => *length,
                DataType::Decimal { precision, .. } => *precision as usize + 1,
                _ => unreachable!(),
            };
            let slot = &mut out[offset..offset + len];
            offset += len;
            let value = values
                .get(f.name())
                .ok_or_else(|| error("Missing returned field"))?;
            let Some(value) = value else {
                let index = self
                    .config
                    .nulls
                    .keys()
                    .position(|n| n == f.name())
                    .ok_or_else(|| error("Unexpected NULL in nonnullable FD"))?;
                flags[index * 5..index * 5 + 5].copy_from_slice(b"0001-");
                continue;
            };
            match f.kind() {
                DataType::Character { length } => {
                    if value.len() > *length
                        || value.bytes().any(|b| !b.is_ascii() || b.is_ascii_control())
                    {
                        return Err(error("CHAR read would truncate or convert"));
                    }
                    slot.fill(b' ');
                    slot[..value.len()].copy_from_slice(value.as_bytes());
                }
                DataType::Decimal { precision, scale } => {
                    let negative = value.starts_with('-');
                    let v = value.strip_prefix('-').unwrap_or(value);
                    let (a, b) = v.split_once('.').unwrap_or((v, ""));
                    if a.is_empty()
                        || !a.bytes().chain(b.bytes()).all(|b| b.is_ascii_digit())
                        || b.len() != *scale as usize
                    {
                        return Err(error("Returned DEC must have exact declared scale"));
                    }
                    let a = a.trim_start_matches('0');
                    if a.len() > (*precision - *scale) as usize {
                        return Err(error("Returned DEC exceeds native PIC"));
                    }
                    slot.fill(b'0');
                    let cut = (*precision - *scale) as usize;
                    slot[cut - a.len()..cut].copy_from_slice(a.as_bytes());
                    slot[cut..*precision as usize].copy_from_slice(b.as_bytes());
                    slot[*precision as usize] = if negative { b'-' } else { b'+' };
                }
                _ => unreachable!(),
            }
        }
        Ok((out, flags))
    }
}
