use crate::{BindingError, RecordBinding, Status, error};
use l400_prtf::DataType;
use std::fmt::Write;

/// Free-format COPY sources for data records, working storage and paragraphs.
/// Layout is L400TXT1 text, not a packed/zoned numeric record representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CobolSources {
    pub record: String,
    pub storage: String,
    pub procedures: String,
}

pub fn validate_cobol_prefix(prefix: &str) -> Result<(), BindingError> {
    if prefix.is_empty()
        || prefix.len() > 20
        || !prefix.as_bytes()[0].is_ascii_uppercase()
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
        || prefix.ends_with('-')
        || prefix.contains("--")
    {
        return Err(error(
            Status::InvalidArgument,
            "COBOL prefix requires 1-20 A-Z/0-9/- characters, starting with a letter; no trailing/double hyphen",
        ));
    }
    Ok(())
}

impl RecordBinding {
    /// Generate one namespace per format. Include storage in WORKING-STORAGE,
    /// record in WORKING-STORAGE or LINKAGE, procedures after the main return.
    /// INIT/GET/SET only manipulate caller-owned memory, with ASCII drafts.
    pub fn cobol_bindings(&self, prefix: &str) -> Result<CobolSources, BindingError> {
        validate_cobol_prefix(prefix)?;
        let header = 6 + self.signature().len();
        let initialized = self.initialize();
        let max_width = self
            .fields()
            .iter()
            .map(|f| f.width())
            .max()
            .unwrap_or(1)
            .max(2);
        let mut record = format!(
            "*> Generated L400TXT1 record, free format; do not add padding.\n01 {prefix}-RECORD.\n   05 {prefix}-SCHEMA PIC X({header}).\n"
        );
        let mut storage = format!(
            "*> Generated helpers: check STATUS before using LENGTH/VALUE.\n78 {prefix}-RECORD-BYTES VALUE {}.\n78 {prefix}-FIELD-COUNT VALUE {}.\n01 {prefix}-STATUS BINARY-LONG UNSIGNED VALUE 0.\n01 {prefix}-LENGTH BINARY-LONG UNSIGNED VALUE 0.\n01 {prefix}-VALUE PIC X({max_width}) VALUE LOW-VALUES.\n01 {prefix}-INDEX BINARY-LONG UNSIGNED VALUE 0.\n01 {prefix}-OCTET BINARY-LONG UNSIGNED VALUE 0.\n01 {prefix}-EXPECTED-SCHEMA.\n",
            self.record_len(),
            self.fields().len()
        );
        for bytes in initialized[..header].chunks(32) {
            write!(storage, "   05 FILLER PIC X({}) VALUE X\"", bytes.len()).expect("String write");
            for byte in bytes {
                write!(storage, "{byte:02X}").expect("String write");
            }
            storage.push_str("\".\n");
        }
        let mut procedures = format!(
            "*> Generated paragraphs; main flow must return before this COPY.\n{prefix}-CHECK.\n    MOVE 0 TO {prefix}-STATUS\n    IF {prefix}-SCHEMA NOT = {prefix}-EXPECTED-SCHEMA\n        MOVE 5 TO {prefix}-STATUS\n    END-IF.\n{prefix}-INIT.\n    MOVE LOW-VALUES TO {prefix}-RECORD\n    MOVE {prefix}-EXPECTED-SCHEMA TO {prefix}-SCHEMA\n    MOVE 0 TO {prefix}-STATUS {prefix}-LENGTH\n    MOVE LOW-VALUES TO {prefix}-VALUE.\n"
        );
        for field in self.fields() {
            // DDS excludes hyphens. Encoding '_' as '-U' is injective and also
            // keeps paragraph names ending in a letter for trailing underscores.
            let name = field.name().replace('_', "-U");
            let stem = format!("{prefix}-F-{name}");
            writeln!(
                record,
                "   05 {stem}-LEN-LE.\n      10 {stem}-LEN-LO PIC X.\n      10 {stem}-LEN-HI PIC X.\n   05 {stem}-TEXT PIC X({}).",
                field.width()
            )
            .expect("String write");
            let (tag, precision, scale) = match field.kind() {
                DataType::Character { .. } => (1, 0, 0),
                DataType::Decimal { precision, scale } => (2, *precision, *scale),
                _ => unreachable!("named fields only"),
            };
            for (label, value) in [
                ("WIDTH", field.width() as u32),
                ("OFFSET", field.offset() as u32),
                ("TYPE", tag),
                ("PRECISION", precision),
                ("SCALE", scale),
                ("USAGE", field.usage()),
            ] {
                writeln!(storage, "78 {stem}-{label} VALUE {value}.").expect("String write");
            }
            let get_char = if field.width() == 1 {
                format!("{stem}-TEXT")
            } else {
                format!("{stem}-TEXT({prefix}-INDEX:1)")
            };
            let get_copy = if field.width() == 1 {
                format!("MOVE {stem}-TEXT TO {prefix}-VALUE(1:1)")
            } else {
                format!(
                    "MOVE {stem}-TEXT(1:{prefix}-LENGTH)\n                        TO {prefix}-VALUE(1:{prefix}-LENGTH)"
                )
            };
            let set_copy = if field.width() == 1 {
                format!("MOVE {prefix}-VALUE(1:1) TO {stem}-TEXT")
            } else {
                format!(
                    "MOVE {prefix}-VALUE(1:{prefix}-LENGTH)\n                        TO {stem}-TEXT(1:{prefix}-LENGTH)"
                )
            };
            procedures.push_str(
                &GET.replace("$P", prefix)
                    .replace("$F", &stem)
                    .replace("$N", &name)
                    .replace("$GETCHAR", &get_char)
                    .replace("$GETCOPY", &get_copy),
            );
            procedures.push_str(
                &SET.replace("$P", prefix)
                    .replace("$F", &stem)
                    .replace("$N", &name)
                    .replace("$SETCOPY", &set_copy),
            );
        }
        Ok(CobolSources {
            record,
            storage,
            procedures,
        })
    }
}

