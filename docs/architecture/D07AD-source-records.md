# D07AD — Source record dates and ordinal sequences

Original F07 and D07 source-members leave sequence/date records open. This batch,
from95c57fd8, adds persistent record-date observations and ordinal sequence queries.
Source content remains plain UTF8. IBM binary layout/interoperability is not a
requirement; editable decimal sequences and SEU date columns remain partial.

## Storage and compatibility

New ADDPFM members carry `user.l400.source.records`. Its canonical binary L4SRC1
format contains an8byte magic/version,32byte content SHA256, u32LE logical-row
count, then pairs of u32LE run length and u32LE YYYYMMDD (zero means unknown).
The cap is16KiB. Runs are nonempty, adjacent dates differ, and their sum exactly
matches `content.split('\n')`, including the editor's trailing empty logical row.
Gregorian dates are UTC, years1970–9999. Invalid versions, dates, counts, bounds,
noncanonical runs and content hashes fail read/write/list/copy/compilation without
repair. Private own-UID16KiB xattr roundtrip was verified before implementation;
other filesystems may reject publication with their own attribute limits.

An absent attribute means legacy unknown. READ, compilation, listing, description
changes and legacy WRITE do not adopt it or assign dates. Copying a legacy member
to a new member explicitly initializes tracked unknown dates; its original is
unchanged. No in-place automatic migration or historical date recovery is claimed.
Removing the attribute externally is indistinguishable from legacy absence and
reports unknown; this metadata is not a signature or forensic attestation.

The existing64KiB UTF8/NUL/regular-single-link/nofollow bounds remain. Content,
type, text and record metadata are read from the opened generation. Encoded record
metadata participates in the source revision, including changes that leave content
and mtime unchanged. Legacy revisions retain their existing calculation. Compiler
input SHA covers plain source content, not the record-date attribute.

## Dates and sequence policy

Sequences are1-based ordinals tied to line order. Insert/remove/move renumbers the
observation; they are not stable IDs or user-editable IBM decimal fields. Empty
content has one unknown logical row, matching the existing editor representation.

A tracked WRITE uses the service's current UTC day for newly unmatched content.
Exact unchanged prefix/suffix rows retain dates. Unique unchanged middle content
can retain its date across a move. Repeated unmatched content has ambiguous history
and stays unknown. No-op saves retain the exact canonical date bytes. This is a
conservative content observation, not authorship or proof of when an imported
record was last edited. Neither member mtime nor copy time invents history.

CHGPFM/CHGMBRD preserve record data. CPYMBR/CPYSRCF REPLACE transfer source dates
while preserving existing type/text selection rules. ADD retains prefix/source
origins, merges the implicit trailing-empty boundary, and handles the existing
newline separator rule. Adding empty content leaves record observations unchanged.
Copy from legacy produces unknown dates for that origin. Deletion removes content
and metadata together. Generic object copies retain xattrs with content.

Every encoded update is checked before staging. If dates require more than16KiB
of canonical runs, the operation fails with the previous generation intact; it
never silently drops dates or truncates content. This finite fragmentation limit
is part of the current format and remains a production limitation.

## Query and publication

L400SRC READ/WRITE and ADDPFM keep the existing first CONTENT/REVISION/SRCTYPE/TEXT
table and append two tables. The summary declares RECORD_FORMAT, TRACKING,
RECORD_COUNT, SEQUENCE_POLICY and DATE_ZONE. Date spans expose FROM_SEQUENCE,
TO_SEQUENCE and nullable CHANGE_DATE as ISO dates. All runs are returned, with
no silent row truncation; the maximum format plus64KiB content fits the existing
1MiB response frame. A synthetic maximum-control-byte source plus2042runs and
256control-byte text returned all data in877793bytes through the real service.
Existing C structured-result APIs and CLI render these tables
without new commands, parameters, metadata79 schema, C ABI, policy or dependencies.
The existing SEU/PDM client still consumes its original first table.

The service stages plain content plus all attributes on the same new inode and
fsyncs it before the existing namespace journal publication. The old generation
remains until publication is durably checkpointed. The source-replacement recovery
fixture now binds valid old/new record attributes and verifies content plus dates
at every interrupted move/remove boundary and repeated recovery. These deterministic
own-process tests are not a hardware power-loss or general F06 recovery gate.

## Verification and open scope

PASS1151Rust tests (six new record tests and extended journal recovery),90Python,
fmt/build/Clippy/terminal,49new native checks; references37/options30/line48/
columns33/diagnostics41/source-compilation86 regressions. Native tests cover exact
UTC and unknown dates, unique moves/repeated ambiguity, description/copy/replace/
append/legacy migration, metadata-only stale revision, genuine content tampering,
invalid schema/hash/date/count/size, pre-staging run budget,64KiB/65537rows,
authority revocation, service restart and removal. Synthetic history/mtime/owner
mutations are explicitly private fixtures. Actual tracked C/CL/cached glibc COBOL
compile/CALL and C result ABI pass; private libcob RPATH is not installed-rootfs
qualification. The references race fixture now initializes source via authenticated
WRITE and expects bound-record hash rejection for its synthetic raw-byte mutation.

Initial Clippy failure requested stable `as_chunks`; it was corrected without
suppressing the lint. Its log is preserved. No final gate is accepted from that
failed run. RC44.57s, current20artifact hashes/recovered compressed backup and the fresh
fullbase+delta restore are recorded in source-records-20261020 evidence.

95c57fd8 and all75earlier archives/71checkpoints,101older physical binary copies,
19previous reference-artifact recovered copies and18original frozen target outputs
stay preserved. Build uses the same isolated/tmp cache, with256MiB workspace and
512MiB/tmp reserves. No accepted old restore or35second job was replayed.

[D07AE](D07AE-seu-record-view.md) adds read-only SEU consultation. Date/sequence
field editing in SEU, stable/editable sequences,
in-place migration, full symbolic/transitive references/debugger and the remaining
original F05–F13 work stay partial. This does not complete F07/G07 or add deferred
v2 scope. Protected ARM64 CPYOBJ/RestrictSUIDSGID, root0/foreignUID/full/BPF/LSM/
ZFS/cgroups, current PostgreSQL, complete ISO authentication+C+jobs+PG+installation+
persistence+reboot, Oracle and optional LLVM remain NOT_EXECUTED. No GitHub/API/
quota/fetch/push/PR/CI/auth retry after the prior401, no credential/identity/access/
host/security/install/container/Andrex change, merge/main promotion/tag/release/
deploy or Oracle dispatch. Current external quotas remain unknown; PR17's prior
description PATCH is unattempted/pending and integration remains develop.
