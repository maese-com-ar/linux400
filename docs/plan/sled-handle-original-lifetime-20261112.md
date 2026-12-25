# Escaping sled handles: original lifetime and observable destruction — 2026-11-12

## Concrete original-plan gap closed

The cache held a genuine Lease, but public storage::open_sled_db returned raw
sled::Db. Its Db clones, open_tree results and iterators could outlive Session and
cache eviction without retaining Original, and could still perform IO after
Original closed. PF/LF/DTAQ already had their own ResourceLease; that did not
cover these escaping lower-level values. The initial15 real tests reproduced13
failures and2 passes. This increment closes that actual D03/D05/F05 lifetime
slice, not another diagnostic declaration. G05/A05 and complete Session/global
closure remain unaccepted. RetainOnly remains a restriction of this phase.

## Actual production ownership and admission

Cache, SledDb, SledTree and SledIter share one opaque Arc<Backend>. Backend owns
the actual sled::Db, captured directory descriptor/path, shared permanent identity
latch and genuine Lease last. Tree/iterator raw values drop before their Backend
Arc; its raw Db/directory drop before the Lease. Clone copies ownership, never
constructs or revives authority. No Deref, AsRef/raw conversion, public callback,
transaction/subscriber/future escapes the facade. The exposed finite methods are
those needed by real PF/LF/DTAQ/metadata consumers, now migrated to these types.

