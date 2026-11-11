# Session and writer snapshot original lifetime 20261111

This increment starts from8f2d33bc8b0798f9b803c8f2f32258db7e047b57. The prior
32PASS and Toolchain qualification are historical, not results of this source.
No old account or uncertain4bb1f7e execution is reopened or adopted.

Session::create_with_lifetime is the single production constructor. It requires
an actual original lease and checks root/owner/cancellation before namespace
creation and at subsequent constructor boundaries. Both interactive connection
and batch worker construction pass Service-issued leases. Batch admission now
carries one explicit WorkerServices tuple including that lease. Service::run
obtains its run lease before the worker loop: failures inside the loop still
reach the existing worker cleanup path, rather than returning early via a new
question-mark operator. Real batch workers are not executed in this small gate.

Session holds the lease as its final field, after all resource state. Drop does
not gate safe local teardown on a live owner and does not delete namespace/cache.
writer_snapshot retains the same original lease throughout its actual stream
clone and state; it checks admission before cloning and after construction.
Snapshots remain non-owning and directory_identity remains None. A lifetime
lease cannot grant disposal identity or retirement authority. Both direct Session
execution and the central request dispatcher reject owner loss before admission.

The old three-argument Session::create is now a cfg(test)-only compatibility
adapter. It always obtains an actual OS root-lock Owner for a new isolated
fixture, retaining that real owner while fixture leases exist; no optional or
mock lease exists in production Session. Existing isolated fixtures share the
same real fixture owner through Weak references, not serialized authorization.
New contract tests bypass that adapter and use Service-issued leases. Existing
Toolchain fixtures that already have a real Service were updated accordingly.
This adapter does not prove Service Drop semantics: the new actual-owner cases do.

Thirteen tests are prepared for the real Service/Session/snapshot contract:
owner loss/lock retention, nested stream lifetime without shutdown, constructor
refusal before effects, foreign root, cancellation, root and lock replacement,
constructor IO failure, stop and owner loss before cloning, late parent stop,
unwind, thread transfer and central dispatch. The late parent-stop test is an
intentional red case for inherited cancellation; source awaits execution and
correction before qualification. No tests or Cargo checks have run for this SHA.

Admission checks are not atomic with IO or externally changed namespaces. A
phase already admitted may have effects and uncertainty is not success. Storage,
SQL, native compiler processes, complete spool/batch worker cleanup and all
remaining global owners are unqualified. RetainOnly, Ended/retirement/normal wire
and explicit DLTOBJ execution remain closed. Old SQL/backend/worker evidence is
not reused as acceptance. Dependency locks and configuration are unchanged.

## Capacity and cleanup plan

The known target was485728256 allocated bytes in1696 files before this block.
All prior own qualification groups were recorded closed; current permitted
process metadata showed no Cargo/rustc/Clippy process. Observed Git leftovers
were zombies, not active consumers. No fd/maps inspection was repeated.
The target is generated only by the known real offline/locked Cargo profile,
with exact sources/toolchain available. It will be reused for qualification,
then removed only after current groups close and inactivity/identity are
revalidated. Source/configuration, latest valid backups and compact results
remain. The older baseline target/SDK and historical uncertain materials are
excluded. No broad cache or environment prune is authorized or needed.

A new evidence root uses real Cargo, Rust1.99.1, jobs1, debug0/incremental off,
short fresh fixture paths and measured8GiB free-disk/2GiB memory headroom. Own
process groups are monitored and waited, preserving red/failure records. There
is no inherited512MiB/360s cap. Preserve source externally before executing;
no push/PR/tag/deploy/permission changes or Notion updates.
