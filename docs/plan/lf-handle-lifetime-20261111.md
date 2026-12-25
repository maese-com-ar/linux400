# Original lifetime on escaping LogicalFile handles 20261111

Base35e974ed09ef40becc2abed489d8893096edf4f4 is now published:19 reviewed
commits fast-forwarded from987dca22 on the existing maese-com-ar/linux400 WIP,
verified by Git and PR17 metadata, still open/draft. No body mutation, formal PR
approval, merge, tag, deploy or manual CI. Workflow filters exclude WIP push and
PRdevelop; no CI PASS is inferred. New LF code is separate, qualified locally and not included in that publication.

LogicalFile has two actual resources: its LF catalog object and the PF backend
that stores its sled index (or regular-file native BDB resources). Within an original runtime scope, constructors
capture two issued reservations from the same original runtime scope. They hold
real descriptors and original leases after the storage enum, including the
borrowed-PF constructor path. Bound open requires a currently authorized PF and LF,
and rejects a foreign base path before opening its backend. Metadata does not
mint authority. No existing standalone cache entry or handle is adopted.

Bound operations scope themselves with the original capability, observe both
resource identities, original base/backend attributes and current object
permissions. Public name/base/backend fields cannot redirect the backend or
filter source. Persisted origin changes latch refusal; regular authorization
changes are checked live without granting rights from lifetime ownership.
The only initializing state is private and cannot escape a successful constructor:
seeding requires source PF Use and target-library Change, then catalog publication
must finish before a regular authorized LF is returned. Constructor errors retain
partial effects and resources rather than replaying or erasing them.

A bound alias selects the canonical, descriptor-backed LF name, so it cannot
create a different index just because the lookup has another basename. Filters
are read from the actual LF object, including when it is in a different library
from the PF. Standalone use remains outside runtime scope; a standalone handle
cannot enter an original runtime scope. This preserves the existing embedding
boundary; it does not certify raw APIs as an authenticated service.

Twenty-four new cases pass on7d3a60eaa156b22488cd00c6857aa77f5dd06b46: actual create/open, surviving handles
and shared clones after PF/Session/cache loss, original-owner revocation, cancelled
IO, public/persisted origin changes, both resource substitutions, root/lock
replacement, wrong owner/foreign source, constructor error release, standalone
admission, cross-library filters, canonical aliases, current object authorities,
unwind and default-backend thread transfer with bounded channels. Local sharing
uses Rc under native BDB and Arc otherwise; thread transfer is default-only,
matching the preexisting non-Send native pointer type. No native BDB test or
unsafe Send/Sync is introduced. Four additional direct LF regressions are selected
along with the85 previously affected cases; historical PASS is not transferred.

DTAQ is deliberately a separate next gate: health registration precedes cache
acquisition, explicit close holds the cache and the health registry, and waits
must observe revocation/cancellation without losing data or resetting poison.
It needs its own order/lifetime/error tests, not a field appended under LF scope.

RetainOnly continues. Physical identity and captured base/backend observations
are not atomic with IO, ACL/metadata changes or external namespace races. Partial
PF/index failures after eviction remain possible and are not replayed. Raw
Db/Tree, DTAQ/global owners, complete catalog-generation/durability recovery,
SQL/active native compilers/real workers/normal wire/Ended/destructive retirement
remain unqualified. No old runtime runs on a retained root, no4bb1f7e material
is adopted or rerun. Keep source/config/SDK/Git and last valid backup chain;
remove only new recoverable outputs after closure and external preservation.

## Initial independent review findings, corrected before qualification

205d8f4 received two P2 findings by read-only review: ignored derived-index delete
errors could become false PF success, and LF creation accepted a preexisting PF
backend-attribute contradiction. The revised bound constructor rejects the mismatch
before LF path/tree creation. PF index errors now propagate except benign
NotFound. Derived-index maintenance uses a private wrapper borrowing the actual
PF, its original lifetime and current PF Change; it preserves the preexisting
PF-write operation without granting public LF Use/Change or requiring LF Change
for an automatic index update. Its constructor verifies that the LF belongs to
the borrowed PF. Regular LF mutators continue checking their own public Change.

A cfg(test) one-shot observer changes the real LF base attribute after actual
maintenance admission and before deletion, while the PF owner stays valid. This
must return an error after the PF effect, preserving the stale index for explicit
inspection. Actual leases, backends and error propagation are not replaced. The
observer restores its slot on return/unwind and is absent in production. Another
case covers a PF writer with only LF Use, and another rejects a contradictory PF
backend before any LF creation. This does not claim concurrent-process recovery,
IO atomicity or automatic repair of partial effects. The revised source passed its own independent review and qualification below;
the initial draft was not run.

## Qualified local result

Qualified Rust7d3a60eaa156b22488cd00c6857aa77f5dd06b46; a subsequent checkpoint
changes documentation only. Independent read-only review gave scoped LGTM on
that exact source after closing both P2 findings. The initial205d8f4 draft was
not executed; no runtime test failure is hidden or counted as passing. The
publication35e974e has its separate cumulative review and transport readback.

113 distinct tests passed:24 new LF,85 affected regressions and4 direct LF cases.
These include actual seeded/filtered indexes, a PF writer with only LF Use,
canonical aliases without an alias-named tree, live object permissions and a
real post-admission metadata mutation that must propagate partial failure.
Fixture authority changes affect only synthetic object xattrs in new private
roots, not OS permissions, credentials or another UID. No previous PASS is
transferred or counted twice.

Real offline locked Cargo -p l400 --lib, installed Rust1.99.1, default features,
Sled fixtures, jobs1/debug0/incremental0 and a fresh target.267 cached archives
matched lock checksums; no pins/lock/config changes. Production lib check and
strict Clippy -- -D warnings, changed-source format and diff checks passed.
This is not a workspace/all-target/staticlib/release/TUI/daemon/CI/native-BDB gate.

One new runner closed in174.411943s, all22 commands returned0, every own recorded
process group was waited and absent. Sampled peak memory2612654080B, target
486649856B, minimum free31205580800B. Reserves8GiB disk and2GiB memory were
technical monitoring thresholds, not a hard quota or reused historical budget.
The original uncertain4bb1f7e execution and its accounts remain untouched.

After closure, only the new target was inventoried and removed by Cargo clean:
1696 files,486649856B allocated. Free31205539840 to31672877056B; physical recovery
467337216B. Sources/config/Git/SDK/dependency cache, valid source backup chain and
compact commands/results/hashes remain. Raw logs are removed only after exact
external preservation and recovery verification. No denied inspections retried.

The next technical gate is DTAQ, grouping constructor failure and registration,
FIFO/keyed IO, live health/poison, original-owner loss during bounded receive,
cache/health lock order and cleanup. It is not enabled by this LF result and is
not a request for an artificial per-test human approval. Raw Db/Tree and other
global owners remain pending; no complete catalog-generation recovery or atomic
IO/SQL/native compiler/worker acceptance, Ended/retirement/normal wire.

Only35e974e was published under the clarification covering the previous19
commits. This new LF delta remains local, distinct from that verified push; no
new PR metadata, review approval, tags, merge, release or deploy was performed.
