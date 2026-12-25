# R06/F05: exact decimal data areas

Decision,2026-10-18, from8fba99f6c396ac469bd181cadaf47524a976c646.
Complete another original R06/F05 data-area type, explicitly pending in D05AH.
Use cached tools and the existing authenticated catalog/filesystem journal.
This is a bounded Linux/400 subset, without IBM command/packed-decimal ABI
equivalence. The official CRTDTAARA/CHGDTAARA pages were inaccessible through
the read tool; they were not used to infer undocumented compatibility.

## Numeric contract

Metadata59 adds `TYPE(*DEC)` with mandatory `LEN(precision scale)`. Both ASCII
integers must be explicit: precision1..63, scale0..precision. This domain is
already used by PF/SQL `FieldType::Decimal`; it is a product limit, not a claim
about IBM limits. Existing CHAR/LGL creation and on-disk formats are unchanged.

VALUE omitted creates zero at the declared scale. An explicit value requires
plain ASCII decimal text, optional leading sign, at least one integer digit,
and, if a point is present, at least one fractional digit. No whitespace,
grouping, exponent, NaN/Infinity, Unicode digits or empty input. The input bound
is2000 bytes, matching the existing area input bound. Leading plus/zeros are
removed, negative zero becomes positive zero, and fractional zeros are appended
to the declared scale. Integer significant digits must fit precision-scale;
fractional input digits must not exceed scale, even if excess digits are zero.
There is no rounding, binary floating point, saturation or silent truncation.

Examples for LEN(18 2): `+0001.2` becomes `1.20`, `-0.00` becomes `0.00`, and
`9007199254740992.03` remains exact. `1.001`, `1e0` and a17-digit integer fail
before mutation. LEN(63 63) allows fractions with zero integer part, including
a66-byte signed canonical string; precision counts digits, not text bytes.

CHGDTAARA changes only the complete value. DSPDTAARA/RTVDTAARA read only the
complete value. Explicit POS or LEN selection is rejected for decimal areas,
including POS(1), rather than inventing byte/digit slicing. The stored type,
precision and scale cannot change; creating over an existing object fails.

The result keeps VALUE at column4, as exact text, without padding. For decimal
areas only, PRECISION and SCALE are appended at columns5/6. LENGTH and LEN
contain precision, POS is1; these fields describe digits rather than encoded
byte size. C/COBOL result accessor lengths report actual text bytes. Existing
CHAR/LGL results remain exactly five columns with their previous semantics.

## Storage and failure

New payload: magic `L4A3D`, u8 precision, u8 scale, big-endian u16 text length,
then canonical ASCII. Maximum payload75 bytes. Unknown type/version, invalid
precision/scale/length, noncanonical text, trailing bytes and malformed values
fail closed. A read never normalizes persisted corruption; CHGDTAARA cannot
repair it. Structural validation is not data authentication and cannot detect
all otherwise valid bit changes. Older readers reject the new format.

Private0600 creation, peer identity, PUBLIC EXCLUDE, library CHANGE/USE, object
USE/CHANGE, revocation, QTEMP and catalog locks follow D05A. Publication and
attribute changes reuse the filesystem journal; rename and confirmed deletion
reuse the existing lifecycle. No new object type or kernel allowlist change.

Each command is independent. Read/add/write is not an atomic increment and
does not prevent lost updates. Busy writes can return CPF3202 without retry.
The original job may use DSPDTAARA and RTVDTAARA during a PostgreSQL
transaction. The runtime checks authority and reads the committed xattr.
CRTDTAARA and CHGDTAARA require an idle SQL job. Another authorized job
may still publish a change through the filesystem journal. SQL ROLLBACK
does not undo that change. PF/area namespace collisions are rejected. No multi-object/SQL
atomicity, compare-and-swap, implicit migration, backup or crash qualification.

## Native programs and evidence

C/COBOL use the existing u32 result-buffer ABI; there is no new packed native
layout. CL C retrieves into an explicitly bounded local CHAR CLVAR and retains
MONMSG/error clearing/padding. Exact decimal text must not be passed through
the compiler's current floating arithmetic for precision-sensitive computation.
The COBOL probe uses GnuCOBOL COMP-3 arithmetic in one writer, adds0.01 above
2^53 and writes the exact canonical result back through the shared grammar.
General typed CL/parameter/reference ABI and LLVM remain outside this block.

Continuation2026-10-19: [D05AM](D05AM-cl-decimal-receipt.md) also permits a local
CL DEC destination with identical explicit precision/scale and whole-area
retrieval. It validates the cached receipt before exact textual assignment;
the general storage/parameter/reference ABI remains unchanged.

Tests cover every supported precision/scale boundary, signed values, negative
zero, invalid input without effect, stable CHAR/LGL, corrupt storage, rename/
delete, real C/COBOL/CL, buffer resize/cache/CPF, maximum text length, QTEMP,
USE/CHANGE/revocation with real peers, concurrent writes and runtime restart.
The targeted PostgreSQL fixture adds namespace collision and rollback boundary
checks. These do not certify installed Alpine/musl, protected ARM64, ISO/full
or F05–F13 acceptance. They do not substitute a successful same-namespace peer
test for the previously blocked cross-namespace PostgreSQL matrix.

Reproduction and final counts: saved-environment evidence
`evidence/decimal-data-areas-20261018/VALIDATION.json`. No new tools, packages,
uploads, GitHub calls, identity mappings or operational host/security changes.

```sh
cargo test -p l400 service::data_area -- --test-threads=1
python3 scripts/test/test_decimal_data_areas.py --bin-dir target/debug \
  --evidence output/validation/decimal-native.json
python3 scripts/test/test_authenticated_messages.py --bin-dir target/debug \
  --program-probes --data-area-programs --decimal-data-areas \
  --evidence output/validation/decimal-authorities.json
python3 scripts/test/test_runtime_database.py --bin-dir target/debug \
  --decimal-data-areas --evidence output/validation/decimal-postgresql.json
```
