# Recorded catalog origin v2 and disposition preconditions, 2026-11-12

## Product scope

This extends the real CHGOBJD TEXT producer, its retained-intent inspector and
the existing DSPAUD catalog-history consumer. It does not implement effective
disposition, repair, adoption, replay, namespace retirement or Ended. RetainOnly
remains the only decision. Existing v1 records are not rewritten or promoted.

The producer now writes version2 with a required typed origin contract1. It
persists descriptor observations for root/lock/pending/audit in that fixed order,
target and library physical identity, their effective logical IDs and explicit
ID-attribute observations, target/library types, logical library name and the
fixed limitations RetainOnly / DeliveryNotRecorded / EffectsNotAttested.
The plan still retains exact attribute preimages and planned values. The same
origin is used for intent and audit; only the operation phase changes.

The root/catalog observations come from the original Owner's held descriptors;
target/library come from the real mutation Guard. The Guard revalidates the
library ID alongside existing original lifetime, identity and authority checks.
ID state distinguishes Attribute(bytes) from Missing. FS:dev:ino is an effective
fallback when Missing, never an invented preexisting ID attribute. The producer
cross-validates origin, action, ID preimage/plan, path shape and allowed
attributes before publishing either record. A contradictory sampled snapshot
returns an error before new journal publication; this is not IO atomicity.

## Meaning and closed gates

A serialized producer label or matching dev/inode/ID describes recorded data,
not authenticated durable provenance or a surviving original capability.
Numbers can survive a restart or be reused. Nothing deserialized constructs an
Owner, Lease, handle, live witness or authority. Actual provenance still needs
the ephemeral publication witness issued by the original mutation Guard.

| Observation | What it establishes | What stays unproved |
| --- | --- | --- |
| Valid v1 | Historical plan can be sampled | Original catalog identity and genuine issuance |
| Valid v2, current recorded identity matches | Recorded fields agree with current authorized samples | Authenticated durable issuance, continuous integrity and delivery |
| Live original witness also matches | That particular publication was observed from the original producer | Delivery, external effects or global recovery |
| Metadata/plan missing, inconsistent or stale | No usable match; explicit blocker | No migration, adoption or permission |

The inspector reports recorded identity per entry as NotRecorded,
RecordedMatchesCurrentSample or RecordedMismatch. Missing-to-planned-ID
insertion is an allowed directional comparison; Attribute-to-Missing is not
hidden by an equal FS fallback. Origin differences participate in companion-plan
comparison. Whole-inspection catalog identity remains NotRecorded, provenance
NotAttested, delivery NotRecorded and snapshot NonAtomic. Those aggregate
markers are deliberately stronger limits than a per-entry sample.

Per-entry disposition evaluation always lists EffectiveDispositionDisabled,
EffectsNotAttested, CallerDeliveryNotRecorded and ContinuousIntegrityNotProven.
It additionally lists missing recorded identity, identity mismatch, missing
original publication evidence and unavailable current observation where relevant.
There is no Ready/Allow outcome or capability. Losing current Use authority,
owner, context, root/lock/catalog origin or cancellation produces an error rather
than a successful evaluation. The evaluation cannot clear the producer's pending
record refusal. No file is modified by inspection or evaluation.

## Strict format and consumers

An absent origin is accepted only for v1. An origin object is required for v2;
null, duplicate fields, missing fields, unknown contract versions/fields or
stronger policy claims are rejected. Parsing uses typed serde visitors rather
than a Value roundtrip that could erase duplicate keys. ID/physical/action
contradictions are rejected. Public objects use exactly library/object;
public *LIB objects use one name under logical QSYS. Private QTEMP uses exactly
.jobs/the-recorded-job/QTEMP/object, tied to the validated session job and names.
A prefix cannot be silently truncated into another history destination.

DSPAUD retains v1 projection and adds strict v2 projection returning labels
only, not an executable Operation or actions. It preserves identity, file/byte/
response bounds, caller authorization and no-partial-result behavior. Its heading
now says Recorded catalog changes; it does not certify completion/delivery.
Legacy replay deserialization continues rejecting v2's extra origin, and its
version gate is unchanged. No startup replay/admission policy was loosened.

This is a forward-only record-format addition. An older reader can reject v2;
rollback must not strip origin, downgrade records or run an old runtime against
retained roots. Preserve originals and use new disposable roots for qualification.
No retained real root was read for repair, adopted, migrated, replayed or removed.

## Qualification and review

Exact Rust e852a44ed95303063d947035a923f58f927b1334:327 distinct tests PASS,
19 new and308 affected regressions, with no duplicate-phase counting. The19
cover actual v2 issuance/identity, v1 compatibility without promotion,
null/missing/duplicate/unknown/future contracts, ID contradictions and fallback
transitions, forged matching records, changed runtime/library identity,
companion-origin mismatch, library-ID changes during a partial effect, replay
rejection, real DSPAUD mixed versions and rejection, three deterministic P2
regressions, and the real private QTEMP path.

All22 final commands returned0: tests, production library check, strict Clippy
-D warnings, changed-source format and diff check. Real locked/offline Cargo,
Rust1.99.1, default library features, Sled fixtures, jobs1/debug0/incremental0.
267 cached archives matched lockfile checksums; no dependency/pin/lock change.
No external DB, credentials, compiler execution, workers or multiple UID used.
This is not a workspace/all-targets/staticlib/release/TUI/daemon/nativeBDB/SQL/
remoteCI gate. No full Session or raw Db/Tree closure acceptance.

Independent static review gave scoped LGTM on the exact final Rust, no P1/P2
pending, and ran no tests. Three P2 findings were reproduced as three failures
before correction: disappearing ID into equal fallback, historical path prefix
truncation and internally contradictory origin/preimage publication. The first
attempt also exposed two test-fixture defects: duplicate-key injection still
used v1 and the history fixture lacked the compiled DSPAUD definition. Both
were corrected, with a real product bootstrap and a successful history query
before corrupting the negative fixture. A later partial run passed327 tests and
check but failed strict Clippy on enum size; Box<Origin> fixed it without an allow
attribute, followed by full qualification of the final Rust. All original
failures and outputs are preserved, not reclassified as success.

Final qualification took115.48s. All four monitored attempts together took
424.69s; this is accumulated runner time, not a continuous wall-clock window.
Each receipt records its source, commands and closure; no old account was reused.
Observed final-run peak memory2,832,576,512B, peak target602,275,840B including
transient linking, minimum free31,069,052,928B. Soft monitoring used measured
16GiB/4CPU resources,8GiB disk reserve and14GiB memory stop; no strict quota is
claimed. All recorded children waited and their groups were absent.

## Preservation and next gate

All code remains local. No push, PR/metadata, Space, Notion, merge, tag, release
or deploy. The external LF recovery packet is unchanged. Source/configuration,
exact commands, failed/red/final outputs and review are included in a new local
recovery packet; independent object-database recovery/fsck and log hashes must
pass before own inactive regenerable output cleanup. Local is not external
backup. SDK, original Git checkouts and prior unique evidence remain. Historical
uncertain4bb1f7e is untouched and not repeated.

Next: explicit, separately typed writer-validation/effect evidence and a safe
read-only disposition evaluation consuming it, while caller delivery and
external effects remain separately unproved. Authenticated durable issuance,
actual disposition/repair/replay, global recovery and raw-reference closure
remain open gates. Do not infer any of them from this v2 declaration or an audit
phase. Ended, destructive retirement and normal wire acceptance stay closed.
