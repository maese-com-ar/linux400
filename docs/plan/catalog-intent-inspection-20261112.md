# Read-only original-scoped retained-intent inspection — 2026-11-12

Base6e65e69dcc290c786c27e5a2727a12826a998ba0. New production logic lives in
filesystem/owned_attributes/inspect.rs; it is not a cfg(test) implementation.
The actual CHGOBJD retained-evidence refusal consumes only its safe summary.
There is no new wire command, repair, replay, archive, reset or success gate.

## Scope, authority and invariants

Guard construction now separates a private Mutation role(All/Change) from
ReadOnly(Use/Use). Mutation remains unchanged across all of its checks; publish
and remove also reject a ReadOnly role. The inspector requires the genuine
original runtime lease, original Service-bound pending/audit FDs, authenticated
context, expected current OBJID, object/library descriptors and live authority.
Nothing is reconstructed from the file's actor, job, path, UID, hash or record.
A record's path is compared to the already guarded target; it is never opened.

The reader does not acquire or reset the text-producer gate, including poison.
It observes records without claiming a frozen producer or globally consistent
namespace. Security checks can latch an observed original-identity revocation;
no filesystem state, metadata, journal or permissions are changed by inspection.
Ordinary kernel read atime updates are not an application metadata mutation.

A canonical UUID.json or .l400-owned-UUID.tmp name selects exactly one ID and
four explicit locations:pending, pendingtemporary, audit, audittemporary. Audit
temporaries retain their different expected phase. Opaque/traversal names are
not normalized into IDs or opened. Missing four entries never means namespace
empty, recovery complete, original receipt absent globally or safe to proceed.

All entry opens are FD-relative, readonly, NOFOLLOW and NONBLOCK. Before reading:
regular/private/current-UID/single-link file and bounded size are required.
Streaming reads enforce1,000,000 bytes even after growth. Held and named entry
identity/size/owner/mode/link/mtime/ctime stamps are checked after reading and
again before return. A changed observation loses its parsed plan. These are
samples; identical stamps do not prove continuous integrity or atomic capture.

## Strict data and typed result

Independent read structs reject unknown and duplicate root/action/identity
fields and duplicate before/values keys. Only Operationv1, one CHGOBJD Attributes
action, phase matching the explicit location, ID matching the selected name,
matching actor/profile/job, exact known attribute keysets and valid planned
TEXT/CHANGED/optionalID are supported. No existing root is adopted. Foreign
actor/target or identity mismatch returns a nondisclosing classification.
No payload, physical path, actor name or namespace label appears in the summary.

Before and planned byte-values are compared with current attributes through the
held, authorized object FD. The typed samples are BeforeObserved,
PlannedObserved, MixedObserved, DifferentObserved or Indistinguishable(Both).
They describe coincidence, not which actor caused an effect, no-effect,
rollback, committed durability or caller acknowledgement. Companion plans are
compared excluding only next; agreement is labelled recorded-plan agreement,
not provenance, and contradictions are exposed without selecting a winner.

Every result carries RetainOnly, ProvenanceNotAttested, DeliveryNotRecorded,
CatalogIdentityNotRecorded and SnapshotNonAtomic. Operationv1 did not record an
original expected OBJID when an ID already existed; physical dev/ino equality
cannot retroactively supply that missing catalogue-origin evidence. Even a
planned ID agreeing with the caller does not mint original authority.

## Actual consumer

The mutator samples one existing pending name and invokes this inspector only
to explain its refusal. That branch returns error unconditionally: Missing,
opaque, malformed, unsafe, conflicting or unstable inspection cannot turn the
observed retention barrier into permission. Reader errors also propagate as
failure. The normal no-pending producer path and all existing writer authority
checks remain intact. No old replay helper, data writer or state reducer is
called by the inspector.

## Qualification

Rust9833737afb343edf310979349a1949eb158b34f6:282 distinct tests PASS,
26 new and256 affected regressions, no duplicate phase counts. The new cases
cover Use-only reads, actual partial before/planned/mixed states, ambiguity,
audit-only/no delivery, both temporary areas, conflicting companions, missing /
opaque names, malformed/duplicate/unknown JSON, unsupported plans, foreign
actor/target, unsafe file types/links/size, revocation/cancellation, origin loss,
record replacement/content/growth races and refusal integration. Snapshot tests
compare bytes/xattrs/identity/mode/mtime/ctime before and after reads. No repair
is hidden in a successful classification. All fixtures are new/own, one UID.

Independent read-only review gave scoped LGTM for the exact Rust source, with
no P1/P2 findings. No failed build/test occurred in this increment. All21
commands returned0, including production lib check, strictClippy -D warnings,
changed-source format and diff check. Real locked/offline default-feature Cargo,
Rust1.99.1, Sled fixtures, jobs1/dev+testdebug0/incremental0.267 cached archives
matched lock checksums; no dependencies/pins/lock changed. This is not a
workspace/alltargets/staticlib/release/TUI/daemon/nativeBDB/remoteCI gate.

One new runner kept its own time/resource/closure receipt; all children waited
and groups absent. No old account or historical PASS was reused. Code/config/
SDK/Git and valid recovery chain remain; own output is cleaned only after
complete local source/log recovery verification. Local is not external backup.

## Next gate and exclusions

A producer-to-inspector provenance contract is still needed before any explicit
disposition can rely on genuine issuance or original catalogue metadata.
Historical records without that evidence stay unproven; do not upgrade them by
shape, matching samples or actor labels. Repair/rollback/replay need separate
producer/consumer preconditions and tests, not a new outcome from this reader.

RetainOnly persists; Ended, destructive retirement and normal wire acceptance
remain closed. RawDb/Tree, other readers/mutators, general durable quarantine,
atomic IO/continuous integrity, caller delivery and global recovery stay open.
No SQL/BDB-native/workers or remoteCI acceptance. Uncertain4bb1f7e and its unique
materials are untouched. All new commits remain local; no GitHub/PR, Space,
Notion, merge, tags, release or deploy. External LF backup is unchanged.
