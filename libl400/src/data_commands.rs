//! Command adapters for the existing record and queue backend.
//! Transactional SQL/record integration is tracked separately by D04.

use crate::auth::{L400Authority, L400Identity, check_authority_for_identity};
use crate::db::{self, PfField, PfSchema, PhysicalFile};
use crate::dtaq::DataQueue;
use crate::object::{
    describe_object, resolve_l400_root, resolve_object_path, validate_object_name,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
#[error("{detail}")]
pub struct CommandError {
    pub code: &'static str,
    pub detail: String,
}

type Result<T> = std::result::Result<T, CommandError>;

fn error(code: &'static str, detail: impl ToString) -> CommandError {
    CommandError {
        code,
        detail: detail.to_string(),
    }
}

fn backend(detail: impl ToString) -> CommandError {
    error("CPF0001", detail)
}

fn invalid(detail: impl ToString) -> CommandError {
    error("CPF0006", detail)
}

fn required<'a>(fields: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    fields
        .get(name)
        .map(String::as_str)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(format!("{name} is required")))
}

fn authorize(path: &Path, authority: L400Authority) -> Result<()> {
    if check_authority_for_identity(path, &L400Identity::from_env(), authority).map_err(backend)? {
        Ok(())
    } else {
        Err(error("CPF2204", "Authority insufficient"))
    }
}

fn object_path(fields: &BTreeMap<String, String>, key: &str) -> Result<PathBuf> {
    let kind = if key == "DTAQ" { "*DTAQ" } else { "*FILE" };
    crate::object::resolve_typed_object_path(
        &resolve_l400_root(),
        required(fields, key)?,
        fields.get("LIB").map(String::as_str),
        kind,
    )
    .map_err(|e| match e {
        crate::object::ObjectError::NotFound(_) => error("CPF9801", "Object not found"),
        other => invalid(other),
    })
}

fn creation_target(path: &Path) -> Result<(&Path, &str)> {
    if path.exists() {
        return Err(error("CPF0001", "Object already exists"));
    }
    let parent = path.parent().ok_or_else(|| invalid("Missing library"))?;
    let library = describe_object(parent).map_err(backend)?;
    if library.objtype != "*LIB" {
        return Err(error("CPF9802", "Target is not a library"));
    }
    authorize(parent, L400Authority::Change)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("Invalid name"))?;
    validate_object_name(name).map_err(invalid)?;
    Ok((parent, name))
}

fn existing(
    path: &Path,
    kind: &str,
    attribute: Option<&str>,
    authority: L400Authority,
) -> Result<()> {
    if !path.exists() {
        return Err(error("CPF9801", "Object not found"));
    }
    if let Some(parent) = path.parent() {
        authorize(parent, L400Authority::Use)?;
    }
    let object = describe_object(path).map_err(backend)?;
    if object.objtype != kind
        || attribute.is_some_and(|attr| object.attribute.as_deref() != Some(attr))
    {
        return Err(error("CPF9802", "Object type or attribute incorrect"));
    }
    authorize(path, authority)
}

fn member(fields: &BTreeMap<String, String>) -> Result<String> {
    let value = fields
        .get("MBR")
        .map(String::as_str)
        .unwrap_or("*FIRST")
        .trim()
        .to_uppercase();
    if value == "*FIRST" {
        Ok(db::DEFAULT_PF_MEMBER.into())
    } else {
        validate_object_name(&value).map_err(invalid)?;
        Ok(value)
    }
}

fn schema(fields: &BTreeMap<String, String>) -> Result<PfSchema> {
    let record_len = fields
        .get("RCDLEN")
        .map(String::as_str)
        .unwrap_or("80")
        .parse::<u32>()
        .map_err(|_| invalid("Invalid RCDLEN"))?;
    if record_len == 0 || record_len > 1_048_576 {
        return Err(invalid("RCDLEN must be between 1 and 1048576 bytes"));
    }
    let mut schema = PfSchema::minimal(record_len);
    if let Some(spec) = fields.get("FIELDS") {
        for field in spec.split(',') {
            let pieces = field.splitn(4, ':').collect::<Vec<_>>();
            if pieces.len() < 3 {
                return Err(invalid("FIELDS requires NAME:TYPE:LENGTH[:TEXT]"));
            }
            let name = pieces[0].trim().to_uppercase();
            let type_ = pieces[1].trim().to_uppercase();
            if !matches!(name.as_str(), "KEY" | "DATA") || !matches!(type_.as_str(), "CHAR" | "NUM")
            {
                return Err(error(
                    "CPF9898",
                    "This backend supports KEY/DATA fields of type CHAR or NUM",
                ));
            }
            if schema.fields.iter().any(|field| field.name == name) {
                return Err(invalid("Duplicate field"));
            }
            let length = pieces[2]
                .trim()
                .parse::<u32>()
                .map_err(|_| invalid("Invalid field length"))?;
            if length == 0 || length > record_len {
                return Err(invalid("Field length exceeds record length or is zero"));
            }
            schema.fields.push(PfField {
                name,
                type_,
                length,
                text: pieces.get(3).map(|v| v.to_string()),
            });
        }
    }
    if fields
        .get("KEY")
        .is_some_and(|key| !key.eq_ignore_ascii_case("KEY"))
    {
        return Err(error("CPF9898", "This backend supports KEY(KEY) only"));
    }
    Ok(schema)
}

fn command_fields(command: &str, raw: &str) -> Result<BTreeMap<String, String>> {
    let mut fields = crate::cl::parse_fields(raw).map_err(invalid)?;
    let allowed: &[&str] = match command {
        "CRTPF" => &["FILE", "LIB", "RCDLEN", "FIELDS", "KEY", "TEXT"],
        "CRTLF" => &["FILE", "LIB", "SRCFILE", "SRCLIB", "KEY", "TEXT"],
        "DSPPFM" => &["FILE", "LIB", "MBR", "DETAIL"],
        "ADDPFM" => &["FILE", "LIB", "MBR"],
        "WRTPFM" => &["FILE", "LIB", "MBR", "KEY", "DATA"],
        "CLRPFM" => &["FILE", "LIB", "MBR", "CONFIRM"],
        "CRTDTAQ" => &[
            "DTAQ",
            "LIB",
            "SEQ",
            "KEYLEN",
            "MAXLEN",
            "MAXENTRIES",
            "MAXBYTES",
        ],
        "SNDDTAQ" => &["DTAQ", "LIB", "MSG", "DATAHEX", "OBJID", "KEYHEX"],
        "RCVDTAQ" => &[
            "DTAQ", "LIB", "WAIT", "OBJID", "KEYHEX", "KEYORDER", "PEEK", "RCVFMT", "MAXLEN",
        ],
        "DSPDTAQ" => &["DTAQ", "OBJ", "LIB", "KEYHEX", "KEYORDER"],
        _ => return Err(invalid("Unknown data command")),
    };
    if let Some(key) = fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(format!("Unknown parameter {key}")));
    }
    // This provider has only the read-only text listing. It never supplies
    // an editable table and cannot accept a REVISION on a write.
    if command == "DSPPFM"
        && fields
            .get("DETAIL")
            .is_some_and(|v| !matches!(v.as_str(), "*DATA" | "*EDIT"))
    {
        return Err(invalid("DETAIL requires *DATA or *EDIT"));
    }
    if command == "DSPDTAQ"
        && let Some(object) = fields.remove("OBJ")
        && fields.insert("DTAQ".into(), object).is_some()
    {
        return Err(invalid("Specify DTAQ or OBJ, not both"));
    }
    Ok(fields)
}

