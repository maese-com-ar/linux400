# Embedding factory and Bound original lifetime — 2026-11-12

## Original-plan contribution

The [direct Resource gate](direct-resource-lifetime-20261112.md) guarded Active
provisioning/entry, but Job::prepare_embedding invoked ReviewedEmbedding::open(root)
earlier using structural owner data. Its trusted factory could run without the
original scope or after owner closure; Bound did not retain that original lock.
Eleven new real Rust/noSQL red cases all failed on57332aa, reproducing those gaps.
This increment closes that D02/D03/D05 and F05/R05 lifetime slice, without another
diagnostic layer. G00 has executed evidence; **G05/A05/full closure remain open**.

## Actual production path and invariants

open now accepts the actual Session, verifies its genuine Lease and caller scope
before any factory callback, captures its authenticated Owner, and installs the
same original Lease/ExecutionContext. Root/lock substitution, cancellation or a
foreign ambient original/context rejects before callback. Neither paths, UID,
serialized identities, hashes nor Weak metadata create a Lease.

After a callback returns ScopedReviews, its optional runtime is already locally
owned before fallible postchecks. A later error attempts Runtime::close exactly
once and preserves both errors if close fails; no callback replay. Factory Err or
unwind before returning ownership cannot certify cleanup of anything not returned.
Job.failed is armed before open and cleared only after accepted Bound, so the same
Job cannot invoke the uncertain factory again. Scopes restore on error/unwind;
this does not contain abort or make arbitrary trusted callbacks preemptible.

Both admissions/current try_locks are acquired and all checks pass before the
existing share_admissions and Weak publication. No callback runs under these locks;
no fallible acceptance step follows publication. This does not redesign epoch
policy or make the Weak metadata an authenticated live authority.

Bound holds Owner plus the real original Lease as its last field. Reuse verifies
that original, authenticated Session/job and exact provider Arc. A missing/replaced
provider or another Session cannot adopt it. Native runtime/provider fields die
before the Lease. finish is local teardown, not new entry permission. retain checks
the destination Retained original/Owner before transfer, without requiring an open
Owner to dispose exactly owned resources. Its noSQL association paths are executed;
actual native-runtime transfer/close is not qualified by this gate.

## Real executed fixture

A fresh actual Service issues the Session lease. A real ReviewedEmbedding factory
returns ScopedReviews/ReviewedServices with a linked Rust Candidate. The positive
case administratively admits that actual provider, invokes its Rust state twice
through the existing Resource Job, and observes one constructor/destructor and no
SQL slot. No mock replaces Job, Bound, Lease, provider, resource or factory.

Fourteen distinct new tests cover:

- Authentic factory scope, original caller restoration and no reopen on reuse.
- Closed original, cancelled scope and foreign TLS rejected before callback.
- Factory error and ordinary unwind: restored scopes, sticky failed Job, no replay.
- Cancellation after returned reviews and namespace-bind failure: no adoption or
  new metadata publication.
- Another authenticated Session, closed owner and missing/replaced provider reject
  Bound reuse.
- Bound alone retains the OS root lock after Service/Session/cache destruction;
  destroying Bound releases it.
- Metadata-lock contention leaves shared epochs/current provider unpublished.
- Actual failed Rust disposal yields Retained; same-owner noSQL transfer is allowed
  after owner closure, while another original/job is rejected without redisposal.

## Exact qualification and review

Rust3522d4fc2b2cdaf8786121ddbfb3d8bbf2d4b6bf, base published
23a4b3d1532f3537db352bf169257e350097e339.427 distinct tests PASS:14 new/413
regressions, without overlap/recount.50 commands on that source returned0 across
new-test/check/Clippy/format/diff and affected regression groups. Reviewer performed
read-only independent static review of four files/14 cases: scoped LGTM, no P1/P2;
reviewer ran no tests and this is not a global PR review or remote-CI claim.

Actual Cargo: locked/offline, default-feature l400 --lib, installed Rust1.99.1,
sled, jobs1/debug0/incremental0. Cargo.lock unchanged:
58754eff6d001604eead3a65e17b2039e84a713f22d65811f48629dfd6134275.
Two old metadata regressions build their tiny own cc utility; no external compiler
or native runtime is needed by the fourteen new cases. No workspace/all-targets,
release/staticlib, daemon, SQL engine or native BDB acceptance.

Green plus regressions:163.620174191 accumulated runner seconds; red plus final:
257.942355979s. These are not a continuous window or historical account reuse.
Minimum observed free31,126,900,736B, peak cgroup memory2,791,510,016B, peak target
518,049,792B. Soft8GiB disk/14GiB memory reserves and own-group watchdog apply;
no strict quota asserted. All recorded processes waited/groups absent before cleanup.

## Limits and recovery

The factory is trusted host code, not a sandbox or arbitrary native-code approval.
The native runtime Some(close/error/block) branches are compiled/reviewed only,
never replaced by a successful mock. Native runtime acceptance remains separate.
Tests use ordinary panic=unwind; dev/release panic=abort are unchanged and no
abort/crash recovery or double-panic containment is claimed. Checks are cooperative
snapshots, not atomic exclusion of revocation and in-flight effects/IO.

RetainOnly/NotRecorded/NotAttested remain. No controlled cleanup, Ended, destructive
retirement, wire activation, disposition, repair, replay or historical adoption.
Escaping provider Arcs, Provisioner admin/SharedAdmissions original-epoch policy,
SQL, global/raw-handle/full-Session closure remain pending. Bound's lease is not
proof that all provider/global references are counted or closed.

Source and failures/final receipts are independently recoverable locally before
removing own regenerable inactive outputs. A same-filesystem package is not an
external backup. Published23a4b3d and previous packets/external LF remain intact;
historical uncertain4bb1f7e is untouched. New commits are local only; no push or
Space/PR metadata/merge/tag/release/deploy mutation authorized or executed.
Next separate gate: original authority at Provisioner administrative/metadata
consumers and admission-epoch reuse; not native runtime or cleanup acceptance.
