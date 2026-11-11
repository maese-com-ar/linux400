# Original lifetime on escaping PF handles 20261111

This bounded increment starts at0f5efa42349d4be8d8467b116218286c0bab45ef.
The independent read-only review of the previous cache delta573f7a89 returned
LGTM within its stated cache-only contract; its65 tests are historical evidence,
not qualification of this new PF code. No formal PR approval was emitted.

Only PhysicalFile is extended here. create_pf, open and open_member reserve an
original issued capability from the current runtime scope before backend work.
A bound handle retains a descriptor of its original backend directory and its
original lease after the real storage enum. No path, UID, metadata or receipt
can issue that lease. Failure preserves partial state rather than replaying or
retiring it. Standalone constructors outside any runtime scope keep their existing
unbound embedding behavior; they do not adopt a bound cache entry.

Record methods validate the original owner/root/lock, scope identity and directory
identity; they retain the original scope while admitting dependent LF cache
operations. Public mutable path metadata cannot redirect the bound backend.
Observed backend substitution latches refusal; wrong caller scope/path does not
poison a valid original. Cancellation refuses new admission without revoking a
live Service. Arc clones/borrows retain the complete actual PF value until last
reference destruction. A lifetime is global Service ownership, not a fabricated
per-job admission or serialization capability.

Checks before/after phases are observations, not IO atomicity or preemption.
Mutation can precede a later error; no automatic rollback or success is inferred.
A read can fail after collecting results. ID allocation, metadata creation,
index maintenance and flush are not one transaction. Raw Db/Tree, standalone
handles, LogicalFile/DataQueue ownership and remaining managers are still outside
this increment. Cache eviction is not evidence that these references are gone.
RetainOnly, no Ended/destructive retirement/normal wire acceptance remains.

Fourteen deterministic tests are prepared, not run: real constructors and members,
cache eviction with surviving PF/Arc references, owner closure, surviving live
Service, all public record operations refused on revocation, cancellation,
foreign public path/scope, changed original directory, constructor error,
thread transfer with bounded channels, unwind, root substitution and actual LF
index maintenance after Session destruction. They use new private fixtures and
real Service-issued authority; no SQL, native compiler, real runtime worker or
previous retained root is executed. Constructor error covers pre-backend failure,
not a synthetic powerloss or every post-open failure. Revocation during an
already admitted individual IO is not newly certified.

The next local gate is these14 cases and65 affected regressions plus locked
production lib check/Clippy and changed-source format. Pin exact source SHA in
new receipts and preserve failures, profiling and own-group closure. Previous
accounts, the uncertain4bb1f7e execution and the prior verified backup chain stay
untouched. Retain a new external delta before qualification; remove only new
regenerable outputs after closure and exact external preservation.

Publication stays pending an applicable grant to fast-forward the existing WIP
branch wip/cloud-f05-writers-2026-10-08 in maese-com-ar/linux400 for draft PR17.
The conditional Andrex migration instruction does not authorize this Cloud push.
No branch/PR mutation, merge, release, tag or deploy is performed.
