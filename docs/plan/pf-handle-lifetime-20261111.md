# Original lifetime on escaping PF handles 20261111

This bounded increment starts at0f5efa42349d4be8d8467b116218286c0bab45ef.
The independent read-only review of the previous cache delta573f7a89 returned
LGTM within its stated cache-only contract; its65 tests are historical evidence,
not qualification of this new PF code. No formal PR approval was emitted.

Only PhysicalFile is extended here. create_pf, open and open_member reserve an
original issued capability from the current runtime scope before backend work.
A bound handle retains a descriptor of its original backend resource and its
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

Twenty deterministic tests passed on641e2cbbfe254e8acaf17a794b57f4a68c120e05: real constructors and members,
cache eviction with surviving PF/Arc references, owner closure, surviving live
Service, all public record operations refused on revocation, cancellation,
foreign public path/scope, changed original directory, constructor error,
thread transfer with bounded channels, unwind, root substitution and actual LF
index maintenance after Session destruction. They use new private fixtures and
real Service-issued authority; no SQL, native compiler, real runtime worker or
previous retained root is executed. Constructor error covers pre-backend failure,
not a synthetic powerloss or every post-open failure. Revocation during an
already admitted individual IO is not newly certified.

The completed local gate is these20 cases and65 affected regressions plus locked
production lib check/Clippy and changed-source format. Exact source SHA, commands,
profiling and own-group closure are recorded in the new receipts. Previous
accounts, the uncertain4bb1f7e execution and the prior verified backup chain stay
untouched. Retain a new external delta before qualification; remove only new
regenerable outputs after closure and exact external preservation.

Publication stays pending an applicable grant to fast-forward the existing WIP
branch wip/cloud-f05-writers-2026-10-08 in maese-com-ar/linux400 for draft PR17.
The conditional Andrex migration instruction does not authorize this Cloud push.
No branch/PR mutation, merge, release, tag or deploy is performed.

## Pre-execution independent review

Independent review of de4ef43 requested changes for four concrete P2 defects:
symlink rejection before the identity latch, directory-only descriptors breaking
native-BDB file paths, standalone handles entering a runtime scope, and LF
construction accessing a borrowed PF backend before admission. These were static
findings on unexecuted source. The corrected candidate checks/latches original
resource identity before caller-path canonicalization, validates descriptor kind
(directory for sled, regular file for BDB), rejects standalone-to-runtime use,
and scopes the whole LF constructor with PF authority before effects, including
admission of its target beneath the original root. The returned LF remains outside
this lifetime gate. New regressions cover each boundary and a known partial
PF/index failure after eviction. The regular-file case exercises only actual
File descriptors and original Service authority, not the native BDB runtime.
The revised source received independent scoped LGTM and execution results below.

## Optional backend test boundary

7609af5 passed85 distinct default-feature tests, production lib check/strict
Clippy and changed-source formatting. Independent supplementary review then
found that the PF thread test would not compile with native BDB enabled: the
existing BdbHandle raw pointer makes PhysicalFile non-Send/non-Sync for that
feature. The thread-transfer case is therefore cfg(not(berkeleydb)); local shared
PF tests use Rc under that feature and Arc otherwise. No unsafe Send/Sync or
backend change was introduced. The revised test source641e2cb was requalified independently;
85PASS on7609af5 was not transferred to it. Native BDB remains unexecuted.

## Final qualified checkpoint

Qualified Rust:641e2cbbfe254e8acaf17a794b57f4a68c120e05. A later commit changes
only documentation. Independent read-only review gave scoped LGTM on this exact
candidate, closing the four initial P2 findings and the optional-test compile
finding. No formal GitHub review was emitted. There were no failing local
qualification commands in this increment; the initial de4ef43 source was revised
before execution after static findings.7609af5 and641e2cb have separate receipts.

85 distinct tests pass on641e2cb:20 PF and65 affected regressions. Repeats on the
previous source do not increase this count. Default features, installed Rust1.99.1,
real offline locked Cargo -p l400 --lib, jobs1/debug0/incremental0. All267 cached
locked archives matched checksums; no pin/lock/configuration change. Production
check, strict Clippy --lib -- -D warnings, changed-source rustfmt and diff checks
passed. This is not all-target/workspace/staticlib/release/nativeBDB/daemon/CI.

The final phase took71.379560s; two separately recorded active phases total
252.579523s, not one continuous wall window. All17 commands in the final phase
returned0 and all recorded own groups were waited and absent. Sampled peak
memory2746961920B, target609583104B and minimum free31083896832B fit the selected
8GiB disk/2GiB memory reserves. Monitoring is sampled, not a strict quota.

After closure, the private new target alone was inventoried and removed by
Cargo clean:1696 files,486477824B allocated. Free31206903808 to31674068992B,
physically467165184B recovered. SDK, dependency cache, all source/config/Git,
compact commands/test names/hashes, independent review receipts and valid external
backup chain are retained. Raw logs are removed only after exact external
preservation. No denied fd/maps inspection, permissions or old4bb1f7e execution.

Next gate is LogicalFile ownership, then DTAQ and raw Db/Tree escapes and remaining
global owners. RetainOnly remains; no global closure, Ended, namespace retirement
or normal wire acceptance. Publication requires an applicable grant for the
existing WIP branch; this checkpoint is local only, without push/PR mutation.
