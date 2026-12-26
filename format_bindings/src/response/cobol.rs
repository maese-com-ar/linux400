use super::ResponseBinding;
use crate::{BindingError, CobolSources, validate_cobol_prefix};
use std::fmt::Write;
impl ResponseBinding {
    /// Free-format COPY parts. CHECK calls the same SDK validator as C;
    /// GET-MAIN/GET-ROW return an existing L400TXT1 record in VALUE.
    pub fn cobol_bindings(&self, prefix: &str) -> Result<CobolSources, BindingError> {
        validate_cobol_prefix(prefix)?;
        let record = format!(
            "*> L4DRSP1 caller-owned response; LENGTH is the actual received size.\n01 {prefix}-RECORD PIC X({}).\n",
            self.max_bytes
        );
        let value_bytes = self
            .main
            .record_len()
            .max(self.row.as_ref().map_or(0, |r| r.record_len()));
        let mut storage = format!(
            "78 {prefix}-RESPONSE-BYTES VALUE {}.\n78 {prefix}-NONE-SELECTED VALUE 65535.\n",
            self.max_bytes
        );
        for name in [
            "STATUS",
            "LENGTH",
            "KEY",
            "KIND",
            "INDICATOR",
            "HAS-DATA",
            "ROW-COUNT",
            "SELECTED",
            "INDEX",
            "ID-LENGTH",
            "VALUE-LENGTH",
            "OFFSET",
        ] {
            writeln!(storage, "01 {prefix}-{name} BINARY-LONG UNSIGNED VALUE 0.").unwrap();
        }
        writeln!(
            storage,
            "01 {prefix}-ID PIC X(10).\n01 {prefix}-VALUE PIC X({value_bytes})."
        )
        .unwrap();
        for (name, n) in [
            ("SOURCE-LENGTH", self.source.len()),
            ("FORMAT-LENGTH", self.format.len()),
            (
                "ROW-LENGTH",
                self.row_format.as_ref().map_or(0, String::len),
            ),
            ("MAX-ROWS", self.max_rows),
        ] {
            writeln!(
                storage,
                "01 {prefix}-{name} BINARY-LONG UNSIGNED VALUE {n}."
            )
            .unwrap();
        }
        for (name, text) in [
            ("SOURCE", self.source.as_str()),
            ("FORMAT", self.format.as_str()),
            ("ROW-FORMAT", self.row_format.as_deref().unwrap_or("\0")),
        ] {
            writeln!(storage, "01 {prefix}-{name}.").unwrap();
            for part in text.as_bytes().chunks(32) {
                write!(storage, "   05 FILLER PIC X({}) VALUE X\"", part.len()).unwrap();
                for b in part {
                    write!(storage, "{b:02X}").unwrap();
                }
                storage.push_str("\".\n");
            }
        }
        let row = if let Some(row) = &self.row {
            format!(
                r#"    IF $P-STATUS = 0
        IF $P-HAS-DATA NOT = 1 OR $P-INDEX >= $P-ROW-COUNT
            MOVE 5 TO $P-STATUS
        ELSE
            COMPUTE $P-OFFSET = 29 + {main} + $P-INDEX * {stride} END-COMPUTE
            COMPUTE $P-ID-LENGTH =
                FUNCTION ORD($P-RECORD($P-OFFSET:1)) - 1
                END-COMPUTE
            ADD 1 TO $P-OFFSET END-ADD
            MOVE SPACES TO $P-ID
            MOVE $P-RECORD($P-OFFSET:$P-ID-LENGTH)
                TO $P-ID(1:$P-ID-LENGTH)
            ADD 10 TO $P-OFFSET END-ADD
            MOVE $P-RECORD($P-OFFSET:{bytes}) TO $P-VALUE
            MOVE {bytes} TO $P-VALUE-LENGTH
        END-IF
    END-IF.
"#,
                main = self.main.record_len(),
                stride = 11 + row.record_len(),
                bytes = row.record_len()
            )
        } else {
            "    MOVE 1 TO $P-STATUS.\n".into()
        };
        let procedures = TEMPLATE
            .replace("$MAIN", &self.main.record_len().to_string())
            .replace("$ROW", &row)
            .replace("$P", prefix);
        Ok(CobolSources {
            record,
            storage,
            procedures,
        })
    }
}
const TEMPLATE: &str = r#"*> Compile the caller with static C calls; no native pointer struct layout.
$P-CHECK.
    MOVE 1 TO $P-STATUS
    IF $P-LENGTH <= $P-RESPONSE-BYTES
    CALL STATIC "l400_dspf_response_v1_validate" USING
        BY REFERENCE $P-SOURCE $P-SOURCE-LENGTH
        $P-FORMAT $P-FORMAT-LENGTH
        $P-ROW-FORMAT $P-ROW-LENGTH
        $P-MAX-ROWS $P-RECORD $P-LENGTH
        RETURNING $P-STATUS
    END-CALL
    END-IF
    IF $P-STATUS = 0
        COMPUTE $P-KEY = FUNCTION ORD($P-RECORD(9:1)) - 1
            END-COMPUTE
        COMPUTE $P-KIND = FUNCTION ORD($P-RECORD(10:1)) - 1
            END-COMPUTE
        COMPUTE $P-INDICATOR = FUNCTION ORD($P-RECORD(11:1)) - 1
            END-COMPUTE
        COMPUTE $P-HAS-DATA = FUNCTION ORD($P-RECORD(12:1)) - 1
            END-COMPUTE
        COMPUTE $P-ROW-COUNT = FUNCTION ORD($P-RECORD(13:1)) - 1
            + 256 * (FUNCTION ORD($P-RECORD(14:1)) - 1)
            END-COMPUTE
        COMPUTE $P-SELECTED = FUNCTION ORD($P-RECORD(15:1)) - 1
            + 256 * (FUNCTION ORD($P-RECORD(16:1)) - 1)
            END-COMPUTE
    END-IF.
$P-GET-MAIN.
    PERFORM $P-CHECK
    IF $P-STATUS = 0
        IF $P-HAS-DATA NOT = 1
            MOVE 5 TO $P-STATUS
        ELSE
            MOVE $P-RECORD(29:$MAIN) TO $P-VALUE
            MOVE $MAIN TO $P-VALUE-LENGTH
        END-IF
    END-IF.
$P-GET-ROW.
    PERFORM $P-CHECK
$ROW
"#;