fn exact_key(fields: &BTreeMap<String, String>) -> Result<Option<Vec<u8>>> {
    fields
        .get("KEYHEX")
        .map(|raw| {
            if raw.is_empty()
                || raw.len() > 512
                || raw.len() % 2 != 0
                || !raw.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(invalid("KEYHEX must encode 1..256 exact bytes"));
            }
            (0..raw.len())
                .step_by(2)
                .map(|n| u8::from_str_radix(&raw[n..n + 2], 16).map_err(invalid))
                .collect()
        })
        .transpose()
}

fn queue_payload(fields: &BTreeMap<String, String>) -> Result<std::borrow::Cow<'_, [u8]>> {
    match (fields.get("MSG"), fields.get("DATAHEX")) {
        (Some(_), None) => Ok(std::borrow::Cow::Borrowed(
            required(fields, "MSG")?.as_bytes(),
        )),
        (None, Some(raw)) => {
            if (raw.is_empty() && fields.contains_key("KEYHEX"))
                || raw.len() > 2 * 64512
                || raw.len() % 2 != 0
                || !raw.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(invalid(
                    "DATAHEX must encode 0..64512 exact bytes (keyed requires nonempty)",
                ));
            }
            (0..raw.len())
                .step_by(2)
                .map(|n| u8::from_str_radix(&raw[n..n + 2], 16).map_err(invalid))
                .collect::<Result<Vec<_>>>()
                .map(std::borrow::Cow::Owned)
        }
        _ => Err(invalid("Specify exactly one of MSG or DATAHEX")),
    }
}
fn queue_rows(
    queue: &DataQueue,
    key: Option<&[u8]>,
    entries: usize,
    bytes: usize,
) -> Result<Vec<(u64, Vec<u8>)>> {
    match key {
        Some(k) => queue
            .read_keyed_eq_bounded(k, entries, bytes)
            .map_err(backend),
        None => queue.read_all_bounded(entries, bytes).map_err(backend),
    }
}
fn queue_identity(path: &Path) -> Result<String> {
    let id = crate::storage::read_string_attr(path, crate::object::L400_ID_ATTR)
        .map_err(backend)?
        .ok_or_else(|| backend("Queue has no stable identity"))?;
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
    {
        return Err(backend("Invalid queue identity"));
    }
    Ok(id)
}

pub(crate) fn display_queue(raw: &str) -> Result<crate::service::CommandOutput> {
    let fields = command_fields("DSPDTAQ", raw)?;
    let path = object_path(&fields, "DTAQ")?;
    existing(&path, "*DTAQ", None, L400Authority::Use)?;
    let identity = queue_identity(&path)?;
    let object = describe_object(&path).map_err(backend)?;
    let queue = DataQueue::open(&path).map_err(backend)?;
    let key = exact_key(&fields)?;
    let order = fields
        .get("KEYORDER")
        .map(String::as_str)
        .unwrap_or("EQ")
        .parse::<crate::dtaq::KeyOrder>()
        .map_err(invalid)?;
    if queue.key_length().is_none() && fields.contains_key("KEYORDER") {
        return Err(invalid("KEYORDER requires keyed DTAQ"));
    }
    let relational = queue.key_length().is_some() && order != crate::dtaq::KeyOrder::Eq;
    let mut keys = Vec::new();
    let rows = if queue.key_length().is_some() && key.is_none() {
        Vec::new()
    } else if relational {
        queue
            .read_keyed_bounded(key.as_deref().unwrap(), order, 1024, 128 * 1024)
            .map_err(backend)?
            .into_iter()
            .map(|e| {
                keys.push(e.key.iter().map(|b| format!("{b:02x}")).collect::<String>());
                (e.sequence, e.data)
            })
            .collect()
    } else {
        queue_rows(&queue, key.as_deref(), 1024, 128 * 1024)?
    };
    let mut message = "SEQUENCE MESSAGE\n".to_string();
    for (sequence, bytes) in &rows {
        message.push_str(&format!("{sequence} {}\n", String::from_utf8_lossy(bytes)));
    }
    use crate::service::ResultTable;
    let mut columns: Vec<String> = ["DTAQ", "ID", "COUNT"].map(String::from).into();
    let mut metadata = vec![
        Some(format!(
            "{}/{}",
            object.library.unwrap_or_else(|| "QTEMP".into()),
            object.name
        )),
        Some(identity),
        Some(rows.len().to_string()),
    ];
    if let Some(length) = queue.key_length() {
        columns.extend(["KEYLEN", "KEYHEX", "KEYORDER"].map(String::from));
        metadata.extend([
            Some(length.to_string()),
            key.as_ref()
                .map(|k| k.iter().map(|b| format!("{b:02x}")).collect())
                .or(Some(String::new())),
            Some(order.as_str().into()),
        ]);
        if key.is_none() {
            message = "Select an exact key; no entries read.".into();
        }
    }
    if let Some(maximum) = queue.maximum_entry_length().map_err(backend)? {
        columns.push("MAX_ENTRY_LENGTH".into());
        metadata.push(Some(maximum.to_string()));
    }
    if let Some(maximum) = queue.maximum_entries().map_err(backend)? {
        columns.push("MAX_ENTRIES".into());
        metadata.push(Some(maximum.to_string()));
    }
    if let Some(maximum) = queue.maximum_bytes().map_err(backend)? {
        columns.push("MAX_BYTES".into());
        metadata.push(Some(maximum.to_string()));
    }
    Ok(crate::service::CommandOutput {
        message,
        tables: vec![
            ResultTable {
                columns,
                rows: vec![metadata],
            },
            ResultTable {
                columns: if relational {
                    ["KEYHEX", "SEQUENCE", "LENGTH", "DATA_HEX"]
                        .map(String::from)
                        .into()
                } else {
                    ["SEQUENCE", "LENGTH", "DATA_HEX"].map(String::from).into()
                },
                rows: rows
                    .into_iter()
                    .enumerate()
                    .map(|(index, (sequence, bytes))| {
                        let mut row = vec![
                            Some(sequence.to_string()),
                            Some(bytes.len().to_string()),
                            Some(bytes.iter().map(|b| format!("{b:02x}")).collect()),
                        ];
                        if relational {
                            row.insert(0, Some(keys[index].clone()));
                        }
                        row
                    })
                    .collect(),
            },
        ],
    })
}

