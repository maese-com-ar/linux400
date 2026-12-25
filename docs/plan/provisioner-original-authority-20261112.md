# Provisioner administrative and metadata original authority — 2026-11-12

## Original-plan contribution

The previous [embedding gate](embedding-original-lifetime-20261112.md) protected
factory invocation and Bound. Provisioner administrative methods, returned metadata
Arcs and shared epochs still relied on structural root/namespace identity. This
increment closes that concrete D02/D03/D05 and F05/R05 lifetime slice through the
actual consumers, not a new diagnostic layer. **G05/A05 and complete global/Session
closure remain unaccepted.** RetainOnly remains a restriction of this phase.

## Product contract

Provisioner constructors now require the genuine Session/Service Lease. The Lease
is captured as the last field, retained by every actual Arc clone, and checked
against the current authenticated Session, execution context and ambient Original
before owner, administer, admit or revoke can accept new work. Paths, UID, OBJID,
metadata, namespace and epoch numbers cannot reconstruct this capability. The
existing object freshness, parent *USE and administrative ALL/Admin checks remain.
Revocation prevents new entry; destroying exactly owned local values needs no new
entry authority. Returning a metadata Arc does not loan a native runtime.

Administrative mutation checks again immediately before the real AtomicU64 CAS.
After the CAS it rechecks original authority, permissions and candidate version.
If a later check fails, it explicitly reports that the epoch operation completed
but final validation failed. The completed effect is neither rolled back nor
replayed. These cooperative observations do not make revocation and effect atomic;
there is no durable transaction or claim of delivery to a caller.

SharedAdmissions holds only an opaque WeakOriginal made from the authentic Lease.
Weak allocation identity must match, in addition to the old artifact/OBJID/root/
namespace criteria, before reusing an epoch Arc. It grants no authority and cannot
upgrade itself to a Lease; it does not retain the root lock. A new genuine Original
on the same dev/ino/path starts independent epochs, even if old configuration and
shared metadata survive. Pointer identity is not a serialized or persisted grant.

metadata_provider accepts the actual Session, validates its original, upgrades the
current Weak provider and verifies that provider's captured original before
returning the Arc. A missing provider remains None; a foreign, closed or stale one
is rejected. The two existing try_locks protect preparation/publication of the
shared epochs/current Weak. SharedAdmissions is prepared locally and published
only after all fallible acceptance checks; callbacks do not run under those locks.
No new lock order or fairness policy is introduced.

## Real fixtures and discrimination

Fifteen new tests use fresh actual Service::bind/Session/SO_PEERCRED authority,
product service-program metadata, the real Provisioner and a linked Rust/noSQL
candidate. There are no substitute Original, Session, provisioning or critical
resource types. Actual product authority xattrs on temporary objects are exercised;
no host account, OS permission, network or credential settings are changed.

Coverage includes:

- Actual admit/revoke epochs and ALL/Admin versus *USE-only object authority.
- Closed owner, cancellation, foreign ambient scope, another original Session,
  structural root/namespace matching and lock substitution rejected.
- Deterministic revocation after the real epoch CAS: explicit partial outcome,
  original effect preserved and no retry or fabricated rollback.
- Same-Original epoch sharing and different-Original isolation on identical
  path/dev/ino, including surviving ReviewedEmbedding configuration.
- Metadata rejection for a closed or foreign provider; surviving provider Arcs
  retain the OS root lock until their actual final destruction.
- Weak shared configuration alone releases that lock; a fresh genuine Original
  can use the Rust/noSQL factory/Bound without inheriting old epochs.

The different-Original cases deliberately construct two real root-lock lifetimes
in their own finite fixture. They do not qualify full Service::bind restart,
adoption of retained roots, power-loss recovery or a historical runtime. Signature
updates in existing fixtures pass their genuine existing Session Lease; there is
no structural fallback or test-only production admission bypass.

## Exact qualification and review

Qualified Rust: **3d54a760d514e7056ddd6e98ab84fedeb595ddd9**. Base of this increment:
786289d68c473c8bcfef3a891b8d6a9692a65ddd. Published base remains
23a4b3d1532f3537db352bf169257e350097e339. **442 distinct tests PASS:15 new and427
affected regressions**, no overlapping recount.51 commands on the final Rust
returned0, including locked offline default-feature l400 --lib check, strict lib
Clippy, affected-source rustfmt and git diff --check. No workspace/all-targets,
release/staticlib, daemon, native BDB or remote-CI claim.

The initial test commit8d193437045774f64ddd4587ce997fa2aa26e778 reproduced eight
failures and three passes before the fix; its receipt/source and original log are
preserved separately. Four further positive/negative cases extend the final15.
Independent read-only review covers the exact final15 Rust files and15 new cases:
scoped static LGTM with no pending P1/P2. The reviewer did not run tests and this
is not global PR approval.

Installed Rust1.99.1, actual Cargo graph, sled, jobs1/debug0/incremental0, unchanged
Cargo.lock SHA25658754eff6d001604eead3a65e17b2039e84a713f22d65811f48629dfd6134275.
Two pre-existing metadata regressions build their own tiny cc utility; the new15
cases need no external compiler or SQL/native runtime.

Final runners174.037847296 accumulated seconds; all measured red/final attempts
283.472890374s. These are accumulated runner durations, not a continuous window
or reuse of any historical account. Minimum observed free31,125,262,336B, peak
cgroup memory2,745,040,896B, peak own target533,938,176B. Monitoring uses soft8GiB
disk/14GiB memory reserves, jobs1 and a per-command watchdog with own-process-group
closure; no strict quota asserted. All recorded children waited and groups absent.

## Remaining gates and preservation

Checks remain cooperative observations, not atomic IO/revocation exclusion or
proof of continuous integrity. Dev/release panic=abort is unchanged; ordinary
unwind tests do not qualify abort containment. Native Runtime association/close,
SQL, raw Db/Tree escapes, all global/Session references, durable cleanup/recovery
and release acceptance remain separate. No newly authenticated durable metadata
or historical epoch/receipt promotion. RetainOnly/NotRecorded/NotAttested remain;
Ended, retirement, normal wire, effective disposition, repair and replay stay closed.

Source, original red failures, final evidence and command receipts are recovered
from a verified local package before removing only this attempt's inactive,
regenerable outputs. A same-filesystem package is not an external backup. The
published base, previous valid packets and external LF backup stay intact.
Historical uncertain4bb1f7e execution/materials are untouched and not reclassified.
No push, PR/Space/Notion mutation, merge, tag, release or deploy occurs.

Next substantive gate: audit remaining actual global Database/raw Db/Tree borrowers
against Original ownership and observed resource destruction before attempting
controlled cleanup. Native runtime close/error acceptance requires its own concrete
resource/fixture scope; neither that nor full Service restart is implied here.
