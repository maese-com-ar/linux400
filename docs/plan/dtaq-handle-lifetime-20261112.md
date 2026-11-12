# DTAQ original lifetime, bounded local increment — 2026-11-12

## Contract and actual consumers

Base d9fdffaa7a7656823bc5e29d4548a3e41da509c0. DataQueue create/open
capture the actual Service-issued dynamic storage capability, never recreate
one from pathname, UID, xattr, counter or receipt. Each bound value holds an
original backend descriptor and lease after its backend and health fields.
Arc-owned values retain that capability until the last shared value is destroyed.
Session loss alone does not close the Service owner. Owner closure or observed
root/lock/backend substitution denies further admitted operations. A canceled
call does not revoke the global owner. Teardown can still release local state.

The health registry is also a real global owner: its entry retains the original
lease from registration until successful explicit quiescent cache flush/eviction
and registry commit. Failed constructors can leave a conservative registered
entry, not an invented clean recovery. The registration mutex is released before
opening the cache. Close/backup retain cache→registry order; live or constructing
health references prevent close. No namespace removal or automatic replay added.

Bound constructors canonicalize inside the original root and reject adoption
between standalone and issued scopes or between original owners. Entry health
is never reset by implicit reopen or by dropping the last DataQueue. The public
backend/type and persisted backend snapshot must match the original. Historical
missing backend attributes stay absent, retaining the old effective-backend
fallback without silently rewriting or adopting metadata. Key length is a pure
captured-value accessor; accessors that perform IO use the operation guard.

Every FIFO/keyed poll checks lifetime again, including after waiting on the real
queue-health mutex. The descriptor checks and subsequent pathname IO are not
atomic against external changes. No lock revocation, namespace retirement, raw
Db/Tree closure, durable poison, delivery exactly-once or powerloss claim.

## Prepared qualification and review

Seventeen new service tests use real Service, Session, Sled and private temporary
roots. They cover dual owners, shared values, standalone/foreign rejection,
cancel/revoke, failed constructors before/after registration, unwind, backend and
root-lock substitution, canonical aliases and missing backend metadata. Wait
observers pause only after an actual Empty result and coordinate the next poll.
A constructor observer pauses after registration and before backend acquisition.
A lost-ACK fixture performs the actual remove and flush before returning its
synthetic error: reopen stays poisoned until explicit quiescent close.
Observers are test-only and restore their thread-local state on unwind; they do
not replace production storage, authority or the lifetime capability.

Independent review initially found two P2 issues before executing the draft:
maximum_entry_length bypassed admission; backend Option snapshot was missing.
Both were corrected, with regressions prepared. Final review and execution
results will be recorded separately for their exact source SHA. Written tests
are not PASS. No red reproduction is claimed for these static findings.

## Boundaries and next gate

RetainOnly remains the phase restriction. Ended, destructive retirement and
normal wire acceptance remain closed. Existing explicit destructive APIs are
outside execution; this increment does not erase their existence. No SQL,
external compiler, real worker, native BDB, full Session/global close or remote
CI acceptance. Historical uncertain4bb1f7e execution and its unique materials
remain untouched. Only new own fixtures and own process groups are used.

LF's three reviewed commits were separately published with explicit approval:
remote WIP/PR17 draft is d9fdffaa7a7656823bc5e29d4548a3e41da509c0. This DTAQ
increment remains local. No authorization to publish it is inferred from LF.
No PR metadata, formal approval, merge, tag, release or deployment is included.
The existing external LF backup remains unchanged; this phase has no external
backup write authorization. New source is kept in Git and a verified local
incremental bundle; a same-filesystem copy is not an external backup.

Next gate: catalogue/path mutation and raw Db/Tree escape inventory, with
original-owner admission and conservative uncertainty. No complete release from
these partial consumer checks.

## Executed qualification

Qualified Rust0959c3335ab9e316c469dd49a4f3020f007293a4:163 distinct PASS,
17 new DTAQ cases and146 affected regressions. The latter include59 DTAQ,
24 LF,20 PF,16 cache,14 Session,11 retention and2 root-lock cases. Each
name and Rust summary were checked; intentional unwind output can split the
per-test ok line, so no case is inferred merely from an exit code.

Production lib Cargo check and strict Clippy -D warnings, changed-source
rustfmt and diff check all returned0:12 commands in the successful runner.
Default features, Sled fixtures, Rust1.99.1, locked/offline Cargo, jobs1,
dev/test debug0/incremental0, new private target.267 cached crate checksums
match Cargo.lock; no pins, dependency lock or operational configuration changed.
No workspace/all-target/staticlib/release/TUI/daemon/remote CI claim.

The first candidate965ac7ac830b1a83f2a2f42f0252981a42d8faa6 failed compilation
before any test ran: missing Instant import in a new wait test. That closed
phase and its log are preserved. The correction adds the test import and uses
Rc for local shared values under optionalBDB, Arc under the default build;
product code is unchanged. Independent read-only review reconfirmed LGTM
scoped to0959, with both product P2 findings corrected and no new blockers.
BDB test-lint import warnings remain outside this default-feature gate.

Both phases and process closure are measured separately in the compact receipt;
no previous account or historical PASS was reused. Only own new groups were
waited and checked absent. Source reconstruction from the incremental bundle
was independently checked in a separate object database with full Git fsck.
This is local recoverability, not a new external backup or runtime acceptance.
