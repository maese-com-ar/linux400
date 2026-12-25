# Live original publication provenance, 2026-11-12

## Scope and actual producer/consumer

This follows the read-only inspector at e20fff4. The original Service owner
creates one publication registry when binding the original catalog directory
handles. Only the real mutation Guard in CHGOBJD TEXT can issue a witness, after
canonical publication, directory synchronization and all mandatory validation.
No mandatory fallible step follows issuance. It is advisory evidence rather
than a new admission condition or completion receipt.

Each witness retains actual record, target and logical-library descriptors,
the captured record stamp/bytes, expected logical OBJID and server-owned
execution context. The registry belongs to the original owner and contains no
Lease, Guard or Arc back-reference. It cannot be reconstructed from a path,
UID, ID, hash, counter, record or historical receipt. A surviving genuine lease
can consult it only while original ownership, catalog directories, caller and
current Use authority still validate. No path or serialized label grants access.

The read-only consumer reports LiveOriginalPublicationObserved per entry only
when the currently observed canonical record matches that live witness, target,
library and context. All other entries remain NotAttested. Temporaries,
pre-publication errors, missing/corrupt/unsupported/substituted records and
records lacking live witnesses never acquire provenance from their shape or
matching samples. Original catalog identity remains NotRecorded: the v1 file
format still lacks complete durable original logical identity. The aggregate
Inspection.provenance remains NotAttested; the per-entry observation is not a
global provenance verdict. Delivery stays NotRecorded, decision RetainOnly,
snapshot NonAtomic. No disposition, repair, replay or effect is authorized.

## Lifetime and bounded, advisory retention

The ring holds at most64 witnesses: at most192 retained descriptors and
64,000,000 payload bytes, plus small server-owned context/identity metadata.
Each payload is checked <=1,000,000 bytes before copying. Original catalog state
drops before the original root lock. Descriptor retention prevents inode reuse
from turning a replacement into the original resource. Eviction only closes
local descriptors/releases memory; it does not unlink a file. Process restart,
eviction, busy/poisoned registry or witness allocation/descriptor errors lose
evidence and leave NotAttested. A poisoned registry is not reset. Evidence
cannot block the producer's existing success path. The inspector never repairs
or reloads the registry from serialized records.

Current samples do not establish continuous integrity, authority/IO atomicity,
effects outside the producer, delivery to the caller, power-loss durability or
whole-Session closure. A registry stamp mismatch is a sample failure, not a
claim that all intervening modifications were observed. Owner revocation still
blocks inspection and new effects while allowing ordinary local teardown.

## Validation

Final Rust: bafcc3b6908880777c26cf46566626d5af394407.
19 new tests cover real pending/audit issuance, errors before issuance,
identical record replacement, same-inode rewrite/restore, copied actor/plan,
logical OBJID/library/context changes, cancel/owner loss and live Use revocation,
unwind, transfer to a real thread, bounded eviction, busy/poisoned registry,
absence of an original-lock Arc cycle, late replacement, and deterministic
cancellation immediately before the final publication check. The45 reader
cases include these19 plus26 affected inspector regressions. Overall301 distinct
tests passed on this exact Rust:19 new and282 affected regressions. All21 final
commands returned0, including production lib check, strict Clippy -D warnings,
changed-source format and diff check. All owned children were waited and their
process groups were absent; successful qualification took138.32 seconds, with
the failed compile separately preserved at84.33 seconds. Minimum free disk was
31,198,130,176B, peak observed cgroup memory2,575,413,248B, target489,172,992B.

One initial compile on bd477d6 failed with internal re-export visibility errors;
no test ran on that attempt. It is preserved. Independent review also found a
P2: a mandatory check followed issuance and could fail after insertion. d438372
moved the boundary, and bafcc3b added the deterministic cancellation case.
Static independent review of that exact final Rust gave scoped LGTM with no
P1/P2 remaining. Its review executed no tests. Final test/check results are
recorded separately; tests written are not counted as tests executed.

Real locked/offline Cargo, Rust1.99.1, default library features, Sled fixtures,
jobs1, dev/test debug0, incremental0.267 cached crate archives match lock
checksums; pins and lock are unchanged. No external compiler/DB/worker/service
or retained root is exercised. No workspace/all-targets/staticlib/release/TUI/
daemon/nativeBDB/SQL/remoteCI acceptance is claimed. Tests operate only on new
own fixtures, oneUID, with recorded process-group closure.

## Remaining gates and preservation

Durable original issuance/catalog identity, explicit disposition preconditions,
producer/consumer effect evidence and caller delivery require separate contracts
and qualification. Existing/historical records without evidence stay retained;
no migration, adoption, repair or replay is inferred. Raw Db/Tree escapes, other
mutators/readers, durable quarantine, IO atomicity and complete Session/backend
closure remain open. Ended, destructive retirement and normal wire acceptance
remain closed. Explicit pre-existing destructive command paths are outside this
execution; RetainOnly is the restriction of this phase, not a rewritten global
command policy.

All changes remain local. No GitHub/PR/Space/Notion mutation, push, merge, tag,
release or deploy. The external LF backup remains unchanged. Source and command
receipts, including the failed build and corrected review, are preserved in a
new locally recoverable bundle/log packet, verified from an independent object
database with the published LF base. This is not an external backup. Only own
regenerable outputs are cleaned after recoverability and process closure.
Historical uncertain4bb1f7e and its unique materials remain untouched.