/// Prepared under the service catalog read lock. Poll returns None only for
/// definite Empty, never for a backend/mutation/flush failure.
pub(crate) struct FifoReceive {
    path: PathBuf,
    spec: String,
    identity: String,
    maximum: usize,
    pub(crate) wait: i32,
}
impl FifoReceive {
    pub(crate) fn prepare(raw: &str) -> Result<Self> {
        let fields = command_fields("RCVDTAQ", raw)?;
        if fields.get("RCVFMT").map(String::as_str) != Some("*HEX")
            || ["KEYHEX", "KEYORDER", "PEEK"]
                .iter()
                .any(|k| fields.contains_key(*k))
        {
            return Err(invalid("Binary FIFO requires RCVFMT(*HEX), no key or peek"));
        }
        let wait = fields
            .get("WAIT")
            .map(String::as_str)
            .unwrap_or("0")
            .parse::<i32>()
            .ok()
            .filter(|n| (0..=30).contains(n))
            .ok_or_else(|| invalid("WAIT must be0..30"))?;
        let maximum = fields
            .get("MAXLEN")
            .map(String::as_str)
            .unwrap_or("64512")
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= 64512)
            .ok_or_else(|| invalid("MAXLEN must be0..64512"))?;
        let path = object_path(&fields, "DTAQ")?;
        existing(&path, "*DTAQ", None, L400Authority::Change)?;
        let identity = queue_identity(&path)?;
        if fields
            .get("OBJID")
            .is_some_and(|id| id != &identity || wait != 0)
        {
            return Err(invalid("OBJID changed or reviewed wait is not zero"));
        }
        let object = describe_object(&path).map_err(backend)?;
        let spec = format!(
            "{}/{}",
            object.library.unwrap_or_else(|| "QTEMP".into()),
            object.name
        );
        // Reject unsupported layout/backend before treating an empty queue as
        // waitable. An unavailable backend never becomes a timeout.
        let queue = DataQueue::open(&path).map_err(backend)?;
        if queue.backend != crate::storage::StorageBackend::Sled || queue.key_length().is_some() {
            return Err(invalid(
                "Binary FIFO requires a sled FIFO queue; no fallback",
            ));
        }
        Ok(Self {
            path,
            spec,
            identity,
            maximum,
            wait,
        })
    }
    pub(crate) fn poll(&self) -> Result<Option<crate::service::CommandOutput>> {
        existing(&self.path, "*DTAQ", None, L400Authority::Change)?;
        if queue_identity(&self.path)? != self.identity {
            return Err(invalid(
                "Queue identity changed while waiting; no replacement receive",
            ));
        }
        let entry = match DataQueue::open(&self.path)
            .map_err(backend)?
            .receive_fifo_bounded(self.maximum)
        {
            Ok(entry) => entry,
            Err(crate::dtaq::DtaqError::Empty) => return Ok(None),
            Err(crate::dtaq::DtaqError::Cancelled) => {
                return Err(error("CPF9898", "FIFO receive cancelled before mutation"));
            }
            Err(error) => return Err(backend(error)),
        };
        let hex: String = entry.data.iter().map(|v| format!("{v:02x}")).collect();
        Ok(Some(crate::service::CommandOutput {
            message: hex.clone(),
            tables: vec![crate::service::ResultTable {
                columns: ["DTAQ", "ID", "SEQUENCE", "LENGTH", "DATA_HEX", "MAXLEN"]
                    .map(String::from)
                    .into(),
                rows: vec![vec![
                    Some(self.spec.clone()),
                    Some(self.identity.clone()),
                    Some(entry.sequence.to_string()),
                    Some(entry.data.len().to_string()),
                    Some(hex),
                    Some(self.maximum.to_string()),
                ]],
            }],
        }))
    }
}
pub(crate) fn receive_fifo_queue(raw: &str) -> Result<crate::service::CommandOutput> {
    let request = FifoReceive::prepare(raw)?;
    if request.wait != 0 {
        return Err(invalid(
            "Binary FIFO WAIT other than0 requires the shared service",
        ));
    }
    request
        .poll()?
        .ok_or_else(|| backend(crate::dtaq::DtaqError::Empty))
}

pub(crate) struct KeyedReceive {
    path: PathBuf,
    spec: String,
    identity: String,
    key: Vec<u8>,
    order: crate::dtaq::KeyOrder,
    peek: bool,
    binary: bool,
    maximum: usize,
    wait: i32,
}
impl KeyedReceive {
    pub(crate) fn prepare(raw: &str) -> Result<Self> {
        let fields = command_fields("RCVDTAQ", raw)?;
        let binary = match fields.get("RCVFMT").map(String::as_str) {
            None if !fields.contains_key("MAXLEN") => false,
            Some("*HEX") => true,
            _ => {
                return Err(invalid(
                    "MAXLEN requires RCVFMT(*HEX); no other keyed format supported",
                ));
            }
        };
        let maximum = fields
            .get("MAXLEN")
            .map(String::as_str)
            .unwrap_or("64512")
            .parse::<usize>()
            .ok()
            .filter(|n| *n <= 64512)
            .ok_or_else(|| invalid("MAXLEN must be0..64512"))?;
        let path = object_path(&fields, "DTAQ")?;
        let key = exact_key(&fields)?.ok_or_else(|| invalid("KEYHEX required"))?;
        let order = fields
            .get("KEYORDER")
            .map(String::as_str)
            .unwrap_or("EQ")
            .parse::<crate::dtaq::KeyOrder>()
            .map_err(invalid)?;
        let peek = match fields.get("PEEK").map(String::as_str).unwrap_or("*NO") {
            "*NO" => false,
            "*YES" => true,
            _ => return Err(invalid("PEEK must be *YES or *NO")),
        };
        existing(
            &path,
            "*DTAQ",
            None,
            if peek {
                L400Authority::Use
            } else {
                L400Authority::Change
            },
        )?;
        let wait = fields
            .get("WAIT")
            .map(String::as_str)
            .unwrap_or("0")
            .parse::<i32>()
            .map_err(invalid)?;
        if !(0..=30).contains(&wait) {
            return Err(invalid("WAIT must be0..30"));
        }
        let identity = queue_identity(&path)?;
        if let Some(id) = fields.get("OBJID")
            && (id != &identity || wait != 0)
        {
            return Err(invalid("OBJID changed or reviewed wait is not zero"));
        }
        let object = describe_object(&path).map_err(backend)?;
        let spec = format!(
            "{}/{}",
            object.library.unwrap_or_else(|| "QTEMP".into()),
            object.name
        );
        let queue = DataQueue::open(&path).map_err(backend)?;
        if queue.backend != crate::storage::StorageBackend::Sled
            || queue.key_length() != Some(key.len())
        {
            return Err(invalid(
                "Exact configured key length and sled keyed queue required; no fallback",
            ));
        }
        Ok(Self {
            path,
            spec,
            identity,
            key,
            order,
            peek,
            binary,
            maximum,
            wait,
        })
    }
    pub(crate) fn poll(&self) -> Result<Option<crate::service::CommandOutput>> {
        existing(
            &self.path,
            "*DTAQ",
            None,
            if self.peek {
                L400Authority::Use
            } else {
                L400Authority::Change
            },
        )?;
        if queue_identity(&self.path)? != self.identity {
            return Err(invalid(
                "Queue identity changed while waiting; no replacement receive",
            ));
        }
        let entry = match DataQueue::open(&self.path)
            .map_err(backend)?
            .receive_keyed_bounded(&self.key, self.order, self.maximum, self.peek)
        {
            Ok(entry) => entry,
            Err(crate::dtaq::DtaqError::Empty) => return Ok(None),
            Err(crate::dtaq::DtaqError::Cancelled) => {
                return Err(error("CPF9898", "Queue receive cancelled before mutation"));
            }
            Err(e) => return Err(backend(e)),
        };
        let hex = |b: &[u8]| b.iter().map(|v| format!("{v:02x}")).collect::<String>();
        let mut columns: Vec<String> = [
            "DTAQ",
            "ID",
            "KEYORDER",
            "SEARCH_KEYHEX",
            "KEYHEX",
            "SEQUENCE",
            "LENGTH",
            "DATA_HEX",
            "PEEK",
        ]
        .map(String::from)
        .into();
        let mut row = vec![
            Some(self.spec.clone()),
            Some(self.identity.clone()),
            Some(self.order.as_str().into()),
            Some(hex(&self.key)),
            Some(hex(&entry.key)),
            Some(entry.sequence.to_string()),
            Some(entry.data.len().to_string()),
            Some(hex(&entry.data)),
            Some(if self.peek { "*YES" } else { "*NO" }.into()),
        ];
        if self.binary {
            columns.push("MAXLEN".into());
            row.push(Some(self.maximum.to_string()));
        }
        Ok(Some(crate::service::CommandOutput {
            message: if self.binary {
                hex(&entry.data)
            } else {
                String::from_utf8_lossy(&entry.data).into_owned()
            },
            tables: vec![crate::service::ResultTable {
                columns,
                rows: vec![row],
            }],
        }))
    }
}
pub(crate) enum QueueReceive {
    Fifo(FifoReceive),
    Keyed(KeyedReceive),
}
impl QueueReceive {
    /// Syntax-only finite wait budget; does not resolve objects or perform effects.
    pub(crate) fn requested_wait(raw: &str) -> Result<i32> {
        command_fields("RCVDTAQ", raw)?
            .get("WAIT")
            .map(String::as_str)
            .unwrap_or("0")
            .parse::<i32>()
            .ok()
            .filter(|n| (0..=30).contains(n))
            .ok_or_else(|| invalid("WAIT must be0..30"))
    }
    pub(crate) fn prepare(raw: &str) -> Result<Self> {
        if command_fields("RCVDTAQ", raw)?.contains_key("KEYHEX") {
            KeyedReceive::prepare(raw).map(Self::Keyed)
        } else {
            FifoReceive::prepare(raw).map(Self::Fifo)
        }
    }
    pub(crate) fn wait(&self) -> i32 {
        match self {
            Self::Fifo(q) => q.wait,
            Self::Keyed(q) => q.wait,
        }
    }
    pub(crate) fn poll(&self) -> Result<Option<crate::service::CommandOutput>> {
        match self {
            Self::Fifo(q) => q.poll(),
            Self::Keyed(q) => q.poll(),
        }
    }
}
pub(crate) fn receive_keyed_queue(raw: &str) -> Result<crate::service::CommandOutput> {
    let request = KeyedReceive::prepare(raw)?;
    if request.wait != 0 {
        return Err(invalid(
            "Keyed WAIT other than0 requires the shared service",
        ));
    }
    request
        .poll()?
        .ok_or_else(|| backend(crate::dtaq::DtaqError::Empty))
}