Every operation and each iterator next/next_back verifies captured Original,
current cancellation/foreign runtime scope, canonical containment and descriptor
identity. A matching final inode alone does not permit an ancestor redirected
outside the root. Observed identity/path failure permanently rejects all derived
handles, including after restoration. Per-job cancellation and foreign callers
do not poison a legitimate Original. The capability may be carried to another
thread; absence of an ambient scope does not discard the owned capability.
Standalone values remain standalone and cannot enter a runtime Original scope.
Higher-level object/UID/*USE/Change authorization remains required separately;
the generic storage capability does not substitute for it.

Known exact cache keys are validated under the existing cache Mutex BEFORE
fallible storage_path/canonicalize resolution. Original must match before the
backend is observed, so foreign/no-scope requests cannot revoke it. Present but
rejected is Err, never absence followed by a new sled::open. Alias lookup then
uses the same validator. No health/root lock ordering or callback-under-lock
policy is changed. Operations validate the captured owner without consulting the
cache, preserving the existing cache→DTAQ-health ordering during local teardown.
An unrecognized unresolved alias or post-eviction cache miss does not identify a
surviving Backend for global revocation; each handle independently guards its
captured canonical path. No new registry or path-derived authority is invented.

Post-operation validation can reject after a real effect. The error explicitly
states completed operation/final validation failure, without rollback or replay.
A deterministic actual insert closes Service during sled's Into<IVec> conversion;
postcheck rejects, and offline inspection proves the partial value remains.
These checks are cooperative observations, not atomic revocation/IO exclusion.
Private exactly-owned cache flush/drop remains usable for local teardown after
Original closure; public flush needs admission. No cleanup/retirement is activated.

## Public Rust API migration

This is a deliberate source API change: open_sled_db now returns SledDb rather
than sled::Db; open_tree returns SledTree, iter/scan_prefix return SledIter.
len/is_empty/tree_names now return Result, so revocation cannot masquerade as
zero, false, an empty list or EOF. A non-exhausted iterator emits one Err on
rejected access then fuses in both directions; an already fused iterator stays
fused while retaining its owner until Drop. External callers using raw type annotations or unexposed sled APIs
must migrate; source/ABI compatibility for those callers is not claimed. No
wire, on-disk record/schema, lockfile or dependency pin format is changed.

See the [migration guide and statically reviewed examples](../architecture/storage-sled-api-migration-20261112.md) for the inspected consumer map and explicit downstream limits.

## Real fixture evidence and preserved failures

Nineteen distinct new tests use actual Service/Session-issued authority and real
sled values in fresh owned fixtures. They cover:

- Db clone, Tree clone and even exhausted/empty Iter retaining the actual root
  flock beyond Session/Service/cache destruction; owned teardown remains possible.
- Actual sled file-lock rejection while a handle survives, then successful
  backend reopen after its final destruction, bounded to2s for the observation.
  This observes fixture backend closure, not global background-IO quiescence.
- Closed/cancelled/foreign Original rejection, thread transfer, failed constructor,
  ordinary unwind and a retained worker released/joined through own channels.
- Iteration after a first real row, both directions, error rather than false EOF,
  and fused rejection; fallible length/inventory methods reject explicitly.
- Final directory replacement, escaped ancestor with identical final inode and
  missing path; sticky original observation through cache and metadata entrypoints.
  The two matrix tests contain6 own-observer variants and12 foreign/no-scope
  variants; these scenarios are not counted as additional distinct test functions.
- Revocation during actual insert with its partial effect preserved and no retry.

Independent review identified two P2 source gaps: ancestor containment and early
cache-resolution exits bypassing the shared latch. Each was reproduced as an
actual failing test, then corrected. Final static LGTM covers exact
**dfa7e132dc351ad04eef6ce10e9140b040eabaab**, against a4bfb439935d073b9b3ada96761d665eb4f3312b,
with no open P1/P2. The reviewer ran no tests; this is not global PR approval.

Five previous revoked-handle oracles now reject through the facade too. Their
original data/inventory checks are preserved as offline inspection of the same
fresh fixture ONLY AFTER all original handles/cache/leases are destroyed and
root-lock release is observed. No retained real root or historical runtime is
adopted. The first regression run exposed an oracle error: sled tree_names has
no promised order across reopen. dfa7e13 changes only three test comparisons to
exact sets, retaining all expected names; it does not change production. The
21-pass/1-fail regression log remains preserved, as do all original red logs.

## Exact final qualification

Rust **dfa7e132dc351ad04eef6ce10e9140b040eabaab**: **461 distinct tests PASS**,
19 new/442 affected regressions, no overlap or recount of intermediate passes.
52 final-source commands returned0: locked/offline default-feature l400 --lib
tests, production check, strict Clippy, all12 changed Rust-file format and diff
check. No all-targets/workspace/release/staticlib/daemon/native-BDB/remote-CI claim.
Real installed Rust1.99.1, sled, jobs1/debug0/incremental0. Cargo.lock unchanged:
58754eff6d001604eead3a65e17b2039e84a713f22d65811f48629dfd6134275.
The19 new tests need no external compiler/SQL; two pre-existing metadata/batch
regressions compile their own tiny cc utility, not a reviewed native Runtime.

Final runners124.458971708 accumulated seconds. All measured attempts, including
original failures and intermediate candidates:690.154642241s; not a continuous
window and no historical account reuse. Minimum sampled free31,037,431,808B,
peak cgroup memory2,939,211,776B, peak own target634,712,064B. Monitoring used real
available resources, jobs1, soft8GiB disk/14GiB memory reserves and per-command
watchdog/own-group closure; no strict quota asserted. All104 recorded own command
groups absent and children waited before cleanup. Commands/argv, source, individual
test names, receipts and original failure logs are retained in the local package.

## Remaining concrete references and boundaries

| Consumer/reference | Current evidence and remaining gate |
| --- | --- |
| PF/LF/DTAQ and PF metadata obtained via open_sled_db | Product fields/helpers now own guarded Db/Tree; business guards remain. Finite returned facade and cloned iterators qualified here. |
| storage::Backend.db / private cache flush | Raw backend remains encapsulated behind the shared owner. Eviction is removal of one owner reference, not proof of complete closure, IO quiescence or global inventory. |
| dtaq::backup::logical | Explicit sled::Config raw staging inspector, separate offline lifetime. Not migrated/qualified as a runtime Original consumer by this gate. |
| postgres::Database::{from_config_file,admin,open_job} and Job.database/client | Actual SQL owners still lack this Original binding; requires a separate real isolated SQL/resource-close gate. No fake client or noSQL substitute proves it. |
| BerkeleyDb/native runtime | Existing higher-level leases are retained; no new native/BDB execution or close acceptance. |
| Trusted external code calling sled::open directly | Outside this finite facade. This is not a sandbox or prohibition on third-party sled access. |

No durable-authentic provenance, continuous integrity, atomic IO, SQL release or
panic=abort containment is inferred. Dev/release abort strategy remains unchanged.
RetainOnly/NotRecorded/NotAttested continue. Ended, destructive retirement, normal
wire, effective disposition, controlled cleanup, repair and replay remain closed.
Next substantive decision is the actual PostgreSQL Database→Job original-lifetime
and close-error gate, with its real isolated SQL scope agreed before effects;
offline RawConfig inspection remains a separately delimited consumer.

## Preservation and publication

Source/evidence, all failed attempts and final commands are independently
recovered locally before removing only this attempt's own inactive regenerable
outputs. The same-filesystem package is not an external backup. Published
23a4b3d1532f3537db352bf169257e350097e339, previous valid packages, external LF
backup and the uncertain historical4bb1f7e materials remain intact. No original
execution was repeated or reclassified. All new commits stay local; no push,
PR/Space/Notion mutation, permission/protection change, merge/tag/release/deploy.
