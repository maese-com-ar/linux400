# Session and writer snapshot lifetime qualification 20261111

This is a new local increment from8f2d33bc8b0798f9b803c8f2f32258db7e047b57.
Qualified Rust source:979762e0858a56fe7381cb2ba9977267e5a15033. A subsequent
commit changes only this documentation. Old accounts and the uncertain4bb1f7e
execution remain untouched; historical PASS is never attributed to new code.

## Production connection

Session::create_with_lifetime is the single production constructor and requires
an original, non-importable lease. Interactive connection Managers, batch worker
services and cursor reconstruction all supply the same live authority. Cursor
metadata/NSS context does not issue authority: review receives the calling
Session lease, and materialization receives the actual tick lease. Typecheck
also verifies this third path outside cfg(test).

The constructor checks owner/root/lock/cancellation before creating a namespace
and at subsequent boundaries. Partial effects remain retained on error. Session
keeps its lease as the final field, after resources; local Drop teardown does
not require a still-live owner and does not delete namespace/cache. The guard
is never promoted to evidence of backend or complete global closure.

writer_snapshot checks admission before cloning its actual stream and after
construction, retains the same lease and closes only its own duplicate. It stays
non-owning with directory_identity=None: a lifetime lease cannot grant namespace
disposal identity. Nested snapshots retain every ancestor stop flag, so a later
parent stop is visible. The central dispatcher checks lifetime before producers
such as interactive history, as well as before command execution.

Service::run obtains its run lease before creating workers; loop errors still
reach the existing cleanup path rather than escaping via a new question-mark
operator. This is source/typecheck evidence, not acceptance of real worker
termination, bounded joins, native processes or SQL. No such execution is selected.

The old three-argument Session::create is now cfg(test) only. Compatibility
fixtures acquire actual OS root-lock Owners and retain them with their leases;
Weak references share the same original fixture owner. No optional/mock lease
exists in production Session. New contract cases use actual Service-issued
leases and bypass this adapter; legacy fixtures do not prove Service Drop.
The fixture Toolchain loader receives a genuine Session lease, not serialized
configuration authority. All three production constructors use the strict path.

## Executed gate

On979762e,47 distinct tests passed:14 Session cases,1 revoked cursor scan case,
and32 affected regressions (Toolchain lifetime/configuration, original startup,
root lock, retention, catalog contention and storage). Repeats do not add to
this count. All runs reported zero failed/ignored and matched actual names.

The new cases cover physical lock retention, surviving/nested snapshots without
shutdown, owner closure before constructor/dispatch, foreign root, cancellation,
root/lock replacement and restoration, constructor IO error, late parent stop,
unwind, thread transfer and real interactive history bytes unchanged on refusal.
The cursor case rejects before even an empty scan; no batch worker is launched.

Real Cargo --offline --locked -p l400 --lib, default features, Rust1.99.1,
jobs1, debug0 and incremental off reused only the known qualified target cache.
Production Cargo check and Clippy --lib -- -D warnings passed, as did rustfmt
on all changed Rust files and git diff --check. Lock/pins/configuration are
unchanged. This is not an all-target/full-workspace/staticlib/daemon/CI gate.

## Preserved failures

- e4a67ac: compilation found7 remaining batch fixture tick signatures; no tests.
-9d5bd256:12PASS/1FAIL reproduced late parent-stop loss before the fix.
-760385b:46PASS, but production check found the cursor Session constructor.
- ed97f7a: compilation found7 nested cursor fixture arguments; no tests.
-979762e:47PASS plus all selected production checks and formatting.

Failure receipts and exact outputs remain in the versioned external source
package. Local raw outputs were removed only after exact external readback;
compact commands, SHA, test names, binary hash and limits remain locally.
The final qualified phase closed in142.648258s. The sum of active phase timings
was413.512445s, including failed attempts; it is not a claim of one continuous
window. Every own recorded child group was waited and absent at close. Guards
used measured resources with8GiB disk reserve/2GiB memory headroom, jobs1 and
safe own-process shutdown. Observations are not strict quotas. No old512MiB/360s
limit or old account was reused.

## Retention boundaries

Admission validation is not atomic with IO, external namespace changes or
revocation during an already-admitted phase. No success is inferred after an
uncertain effect. SQL, active compiler cancellation, real spool/batch workers,
remaining global owners, backend close and all raw references remain outside
acceptance. RetainOnly remains the phase restriction; Ended, destructive
retirement, normal wire and explicit DLTOBJ execution are not enabled.

Next gate: remaining storage/global handles and their borrowed references,
without treating Session Drop or a local lease release as complete closure.

## Cleanup

The private known target was inventoried by identity, owner, generated entry
layout and rebuild recipe. All original/new builder groups had closed, permitted
process metadata showed no live compiler/test process, and the parent is private
to the task UID. No denied fd/maps inspection or permission change was used.
Cargo clean --offline --locked --target-dir removed only that generated target;
source, configuration, SDK, basal target, receipts and last valid backups are
excluded.25 new raw logs were removed only after their bytes/hashes matched the
externally preserved package. Logs remain reconstructible from package.phases.

Cargo reported1696 removed artifacts. Free disk before cleanup was
31210524672B and after was31677022208B, recovering
466497536B physically.25 logs contained39207B.
The target no longer exists; future checks legitimately rebuild it from exact
source/dependencies. The latest binary hash is preserved, not its executable.

Code/configuration were externally backed before each candidate execution. The
prior208097B and78990B packages remain unchanged in the same recovery Page. The
new cumulative delta/bundle preserves each new source commit; final preservation
must be read back and recovered before reporting external backup success.
No push, PR, tag, deploy, Notion update or historical-runtime restoration.
