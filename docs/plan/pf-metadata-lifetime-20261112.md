# PF metadata writers and raw-reference boundary — 2026-11-12

Base14483470802306755d2d01ebdc0e8ee049c67c58. This local increment covers
write_pf_schema and add_pf_member, including the ADDPFM command consumer.
It does not close the complete raw Db/Tree or catalogue lifecycle gate.

## Actual resource and authority

An Operation captures the existing original Service-issued runtime capability
before admission, pins the actual backend descriptor and retains its resource
lease until all local backend state/descriptors/gates have been destroyed. No
capability is created from a pathname, profile, UID, hash, count or receipt.
An operation denied before effect does not claim a write occurred. Loss of owner,
cancellation, observed root/lock/resource change and current PF authority are
checked before mutation; checks repeat after waiting for the writer gate, around
each descriptor xattr write and at completion. Original lifetime does not grant
PF *CHANGE. Session-alone loss does not revoke the original Service owner.

Schema writes previously had no object-authority check. They now require a PF
and current *USE/*CHANGE, like the existing physical-file evaluator. All xattrs
are written through the held descriptor, not a newly resolved path. Members
read the existing list through that descriptor and perform their read/update
inside the same gate. Sled member tree creation uses the actual admitted Db;
no new raw Db or Tree escapes from Operation. It is flushed before metadata
publication. A later failure preserves partial tree/xattr effects and returns
an error, without automatic retry, rollback or repair.

The per-resource mutex uses descriptor(dev,ino), not a pathname authority.
Canonical aliases/hardlinks cannot create parallel gates for the same live
resource. The registry lock is released before waiting on a resource gate or
accessing backend state. Weak entries do not own resources, grant authority,
attest global close or preserve a durable poisoned epoch. It serializes these
two cooperating writers; readers, raw sled calls and external IO remain outside
that guarantee. A panic/error is not a transaction or durable quarantine marker.

ADDPFM's existence decision moved inside this same gate. The command still
rejects duplicate members; two concurrent callers cannot both claim addition.
The public add_pf_member helper remains idempotent for existing embedding callers.
No persistent format, dependency, pin, object type or operational control changed.

## Compatibility correction and tests

Initial independent review found a P2: canonicalizing the standalone backend
lookup changed its relative cache key; schema also opened sled unnecessarily.
Schema now checks existing cache ownership without opening/creating a backend.
Member creation preserves the original standalone cache lookup path. The
admission-only helper checks canonical aliases/relative keys and matching
originals; it never mints a lease or adopts a cache entry. A bound cache still
rejects absent/foreign scope. It is rechecked after the gate and per write.
Legacy embedding outside runtime scope remains supported; cache eviction or
absent historical ownership is not promoted to global lifecycle coverage.

The new cases exercise real Service/Session/PF resources, relative paths, alias
metadata writes without a second backend, an alive PF after cache eviction,
constructor rejection, actual partial xattr/member effects, unwind, shared gate
contention/cancellation, duplicate command races and a real Session ADDPFM call.
The hardlink case verifies descriptor-identity gating using ordinary files only;
it is not native BDB acceptance. All fixtures are new/own and one UID. Observers
are test-only, stage-specific and restore TLS on unwind. They do not replace the
backend, authority evaluator or issued capability. Thread coordination uses
bounded channels, not an unbounded barrier.

Two added authority cases initially retained the caller as object owner, whose
All correctly overrides an explicit Use grant. That fixture error and both
failed assertions are preserved separately; it was not a product failure or a
red reproduction of the authority fix. The corrected fixtures use OTHER as
synthetic owner, explicit caller Change initially, then Use. No host permissions,
credentials, UID or security configuration changed.

## Remaining inventory and next gate

storage::open_sled_db still publicly returns raw sled::Db. Those Db/Tree clones
are not themselves capability wrappers. The PF/LF/DTAQ storage enums retain raw
backend values privately under their outer consumer leases; that does not make
all direct raw callers safe. close_sled_under flushes/evicts the cache but is not
proof every raw clone died. The compact inventory records exact source locations.

read_pf_schema/list_pf_members, generic xattr helpers and filesystem::attributes /
move_or_delete journal routes require their own bounded lifecycle/uncertainty
work. These writers do not serialize all readers or create a durable intent /
quarantine / rollback protocol. Path checks and actual filesystem effects are
not an atomic authority transaction. Partial/error evidence stays observable,
not automatically repaired or upgraded to verified recovery.

Recommended next increment: guard one actual filesystem::attributes producer
under the original owner, with descriptor-bound identity and explicit partial
state. Then qualify its durable intent/retention separately on new fixtures.
Raw typed-wrapper migration remains an explicit API/consumer gate, not a claim
that cache counters or this mutex prove complete storage closure.

RetainOnly stays the phase restriction. Ended, namespace retirement and normal
wire acceptance remain closed. Existing explicit destructive APIs were not
executed by this increment. No SQL/worker/native-compiler/BDB-native/full-global
lifecycle/powerloss/daemon/remote-CI acceptance. Historical uncertain4bb1f7e and
its materials are untouched. New code and evidence remain local; no GitHub/PR/
Notion/Space mutations, merge, tags, release or deploy. The external LF backup
is preserved unchanged; local recovery is not external preservation.

## Final measured qualification

Rust73a1716458b48c9e035905ebf97332e8a034b9bb:216 distinct PASS,23 new
(22 real-service metadata cases and1 descriptor-identity hardlink case),193
regressions. Counts:metadata22,identity1,db16,data_commands14,DTAQ lifetime17,
DTAQ59,LF24,PF20,cache16,Session14,retention11,root-lock2. Names and Rust test
summaries were reconciled; no overlapping phases are summed as distinct cases.
Real offline/locked default-feature library Cargo, Sled fixtures, Rust1.99.1,
jobs1,debug0,incremental0.267 cached registry archives match lock checksums;
no dependency/pin/lock change. Production lib check, strictClippy -D warnings,
changed-source format and diff check returned0. Final runner16commands0.

Review:LGTM static scoped to the exact final Rust SHA, no pending P1/P2 within
this increment. Initial211PASS candidate retained a statically found relative-key
compatibility bug and was not final. Corrected43a had214PASS; two later authority
fixtures failed because caller retained ownerAll, not because runtime bypassed
authority. Their actual failure log and correction are retained. Final216PASS
source uses OTHER owner and explicit grants. No historical PASS was transferred.

Four separate runners preserve their own times/commands and closure records;
all own groups were waited and absent. The compact final receipt retains exact
resource observations and the qualified binary identity after generated output
cleanup. These measurements do not reuse or reset previous historical accounts.
Source/configuration, Git, SDK, valid backup chain and compact evidence remain.
No new external preservation is claimed; the previous external LF packet is
unchanged. Final local bundle recovery and log decoding are verified separately.
