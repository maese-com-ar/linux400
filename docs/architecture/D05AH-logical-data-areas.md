# R06/F05: logical data areas

Metadata59: [D05AK](D05AK-decimal-data-areas.md) now adds exact decimal areas;
the logical and legacy character contracts below remain unchanged.

Decision, 2026-10-18: extend the authenticated D05A service with a bounded
Linux/400 logical flag. `CRTDTAARA DTAARA(lib/name) TYPE(*LGL) LEN(1)` creates
false (`0`); VALUE may be exactly `0` or `1`. LEN remains explicit and must be 1.
Whitespace, empty explicit values, TRUE/FALSE, *ON/*OFF, numeric coercions,
truncation and other lengths are rejected. The existing character contract,
including its byte representation, remains unchanged.

CHGDTAARA changes the whole logical value; the existing POS/LEN extension admits
only the complete `(1,1)` range. It never pads, partially changes or converts the
type. DSPDTAARA/RTVDTAARA return TYPE=*LGL, LENGTH=1, POS=1, LEN=1 and VALUE=0/1.
The value is textual in the common result-table/C buffer ABI. Compiled CL may
retrieve it into a local *CHAR LEN(1) and compare it with '0'/'1'; this does not
introduce typed CL *LGL variables or a new native boolean ABI.

Logical payloads use `L4A2`, byte `L`, big-endian u16 length 1, then one ASCII
value byte. Unknown versions/types, wrong size/length and other value bytes fail
closed. Existing `L4A1` character payloads always remain character, including
one-character '0'/'1' areas. No automatic conversion or data migration occurs.
Readers from before this increment reject the new logical format.
Structural validation does not authenticate data or detect every valid bit flip.

Creation/change/read use the same private files, catalog locks, peer-derived
identity, library/object authorities and filesystem journal as D05A. Revocation
applies per operation. QTEMP is job-private. Restart preserves the value, and
rename/confirmed delete preserve the existing object lifecycle. No explicit
application locks, compare-and-swap, multi-command/SQL transaction or cross-host
backup guarantee is added. The *DTAARA object type and kernel allowlist do not
change. Decimal/Unicode/typed-ABI and operational acceptance remain pending.

The IBM command pages were unavailable through the read tool during this
increment. This document specifies the tested Linux/400 subset, including
explicit LEN(1), and does not certify full IBM command compatibility.

Cross-host/boot restore remains an explicit identity-design decision: namespace
observations alone do not authorize remapping UID/GID ownership or NSS profiles.
D04C continues to reject that change; no new identity policy or replay guarantee
is introduced by choosing this independent R06 increment.

Reproduce against built native artifacts with the existing cached Ubuntu fixture:

```sh
cargo test -p l400 service::data_area::tests
python3 scripts/test/test_authenticated_messages.py --bin-dir target/debug \
  --program-probes --data-area-programs --logical-data-areas \
  --evidence output/validation/logical-data-areas.json
```

The probe compiles real C/CL programs and checks authenticated peers, current
grants/revocation, invalid values and ranges, legacy CHAR, per-job QTEMP,
malformed synthetic xattrs, rename/delete and an actual runtime restart.
Fixture-only corruption/repair never targets a host or production data root.
Full regression results and remaining gates are recorded in the resume log.