const GET: &str = r#"$P-GET-$N.
    PERFORM $P-CHECK
    IF $P-STATUS = 0
        COMPUTE $P-LENGTH =
            FUNCTION ORD($F-LEN-LO) - 1 +
            256 * (FUNCTION ORD($F-LEN-HI) - 1)
        END-COMPUTE
        IF $P-LENGTH > $F-WIDTH
            MOVE 5 TO $P-STATUS
        ELSE
            PERFORM VARYING $P-INDEX FROM 1 BY 1
                UNTIL $P-INDEX > $F-WIDTH
                    OR $P-STATUS NOT = 0
                COMPUTE $P-OCTET =
                    FUNCTION ORD($GETCHAR) - 1
                END-COMPUTE
                IF $P-INDEX <= $P-LENGTH
                    IF $P-OCTET < 32 OR $P-OCTET > 126
                        MOVE 5 TO $P-STATUS
                    END-IF
                ELSE
                    IF $P-OCTET NOT = 0
                        MOVE 5 TO $P-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF $P-STATUS = 0
                MOVE LOW-VALUES TO $P-VALUE
                IF $P-LENGTH > 0
                    $GETCOPY
                END-IF
            END-IF
        END-IF
    END-IF.
"#;
const SET: &str = r#"$P-SET-$N.
    PERFORM $P-CHECK
    IF $P-STATUS = 0
        IF $P-LENGTH > $F-WIDTH
            MOVE 4 TO $P-STATUS
        ELSE
            PERFORM VARYING $P-INDEX FROM 1 BY 1
                UNTIL $P-INDEX > $P-LENGTH
                    OR $P-STATUS NOT = 0
                COMPUTE $P-OCTET =
                    FUNCTION ORD($P-VALUE($P-INDEX:1)) - 1
                END-COMPUTE
                IF $P-OCTET < 32 OR $P-OCTET > 126
                    MOVE 5 TO $P-STATUS
                END-IF
            END-PERFORM
            IF $P-STATUS = 0
                MOVE LOW-VALUES TO $F-TEXT
                IF $P-LENGTH > 0
                    $SETCOPY
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD($P-LENGTH, 256) + 1)
                    TO $F-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER($P-LENGTH / 256) + 1)
                    TO $F-LEN-HI
            END-IF
        END-IF
    END-IF.
"#;
