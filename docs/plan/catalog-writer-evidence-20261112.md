# Writer validation and attribute observations, 2026-11-12

## Real producer boundary

The original CHGOBJD TEXT producer now writes version3 with a required
writer_observation declaration. The origin contract from v2 remains unchanged.
This is a record format addition, not a wire protocol or execution admission.
RetainOnly remains the only disposition; caller delivery remains NotRecorded.

An initial intent explicitly records neither writer validation nor effects.
After its real attribute writes, writer::validate verifies the exact initial
plan/payload and target against the original mutation Guard and named intent,
synchronizes the held object descriptor, rereads each planned attribute and
performs the real Guard/intent checks again. Only then can it return Checked.
This token is not deserializable or Clone. It borrows the actual Guard, original
intent descriptor and immutable initial payload, retaining their original
lifetime and authority. A read-only Guard cannot construct it.

The audit encoder requires that token, rebuilds the exact initial payload for
the same operation/origin/plan and validates its binding before encoding. It
cannot reuse a token for another plan. The publisher retains its existing real
checks and actual publication witness. No recorded field substitutes for them.
The token is ordinary local state; losing it never creates authority from disk.

## Separate meanings

| Evidence | Precise meaning | Does not establish |
| --- | --- | --- |
| RecordedChecksBeforeAuditPublication | The writer declares its checks observed at the validation boundary before audit publication | Successful final publication, caller delivery or durable authenticity |
| RecordedPlannedValuesReadBackAfterSync | Each planned attribute was read as planned after sync, at its own read point | Atomic snapshot, continuous integrity, external effects or data-content integrity |
| LiveOriginalPublicationObserved | The separate live original witness matches this publication | Caller delivery or a reusable permission |

The readbacks are sequential. Values may change after their read or before
publication. A later check/publication can fail while a retained temporary or
canonical file still contains declarations of earlier observations. Those
observations are not converted into success. A forged record can declare the
same observations, but cannot mint Checked, an Owner/Lease or live provenance.
No authenticated durable provenance is claimed. Origin's effects stay
NotAttested; readback is limited to this attribute plan, not external effects.

The typed inspector exposes writer_validation and writer_effects independently
from the current attribute sample, recorded identity and live provenance. It
only reports declarations from a validated stable record. Changed/corrupt
records lose usable declarations. The summary exposes enum labels, not values
or physical paths. EffectiveDispositionDisabled, EffectsNotAttested,
CallerDeliveryNotRecorded and ContinuousIntegrityNotProven remain unconditional
blockers. Missing writer declarations add separate blockers; their presence
never creates Ready, an effect permission or a disposition capability.

## Versioning and compatibility

V3/next0 requires both declarations NotRecorded; v3/next1 requires precisely
the two declared observations and DeliveryNotRecorded. Partial pairs, missing,
null, duplicate, unknown/future or stronger claims are rejected. V1/v2 require
absence of the new field and remain without writer evidence. No phase, matching
current sample or audit location upgrades historical evidence.

Companion comparison validates declarations before normalizing their phase;
only phase-specific declarations are normalized. Version, origin and the
complete remaining plan still participate, so origin/plan conflicts survive.
DSPAUD keeps readonly label projection for v1/v2/v3, with no executable actions
returned and no partial result on malformed input. The legacy replay reader
still rejects new fields/versions. Do not downgrade/rewrite v3 or start old
runtime on retained roots. No historical root was adopted, repaired or replayed.

## Qualification

Exact Rust8850401ea13a0beec4d87b91a70e2ca0e2a69178:343 distinct tests PASS,
16 new and327 affected regressions, no repeated-phase count. New cases cover
intent without declarations, actual post-readback audit, audit-only/no delivery,
errors after sync/during readback/before token, changed values, cancellation,
authority revocation, owner loss, intent substitution, audit temporary without
issuance, forged declarations without provenance, historical v2 without inferred
evidence, strict invalid/partial declarations, late record replacement and real
mixed-version DSPAUD/no partial success on stronger claims.

Independent static review gave scoped LGTM on the exact Rust, no P1/P2 pending;
the reviewer executed no tests. All22 qualification commands returned0: tests,
production library check, strict Clippy -D warnings, changed-source format and
diff check. No failed build/test occurred in this increment. Exact locked/offline
real Cargo, Rust1.99.1/default library features/Sled fixtures, jobs1/debug0/
incremental0;267 cached archives match lock checksums, no pin/lock change.
Fixtures are new/own, one UID. No external DB, credentials, compiler execution,
workers, real retained roots or historical uncertain execution were involved.

Qualification took191.36s; all owned children were waited and recorded groups
absent. Observed peak memory2,754,007,040B, target490,389,504B, minimum free
31,193,743,360B. Soft monitoring with measured16GiB/4CPU resources and8GiB disk
reserve/14GiB memory stop is not a hard quota. No previous account reused.
This does not qualify workspace/all-targets/staticlib/release/TUI/daemon,
nativeBDB/SQL/remoteCI, raw Db/Tree closure or full Session/global recovery.

## Preservation and next gate

Only local source/evidence changes. No push, PR/metadata, Space, Notion, merge,
tag, release or deploy. External LF backup stays unchanged; historical uncertain
4bb1f7e remains untouched and is not repeated. Local source, exact commands,
outputs and review are preserved in a new packet with independent-object-database
recovery/fsck and log verification before cleaning own inactive regenerable
outputs. This is local recovery, not an external backup. Source/configuration,
SDK, original Git bases and prior unique evidence remain intact.

Next: a conservative lifecycle assessment consuming available writer evidence
and genuinely observed resource-close/child-reap facts, with missing or uncertain
closure explicit. Such assessment must stay RetainOnly until its real consumers
and recovery cases qualify. Effective disposition, repair/replay, caller delivery,
authenticated durable issuance, global recovery and raw-reference closure remain
open. Ended, destructive retirement and normal wire acceptance remain closed.