pub fn execute(command: &str, raw: &str) -> Result<String> {
    if command == "RCVDTAQ" {
        let fields = crate::cl::parse_fields(raw).map_err(invalid)?;
        if fields.contains_key("KEYHEX") {
            return receive_keyed_queue(raw).map(|output| output.message);
        }
        if fields.contains_key("RCVFMT") || fields.contains_key("MAXLEN") {
            return receive_fifo_queue(raw).map(|output| output.message);
        }
    }
    let fields = command_fields(command, raw)?;
    let queue = matches!(command, "CRTDTAQ" | "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ");
    let key = if queue { "DTAQ" } else { "FILE" };
    let path = if matches!(command, "CRTDTAQ" | "CRTPF" | "CRTLF") {
        resolve_object_path(
            &resolve_l400_root(),
            required(&fields, key)?,
            fields.get("LIB").map(String::as_str),
        )
        .map_err(invalid)?
    } else {
        object_path(&fields, key)?
    };
    match command {
        "CRTPF" => {
            let schema = schema(&fields)?;
            let (library, name) = creation_target(&path)?;
            db::create_pf(library, name, schema.record_len as usize).map_err(backend)?;
            db::write_pf_schema(&path, &schema).map_err(backend)?;
            if let Some(text) = fields.get("TEXT") {
                crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text)
                    .map_err(backend)?;
            }
            Ok("Physical file created".into())
        }
        "CRTLF" => {
            if fields.contains_key("KEY") {
                return Err(error(
                    "CPF9898",
                    "Explicit LF key selection requires the transactional backend",
                ));
            }
            let source = crate::object::resolve_typed_object_path(
                &resolve_l400_root(),
                required(&fields, "SRCFILE")?,
                fields.get("SRCLIB").map(String::as_str),
                "*FILE",
            )
            .map_err(invalid)?;
            existing(&source, "*FILE", Some("PF"), L400Authority::Use)?;
            let (library, name) = creation_target(&path)?;
            let pf = PhysicalFile::open(&source).map_err(backend)?;
            db::create_lf(library, name, &pf).map_err(backend)?;
            if let Some(text) = fields.get("TEXT") {
                crate::storage::write_string_attr(&path, crate::object::L400_TEXT_ATTR, text)
                    .map_err(backend)?;
            }
            Ok("Logical file created".into())
        }
        "DSPPFM" | "WRTPFM" | "CLRPFM" | "ADDPFM" => {
            let authority = if command == "DSPPFM" {
                L400Authority::Use
            } else {
                L400Authority::Change
            };
            existing(&path, "*FILE", Some("PF"), authority)?;
            if command == "CLRPFM" && fields.get("CONFIRM").map(String::as_str) != Some("*YES") {
                return Err(invalid("CLRPFM requires CONFIRM(*YES)"));
            }
            let member = member(&fields)?;
            if command == "ADDPFM" {
                required(&fields, "MBR")?;
                if !db::add_pf_member_if_absent(&path, &member).map_err(backend)? {
                    return Err(invalid("Member already exists"));
                }
                return Ok("Member added".into());
            }
            if !db::list_pf_members(&path)
                .map_err(backend)?
                .contains(&member)
            {
                return Err(error("CPF9801", "Member not found"));
            }
            let pf = PhysicalFile::open_member(&path, &member).map_err(backend)?;
            match command {
                "DSPPFM" => {
                    let mut output = "KEY DATA\n".to_string();
                    for (key, data) in pf.read_all().map_err(backend)? {
                        output.push_str(&format!(
                            "{} {}\n",
                            String::from_utf8_lossy(&key),
                            String::from_utf8_lossy(&data)
                        ));
                    }
                    Ok(output)
                }
                "WRTPFM" => {
                    let key = required(&fields, "KEY")?;
                    let data = fields
                        .get("DATA")
                        .ok_or_else(|| invalid("DATA is required"))?;
                    pf.write_rcd(key.as_bytes(), data.as_bytes())
                        .map_err(backend)?;
                    Ok("Record written".into())
                }
                _ => {
                    pf.clear().map_err(backend)?;
                    Ok("Member cleared".into())
                }
            }
        }
        "CRTDTAQ" => {
            let capacity = fields
                .get("MAXENTRIES")
                .map(|v| v.parse::<usize>().map_err(invalid))
                .transpose()?;
            if capacity.is_some_and(|n| !(1..=4096).contains(&n)) {
                return Err(invalid("CRTDTAQ MAXENTRIES must be 1..4096"));
            }
            let byte_capacity = fields
                .get("MAXBYTES")
                .map(|v| v.parse::<usize>().map_err(invalid))
                .transpose()?;
            if byte_capacity.is_some_and(|n| !(1..=8388608).contains(&n))
                || (byte_capacity.is_some() && capacity.is_none())
            {
                return Err(invalid(
                    "MAXBYTES must be1..8388608 and requires explicit MAXENTRIES",
                ));
            }
            let maximum = fields
                .get("MAXLEN")
                .map(|v| v.parse::<usize>().map_err(invalid))
                .transpose()?;
            if maximum.is_some_and(|n| !(1..=64512).contains(&n)) {
                return Err(invalid("CRTDTAQ MAXLEN must be 1..64512 bytes"));
            }
            let key_length = match fields.get("SEQ").map(String::as_str).unwrap_or("*FIFO") {
                "*KEYED" => Some(
                    required(&fields, "KEYLEN")?
                        .parse::<usize>()
                        .map_err(invalid)?,
                ),
                "*FIFO" if !fields.contains_key("KEYLEN") => None,
                _ => {
                    return Err(invalid(
                        "Only *FIFO or *KEYED with KEYLEN supported; no layout conversion",
                    ));
                }
            };
            let (library, name) = creation_target(&path)?;
            match (byte_capacity, capacity, key_length, maximum) {
                (Some(bytes), Some(capacity), key, maximum) => {
                    crate::dtaq::crtdtaq_with_byte_capacity(
                        library, name, key, maximum, capacity, bytes,
                    )
                    .map_err(backend)?;
                }
                (None, Some(capacity), key, maximum) => {
                    crate::dtaq::crtdtaq_with_capacity(library, name, key, maximum, capacity)
                        .map_err(backend)?;
                }
                (None, None, key, Some(maximum)) => {
                    crate::dtaq::crtdtaq_bounded(library, name, key, maximum).map_err(backend)?;
                }
                (None, None, Some(key), None) => {
                    crate::dtaq::crtdtaq_keyed(library, name, key).map_err(backend)?;
                }
                (None, None, None, None) => {
                    crate::dtaq::crtdtaq(library, name).map_err(backend)?;
                }
                (Some(_), None, _, _) => return Err(invalid("MAXBYTES requires MAXENTRIES")),
            }
            Ok("Data queue created".into())
        }
        "SNDDTAQ" | "RCVDTAQ" | "DSPDTAQ" => {
            existing(
                &path,
                "*DTAQ",
                None,
                if command == "DSPDTAQ" || fields.get("PEEK").is_some_and(|v| v == "*YES") {
                    L400Authority::Use
                } else {
                    L400Authority::Change
                },
            )?;
            let key = exact_key(&fields)?;
            let peek = match fields.get("PEEK").map(String::as_str).unwrap_or("*NO") {
                "*NO" => false,
                "*YES" => true,
                _ => return Err(invalid("PEEK must be *YES or *NO")),
            };
            if fields.get("KEYORDER").is_some_and(|v| v != "EQ")
                || ((peek || fields.contains_key("KEYORDER")) && key.is_none())
            {
                return Err(invalid(
                    "KEYORDER and PEEK require KEYHEX; FIFO calls do not select keys",
                ));
            }
            let wait = if command == "RCVDTAQ" {
                let wait = fields
                    .get("WAIT")
                    .map(String::as_str)
                    .unwrap_or("0")
                    .parse::<i32>()
                    .map_err(|_| invalid("WAIT must be an integer"))?;
                if !(0..=30).contains(&wait) {
                    return Err(invalid(
                        "This backend supports WAIT from 0 through 30 seconds",
                    ));
                }
                if wait != 0 && crate::context::current().is_none() {
                    return Err(error(
                        "CPF9898",
                        "WAIT other than 0 requires the shared queue service",
                    ));
                }
                wait
            } else {
                0
            };
            if let Some(expected) = fields.get("OBJID") {
                if expected != &queue_identity(&path)? {
                    return Err(backend("Queue identity changed; review before an effect"));
                }
                if wait != 0 {
                    return Err(invalid("Reviewed OBJID receive supports WAIT(0) only"));
                }
            }
            let payload = (command == "SNDDTAQ")
                .then(|| queue_payload(&fields))
                .transpose()?;
            let queue = DataQueue::open(&path).map_err(backend)?;
            match command {
                "SNDDTAQ" => {
                    let data = payload
                        .as_deref()
                        .ok_or_else(|| invalid("Missing payload"))?;
                    if let Some(k) = key.as_deref() {
                        queue.send_keyed(k, data).map_err(backend)?;
                    } else {
                        queue.snddtaq(data).map_err(backend)?;
                    }
                    Ok("Message sent".into())
                }
                "RCVDTAQ" => {
                    let data = if let Some(k) = key.as_deref() {
                        queue.receive_keyed_eq(k, wait, peek).map_err(backend)?
                    } else {
                        queue.rcvdtaq(wait).map_err(backend)?
                    };
                    Ok(String::from_utf8_lossy(&data).into_owned())
                }
                _ => {
                    let mut output = "SEQUENCE MESSAGE\n".to_string();
                    for (sequence, message) in queue_rows(&queue, key.as_deref(), 1024, 128 * 1024)?
                    {
                        output.push_str(&format!(
                            "{sequence} {}\n",
                            String::from_utf8_lossy(&message)
                        ));
                    }
                    Ok(output)
                }
            }
        }
        _ => Err(invalid("Unknown data command")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, crate::context::ExecutionContext) {
        let root = tempfile::tempdir().unwrap();
        let context = crate::context::ExecutionContext {
            identity: L400Identity {
                profile: "OWNER".into(),
                uid: 1001,
                owner: "1001".into(),
                groups: vec![],
                group_ids: vec![],
            },
            root: root.path().into(),
            qtemp: root.path().join(".jobs/test/QTEMP"),
            current_library: "QGPL".into(),
            library_list: vec!["QGPL".into()],
        };
        crate::context::with_context(&context, || {
            crate::object::create_library(root.path(), "QGPL").unwrap();
            execute("CRTDTAQ", "DTAQ(QGPL/Q)").unwrap();
        });
        (root, context)
    }

    #[test]
    fn keyed_binary_plan_bounds_before_effect_and_preserves_legacy_receipt() {
        let (_root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/BND) SEQ(*KEYED) KEYLEN(2)").unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/BND) KEYHEX(00ff) DATAHEX(00ff80)").unwrap();
            for suffix in [
                "MAXLEN(2)",
                "RCVFMT(*TEXT)",
                "RCVFMT(*HEX) MAXLEN(-1)",
                "RCVFMT(*HEX) MAXLEN(64513)",
                "RCVFMT(*HEX) WAIT(31)",
            ] {
                assert!(
                    KeyedReceive::prepare(&format!("DTAQ(QGPL/BND) KEYHEX(00ff) {suffix}"))
                        .is_err()
                );
            }
            let too_small =
                KeyedReceive::prepare("DTAQ(QGPL/BND) KEYHEX(00ff) RCVFMT(*HEX) MAXLEN(2) WAIT(2)")
                    .unwrap();
            assert_eq!(too_small.poll().err().unwrap().code, "CPF0001");
            let peek = receive_keyed_queue(
                "DTAQ(QGPL/BND) KEYHEX(00ff) RCVFMT(*HEX) MAXLEN(3) PEEK(*YES)",
            )
            .unwrap();
            assert_eq!(peek.message, "00ff80");
            assert_eq!(peek.tables[0].columns.len(), 10);
            assert_eq!(peek.tables[0].rows[0][9].as_deref(), Some("3"));
            let legacy = receive_keyed_queue("DTAQ(QGPL/BND) KEYHEX(00ff) PEEK(*YES)").unwrap();
            assert_eq!(legacy.tables[0].columns.len(), 9);
            assert_eq!(legacy.tables[0].rows[0][7].as_deref(), Some("00ff80"));
            assert_eq!(legacy.message, String::from_utf8_lossy(&[0, 255, 128]));
            let output =
                receive_keyed_queue("DTAQ(QGPL/BND) KEYHEX(00ff) RCVFMT(*HEX) MAXLEN(3)").unwrap();
            assert_eq!(output.message, "00ff80");
            assert!(too_small.poll().unwrap().is_none());
            assert!(receive_keyed_queue("DTAQ(QGPL/BND) KEYHEX(00ff) WAIT(1)").is_err());
        });
    }
    #[test]
    fn keyed_prepared_wait_reauthorizes_and_never_adopts_replacement_identity() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/BND) SEQ(*KEYED) KEYLEN(2)").unwrap();
            let plan = KeyedReceive::prepare(
                "DTAQ(QGPL/BND) KEYHEX(0100) KEYORDER(GE) RCVFMT(*HEX) MAXLEN(3) WAIT(2)",
            )
            .unwrap();
            assert!(plan.poll().unwrap().is_none());
            execute("SNDDTAQ", "DTAQ(QGPL/BND) KEYHEX(0101) DATAHEX(00ff80)").unwrap();
            let path = root.path().join("QGPL/BND");
            let id = xattr::get(&path, crate::object::L400_ID_ATTR)
                .unwrap()
                .unwrap();
            xattr::set(&path, crate::object::L400_ID_ATTR, b"synthetic-replacement").unwrap();
            assert!(plan.poll().is_err());
            xattr::set(&path, crate::object::L400_ID_ATTR, &id).unwrap();
            xattr::set(&path, crate::object::L400_OWNER_ATTR, b"OTHER").unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[(context.identity.profile.clone(), L400Authority::Use)].into(),
            )
            .unwrap();
            assert_eq!(plan.poll().err().unwrap().code, "CPF2204");
            crate::auth::set_object_authorities(
                &path,
                &[(context.identity.profile.clone(), L400Authority::Change)].into(),
            )
            .unwrap();
            let output = plan.poll().unwrap().unwrap();
            assert_eq!(output.tables[0].rows[0][4].as_deref(), Some("0101"));
            assert_eq!(output.tables[0].rows[0][7].as_deref(), Some("00ff80"));
            assert!(plan.poll().unwrap().is_none());
        });
    }
    #[test]
    fn binary_wait_plan_revalidates_rights_and_identity_and_only_empty_is_pending() {
        let (root, context) = fixture();
        let path = root.path().join("QGPL/Q");
        crate::context::with_context(&context, || {
            crate::auth::set_object_authorities(
                &path,
                &[
                    ("*PUBLIC".into(), L400Authority::Exclude),
                    ("READER".into(), L400Authority::Change),
                ]
                .into(),
            )
            .unwrap();
        });
        let mut reader = context.clone();
        reader.identity.profile = "READER".into();
        reader.identity.uid = 2002;
        reader.identity.owner = "2002".into();
        let plan = crate::context::with_context(&reader, || {
            FifoReceive::prepare("DTAQ(QGPL/Q) RCVFMT(*HEX) MAXLEN(1) WAIT(2)").unwrap()
        });
        crate::context::with_context(&reader, || assert!(plan.poll().unwrap().is_none()));
        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        crate::context::with_context(&reader, || {
            crate::cancellation::scope(cancelled, || {
                assert_eq!(plan.poll().err().unwrap().code, "CPF9898")
            })
        });
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        crate::context::with_context(&context, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) DATAHEX(00ff)").unwrap()
        });
        crate::context::with_context(&reader, || {
            assert_eq!(plan.poll().err().unwrap().code, "CPF2204")
        });
        crate::auth::set_object_authorities(
            &path,
            &[
                ("*PUBLIC".into(), L400Authority::Exclude),
                ("READER".into(), L400Authority::Change),
            ]
            .into(),
        )
        .unwrap();
        // Oversized head is an error, never None (otherwise wait would silently retry it).
        crate::context::with_context(&reader, || assert!(plan.poll().is_err()));
        xattr::set(&path, crate::object::L400_ID_ATTR, b"replacement").unwrap();
        crate::context::with_context(&reader, || {
            assert_eq!(plan.poll().err().unwrap().code, "CPF0006")
        });
        crate::context::with_context(&context, || {
            assert_eq!(
                DataQueue::open(&path).unwrap().rcvdtaq(0).unwrap(),
                [0, 255]
            )
        });
    }

    #[test]
    fn fifo_binary_receipt_distinguishes_empty_and_preserves_oversized_head() {
        let (_root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) DATAHEX('')").unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/Q) DATAHEX(00fF80)").unwrap();
            let first = receive_fifo_queue("DTAQ(QGPL/Q) RCVFMT(*HEX) MAXLEN(0)").unwrap();
            assert_eq!(first.message, "");
            assert_eq!(first.tables[0].rows[0][3], Some("0".into()));
            for spec in [
                "RCVFMT(*HEX) MAXLEN(2)",
                "RCVFMT(*HEX) MAXLEN(64513)",
                "RCVFMT(*TEXT)",
                "MAXLEN(3)",
                "RCVFMT(*HEX) WAIT(31)",
                "RCVFMT(*HEX) KEYHEX(01)",
                "RCVFMT(*HEX) KEYORDER(EQ)",
                "RCVFMT(*HEX) PEEK(*NO)",
                "RCVFMT(*HEX) OBJID(wrong)",
                "RCVFMT(*HEX) MAXLEN(-1)",
            ] {
                assert!(
                    execute("RCVDTAQ", &format!("DTAQ(QGPL/Q) {spec}")).is_err(),
                    "{spec}"
                );
            }
            let result = receive_fifo_queue("DTAQ(QGPL/Q) RCVFMT(*HEX) MAXLEN(3)").unwrap();
            assert_eq!(result.message, "00ff80");
            assert_eq!(
                result.tables[0].rows[0][3..],
                [Some("3".into()), Some("00ff80".into()), Some("3".into())]
            );
            assert!(receive_fifo_queue("DTAQ(QGPL/Q) RCVFMT(*HEX)").is_err());
            execute("CRTDTAQ", "DTAQ(QGPL/KEYED) SEQ(*KEYED) KEYLEN(1)").unwrap();
            assert!(execute("SNDDTAQ", "DTAQ(QGPL/KEYED) KEYHEX(01) DATAHEX('')").is_err());
            execute("SNDDTAQ", "DTAQ(QGPL/KEYED) KEYHEX(01) DATAHEX(ff)").unwrap();
            assert!(receive_fifo_queue("DTAQ(QGPL/KEYED) RCVFMT(*HEX)").is_err());
            assert_eq!(
                receive_keyed_queue("DTAQ(QGPL/KEYED) KEYHEX(01)")
                    .unwrap()
                    .tables[0]
                    .rows[0][7],
                Some("ff".into())
            );
        });
    }

    #[test]
    fn binary_send_preserves_all_bytes_for_keyed_and_fifo_without_layout_changes() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/BINARY) SEQ(*KEYED) KEYLEN(1)").unwrap();
            let bytes: Vec<u8> = (0..=255).collect();
            let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
            execute(
                "SNDDTAQ",
                &format!("DTAQ(QGPL/BINARY) KEYHEX(01) DATAHEX({hex})"),
            )
            .unwrap();
            let received = receive_keyed_queue("DTAQ(QGPL/BINARY) KEYHEX(01) PEEK(*YES)").unwrap();
            assert_eq!(received.tables[0].rows[0][7], Some(hex.to_lowercase()));
            assert_eq!(received.tables[0].rows[0][6], Some("256".into()));
            execute("SNDDTAQ", &format!("DTAQ(QGPL/Q) DATAHEX({hex})")).unwrap();
            let queue = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
            assert_eq!(queue.read_all().unwrap()[0].1, bytes);
            assert_eq!(queue.rcvdtaq(0).unwrap(), bytes);
            assert_eq!(
                crate::storage::read_u32_attr(
                    &root.path().join("QGPL/Q"),
                    crate::storage::L400_DATA_FORMAT_VERSION_ATTR
                )
                .unwrap(),
                Some(crate::storage::L400_DATA_FORMAT_VERSION)
            );
        });
    }

    #[test]
    fn binary_send_invalid_or_ambiguous_fields_never_enqueue() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) MSG(kept)").unwrap();
            let queue = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
            let before = queue.read_all().unwrap();
            for value in [
                "DATAHEX(0)",
                "DATAHEX(0g)",
                "DATAHEX(0x00)",
                "DATAHEX(' 00')",
                "DATAHEX('00 ')",
                "MSG(text) DATAHEX(00)",
                "",
            ] {
                assert!(
                    execute("SNDDTAQ", &format!("DTAQ(QGPL/Q) {value}")).is_err(),
                    "{value}"
                );
                assert_eq!(queue.read_all().unwrap(), before);
            }
            assert!(
                execute(
                    "SNDDTAQ",
                    &format!("DTAQ(QGPL/Q) DATAHEX({})", "00".repeat(64513))
                )
                .is_err()
            );
            assert_eq!(queue.read_all().unwrap(), before);
        });
    }

    #[test]
    fn binary_send_maximum_and_legacy_text_reopen_without_conversion() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/BINARY) SEQ(*KEYED) KEYLEN(1)").unwrap();
            let hex = "a5".repeat(64512);
            execute(
                "SNDDTAQ",
                &format!("DTAQ(QGPL/BINARY) KEYHEX(01) DATAHEX({hex})"),
            )
            .unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/BINARY) KEYHEX(01) MSG('✓ legacy')").unwrap();
            let queue = DataQueue::open(&root.path().join("QGPL/BINARY")).unwrap();
            assert_eq!(
                queue.receive_keyed_eq(&[1], 0, false).unwrap(),
                vec![0xa5; 64512]
            );
            assert_eq!(
                queue.receive_keyed_eq(&[1], 0, false).unwrap(),
                "✓ legacy".as_bytes()
            );
            assert!(queue.receive_keyed_eq(&[1], 0, false).is_err());
        });
    }
    #[test]
    fn structured_display_preserves_binary_identity_and_non_consuming_empty_queue() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            let empty = display_queue("OBJ(QGPL/Q)").unwrap();
            assert_eq!(empty.tables[0].rows[0][2].as_deref(), Some("0"));
            assert!(empty.tables[1].rows.is_empty());
            let queue = DataQueue::open(&root.path().join("QGPL/Q")).unwrap();
            queue.snddtaq(b"\x00\x0a\xff").unwrap();
            let output = display_queue("DTAQ(QGPL/Q)").unwrap();
            assert_eq!(output.tables[1].rows[0][2].as_deref(), Some("000aff"));
            assert_eq!(output.tables[1].rows[0][1].as_deref(), Some("3"));
            assert_eq!(output.tables[0].rows[0][1], empty.tables[0].rows[0][1]);
            assert_eq!(queue.read_all().unwrap().len(), 1);
            assert!(display_queue("DTAQ(QGPL/Q) OBJ(QGPL/Q)").is_err());
            assert!(display_queue("DTAQ(QGPL/Q) MSG(fake)").is_err());
        });
    }
    #[test]
    fn reviewed_effects_reject_replacement_missing_id_and_wait_without_consuming() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) MSG(kept)").unwrap();
            let id = queue_identity(&root.path().join("QGPL/Q")).unwrap();
            let pin = format!("DTAQ(QGPL/Q) OBJID({})", crate::cl::quote_value(&id));
            assert!(execute("RCVDTAQ", &format!("{pin} WAIT(1)")).is_err());
            xattr::set(
                root.path().join("QGPL/Q"),
                crate::object::L400_ID_ATTR,
                b"replacement",
            )
            .unwrap();
            assert!(execute("RCVDTAQ", &format!("{pin} WAIT(0)")).is_err());
            assert!(execute("SNDDTAQ", &format!("{pin} MSG(rejected)")).is_err());
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/Q) OBJID(replacement) WAIT(0)").unwrap(),
                "kept"
            );
            xattr::remove(root.path().join("QGPL/Q"), crate::object::L400_ID_ATTR).unwrap();
            assert!(display_queue("DTAQ(QGPL/Q)").is_err());
            assert!(execute("SNDDTAQ", "DTAQ(QGPL/Q) OBJID(replacement) MSG(rejected)").is_err());
        });
    }
    #[test]
    fn use_only_reads_and_revocation_blocks_read_and_reviewed_effects() {
        let (root, owner) = fixture();
        let path = root.path().join("QGPL/Q");
        crate::context::with_context(&owner, || {
            execute("SNDDTAQ", "DTAQ(QGPL/Q) MSG(kept)").unwrap()
        });
        crate::auth::set_object_authorities(
            &path,
            &[
                ("READER".into(), L400Authority::Use),
                ("*PUBLIC".into(), L400Authority::Exclude),
            ]
            .into(),
        )
        .unwrap();
        let mut reader = owner.clone();
        reader.identity.profile = "READER".into();
        reader.identity.uid = 2002;
        reader.identity.owner = "2002".into();
        crate::context::with_context(&reader, || {
            let output = display_queue("DTAQ(QGPL/Q)").unwrap();
            let id = output.tables[0].rows[0][1].as_ref().unwrap();
            assert!(execute("SNDDTAQ", &format!("DTAQ(QGPL/Q) OBJID({id}) MSG(no)")).is_err());
            assert!(execute("RCVDTAQ", &format!("DTAQ(QGPL/Q) OBJID({id}) WAIT(0)")).is_err());
        });
        crate::auth::set_object_authorities(
            &path,
            &[("*PUBLIC".into(), L400Authority::Exclude)].into(),
        )
        .unwrap();
        crate::context::with_context(&reader, || assert!(display_queue("DTAQ(QGPL/Q)").is_err()));
        crate::context::with_context(&owner, || {
            assert_eq!(execute("RCVDTAQ", "DTAQ(QGPL/Q)").unwrap(), "kept")
        });
    }
    #[test]
    fn keyed_command_contract_rejects_bad_keys_unsupported_comparisons_and_revoked_effects() {
        let (root, context) = fixture();
        crate::context::with_context(&context, || {
            assert!(execute("CRTDTAQ", "DTAQ(QGPL/BAD) SEQ(*KEYED) KEYLEN(0)").is_err());
            assert!(!root.path().join("QGPL/BAD").exists());
            execute("CRTDTAQ", "DTAQ(QGPL/K) SEQ(*KEYED) KEYLEN(2)").unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff) MSG('✓ exact')").unwrap();
            for raw in [
                "DTAQ(QGPL/K)",
                "DTAQ(QGPL/K) KEYHEX(0)",
                "DTAQ(QGPL/K) KEYHEX(ggff)",
                "DTAQ(QGPL/K) KEYHEX(00ff) KEYORDER(BAD)",
                "DTAQ(QGPL/K) KEYHEX(00ff) PEEK(*BAD)",
            ] {
                assert!(execute("RCVDTAQ", raw).is_err());
            }
            let view = display_queue("DTAQ(QGPL/K) KEYHEX(00ff)").unwrap();
            assert_eq!(view.tables[0].rows[0][2].as_deref(), Some("1"));
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff) PEEK(*YES)").unwrap(),
                "✓ exact"
            );
            let path = root.path().join("QGPL/K");
            xattr::set(&path, crate::object::L400_OWNER_ATTR, b"SOMEOTHER").unwrap();
            crate::auth::set_object_authorities(
                &path,
                &[("OWNER".into(), L400Authority::Use)].into(),
            )
            .unwrap();
            assert!(execute("RCVDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff)").is_err());
            assert!(execute("SNDDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff) MSG(no)").is_err());
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff) PEEK(*YES)").unwrap(),
                "✓ exact"
            );
            crate::auth::set_object_authorities(
                &path,
                &[("OWNER".into(), L400Authority::Change)].into(),
            )
            .unwrap();
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff)").unwrap(),
                "✓ exact"
            );
            assert!(execute("RCVDTAQ", "DTAQ(QGPL/K) KEYHEX(00ff)").is_err());
        });
    }
    #[test]
    fn keyed_structured_attributes_and_filter_echo_do_not_consume_or_expose_other_keys() {
        let (_root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/KVIEW) SEQ(*KEYED) KEYLEN(2)").unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/KVIEW) KEYHEX(00ff) MSG(private)").unwrap();
            execute("SNDDTAQ", "DTAQ(QGPL/KVIEW) KEYHEX(01ff) MSG(other)").unwrap();
            let attributes = display_queue("DTAQ(QGPL/KVIEW)").unwrap();
            assert_eq!(
                attributes.tables[0].columns,
                ["DTAQ", "ID", "COUNT", "KEYLEN", "KEYHEX", "KEYORDER"]
            );
            assert!(attributes.tables[1].rows.is_empty());
            assert_eq!(attributes.tables[0].rows[0][4].as_deref(), Some(""));
            let filtered = display_queue("DTAQ(QGPL/KVIEW) KEYHEX(00FF)").unwrap();
            assert_eq!(filtered.tables[0].rows[0][4].as_deref(), Some("00ff"));
            assert_eq!(filtered.tables[1].rows.len(), 1);
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/KVIEW) KEYHEX(00ff)").unwrap(),
                "private"
            );
            assert_eq!(
                execute("RCVDTAQ", "DTAQ(QGPL/KVIEW) KEYHEX(01ff)").unwrap(),
                "other"
            );
        });
    }
    #[test]
    fn structured_relational_receive_returns_selected_key_and_original_search_without_consuming_peek()
     {
        let (_root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/ORDERED) SEQ(*KEYED) KEYLEN(3)").unwrap();
            for (key, data) in [
                ("474747", "1"),
                ("585858", "2"),
                ("414141", "3"),
                ("474747", "4"),
            ] {
                execute(
                    "SNDDTAQ",
                    &format!("DTAQ(QGPL/ORDERED) KEYHEX({key}) MSG({data})"),
                )
                .unwrap();
            }
            let raw = "DTAQ(QGPL/ORDERED) KEYHEX(585858) KEYORDER(LE) PEEK(*YES)";
            let first = receive_keyed_queue(raw).unwrap();
            assert_eq!(first.tables[0].rows[0][3].as_deref(), Some("585858"));
            assert_eq!(first.tables[0].rows[0][4].as_deref(), Some("414141"));
            assert_eq!(first.message, "3");
            assert_eq!(receive_keyed_queue(raw).unwrap().message, "3");
            for expected in ["3", "1", "4", "2"] {
                assert_eq!(
                    execute("RCVDTAQ", "DTAQ(QGPL/ORDERED) KEYHEX(585858) KEYORDER(LE)").unwrap(),
                    expected
                );
            }
        });
    }
    #[test]
    fn relational_display_returns_actual_keys_in_key_order_without_global_sequence_sort() {
        let (_root, context) = fixture();
        crate::context::with_context(&context, || {
            execute("CRTDTAQ", "DTAQ(QGPL/MULTI) SEQ(*KEYED) KEYLEN(3)").unwrap();
            for (k, d) in [
                ("474747", "1"),
                ("585858", "2"),
                ("414141", "3"),
                ("474747", "4"),
            ] {
                execute("SNDDTAQ", &format!("DTAQ(QGPL/MULTI) KEYHEX({k}) MSG({d})")).unwrap();
            }
            let view = display_queue("DTAQ(QGPL/MULTI) KEYHEX(585858) KEYORDER(LE)").unwrap();
            assert_eq!(
                view.tables[1].columns,
                ["KEYHEX", "SEQUENCE", "LENGTH", "DATA_HEX"]
            );
            assert_eq!(view.tables[0].rows[0][4].as_deref(), Some("585858"));
            let keys: Vec<_> = view.tables[1]
                .rows
                .iter()
                .map(|r| r[0].as_deref().unwrap())
                .collect();
            assert_eq!(keys, ["414141", "474747", "474747", "585858"]);
            for expected in ["3", "1", "4", "2"] {
                assert_eq!(
                    execute("RCVDTAQ", "DTAQ(QGPL/MULTI) KEYHEX(585858) KEYORDER(LE)").unwrap(),
                    expected
                );
            }
        });
    }
}
