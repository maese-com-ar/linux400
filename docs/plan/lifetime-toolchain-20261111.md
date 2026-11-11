# Original lifetime owner and real Toolchain consumer 20261111

New local increment from db049f404eaec65277774901a8f816cecdbef4ea, not restoration
of November or reuse of the uncertain4bb1f7e execution. The previous21PASS and
production check/Clippy apply only to bdd91ce and remain preserved separately.

## Connected production boundary

Service::bind opens the original root descriptor, acquires the existing real
root lock and validates both before catalog admission. The same protected
initialize_retaining check still precedes socket probing/removal and managers.
Service owns one private non-Clone, non-serializable lifetime::Owner. Only that
owner issues opaque leases; no path, UID, count, inode/hash or receipt alone can
issue/import one. Configuration and runtime Toolchain are distinct types.

Service::with_toolchain loads the actual configuration using an original lease.
The real Toolchain is shared by Arc along the existing session/batch paths. Its
lease is the last field, retained through the lifetime of each Arc and borrowed
method call. Owner Drop closes admission without waiting for callbacks and
without unlinking anything; surviving consumers retain the original lock until
their own state is destroyed. A zero count is never used as retirement evidence.

Every admission checks the original descriptor/path/lock identity and current
cancellation; a foreign Session root is refused without revoking its owner's
other consumers. Observed root/lock substitution permanently closes the owner;
restoring a pathname cannot revive it. Per-job cancellation does not close the
global owner. Compiler entry, run start, pre-spawn, child polling and subsequent
listing/publication boundaries check the lease. Local child cleanup still runs
on errors before returning. Post-publication loss returns an error stating that
catalog effects may have occurred; it never turns that uncertainty into success.

## Precisely limited contract

These are admission observations, not atomicity of validation with filesystem IO,
external rename or asynchronous revocation. A phase already admitted before owner
loss may have effects; further boundaries reject, and a failed postcheck preserves
uncertainty. Compiler process execution/reaping while revocation occurs is not
accepted by the new pure tests. No callbacks are preempted and no backend close,
complete Session/global lifetime, delivered result or Ended state is inferred.
Other Session/storage/database/embedding/transport references remain uncounted.
RetainOnly remains the phase restriction; explicit destructive APIs remain in
source but are not selected. Ended, retirement, normal wire and DLTOBJ stay closed.

## Prepared qualification

Ten deterministic cases exercise actual Service::with_toolchain and Toolchain:
valid owner reaches the parser; Arc clones survive Service Drop and retain the
lock while refusing use; revoked run rejects before temporary/compiler effects;
job cancellation leaves global admission usable; foreign Session root fails;
root and lock replacement/restoration latch refusal; failed real builder retains
surviving consumer lock; serialized configuration cannot import a lease; and
thread transfer/unwind releases the final real Toolchain reference.

Synthetic configuration files only satisfy real regular-file configuration
checks. The archive marker is never linked or executed and is not a compiler
stub or proof of successful compilation. New fixtures use one UID and own short
private temporary roots; no SQL, real workers, arbitrary compilers or retained
roots. Existing test fixtures that load Toolchain now retain an actual original
owner instead of inventing/omitting its runtime authority. Native worker tests
are compiled but not selected for execution.

Run real Cargo with exact existing lock/dependencies, Rust1.99.1, jobs1, debug0,
incremental off and the previously qualified practical target cache. A new
receipt/log root records source SHA, selections, output, measured resources and
closure. Existing accounts remain closed. Fresh resources currently allow the
same8GiB disk reserve/2GiB memory headroom and1s monitoring used successfully in
the prior operation; no old512MiB/360s restriction is inherited. No hard quota is
claimed. Stop only own process groups with safe termination/wait if necessary.

The initial source checkpoint50a7c7d was preserved externally before execution.
Qualification of that exact source completed: all10 new tests plus22 affected
regressions passed (32 distinct names), as did production Cargo check --lib,
Clippy --lib with -D warnings, six-file rustfmt --check and git diff --check.
The old native worker/compiler tests and synthetic SQL host tests were compiled
but not selected. No prior tests or receipts were relabelled as these results.
The source-only historical checkpoint remains available in the same Page history.

The subsequent documentation-only commit does not change any tracked code or
lockfile relative to the qualified source. Evidence records the real test
binary digest, exact argv/profile, all32 names and11 logs, dependency lock hash,
resources and wait/group-absence results. Existing original/reference checkouts,
backups and the prior208097B external package remain unchanged.
No publication, permissions, cleanup, Notion or deployment.

## Observed resources and closed operation

Continuous measured operation: 120.502277s, from
2026-11-11T12:08:56.505852+00:00 to 2026-11-11T12:10:57.035366+00:00.
Initial free 31212535808B; minimum observed free
31082835968B; free at command closure
31212314624B. Sampled environment memory peak
2399514624B; sampled target peak
608899072B; target at closure
485728256B. These are observations, not strict quotas.
All recorded own child groups were absent after wait; no stop was required.
No earlier account was reopened, and4bb1f7e remains uncertain and separate.
