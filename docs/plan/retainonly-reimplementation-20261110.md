# RetainOnly local reimplementation 20261110

This is new unqualified source from published commit
987dca22dfe34b81f8ece5c342d1d52db66a4148, not a restoration of November commits.
The reference clone remains unchanged. No build or test has run in this phase.
The historical 82 PASS belong only to b9637afab6f53fe1e40c06ab93b1c2cb5de502a9.
The Toolchain account on 4bb1f7e4ef4850f6ec21f869d2b56cc57cac68d6 remains uncertain.
Neither its paths, session34867, budget nor resources are adopted or recreated.

## Contract matrix

| Boundary | Published source | Verified historical decision | New source and remaining evidence |
| --- | --- | --- | --- |
| Ordinary Session Drop | Closes DB, evicts cache and may recursively remove its directory | RetainOnly until original authority and all consumers are accounted for | Stops existing own writers/tears down local DB state, but never evicts cache or removes the namespace; nine cases are prepared, not run |
| Startup catalogue | Automatically replays pending operations, deletes temporary intents and unclaimed staging | Preserve partial or uncertain original evidence, no replay/adoption from a path | Product startup initializes private directories and rejects any pending/staging entry without replay/deletion |
| SQL startup and Job Drop | Removes temporary SQL objects, journal rows and roles during startup/Drop | Drop/persistence are not proof of successful controlled cleanup | Automatic SQL cleanup calls and their private implementation are removed; local transport teardown remains; PostgreSQL acceptance is pending |
| Lifetime authority | Root lock directly owned by Service, references outside it not fully accounted for | Original live owner, identities and leases must survive all actual consumers | Design only below; no substitute authority, restored module, count-based proof or complete-close claim |
| Explicit catalogue commands | Existing authenticated operations may mutate/delete expressly selected objects | Preserve existing actor/authority and fail-closed intent rules | Not rewritten or qualified here; this increment closes implicit Session/startup disposal, not all explicit deletion commands |
| Lifecycle | Controlled path retains a Session and settles Interrupted | Ended, retirement and normal wire closed | Unchanged; no new terminal acceptance, caller delivery or external-effect attestation |

The former filesystem::recover replay routine and its private readers are now
cfg(test) legacy fixture helpers. Product Service::bind calls
initialize_retaining. Existing helper tests characterize those fixtures, not a
supported startup recovery route; their PASS must not be presented as new
product recovery acceptance. New retention tests exercise product admission and
actual Session Drop. No removed recovery capability is exposed through a flag,
serialized receipt or alternate constructor.

Retained SQL roles/objects and filesystem staging can consume space. There is no
automatic cleanup/repair fallback. Controlled explicit disposal needs a separate
qualified contract. PostgreSQL, native children, multiUID, full Session/global
closure and durability after powerloss remain outside this source-only phase.

## Original lifetime authority design, not implemented

Only the actual Service owner may acquire the root lock and original directory
identity. A future private Owner is non-Clone; only that live Owner issues Lease
values. Runtime state is separate from serializable configuration. No path,
serialized Context, inode number, hash, diagnostic counter or historical receipt
may mint or import authority.

Every constructor, mutator and handle must obtain the same original authority
before resource effects. Clones retain the original lease; they never revive
admission after Owner loss. Resources and failed-constructor locals must be
destroyed before their final lease. Shutdown closes new admission but is not a
close receipt. Retention remains the only decision even if participating counts
reach zero, a lock can be reacquired or a driver returns.

The original root/directory/lock identities, existing Session actor and object
authorities all remain necessary. Namespace crossings, owner loss, cancellation,
poisoning and unwind fail closed without automatic adoption or replay. Mutable
path pre/post checks are observations, not atomicity against rename or external
actors. Descriptor-bound IO and evidence for every actual consumer must precede
any proposal to retire a namespace. Database/Job, Toolchain, Provisioner,
ReviewedEmbedding, native images, transport and raw sled references need their
own connected boundaries; none is claimed by this first retention increment.

## Prepared deterministic regression selection

Module service::retention_reimplementation_tests contains nine cases:

1. ordinary owning Session Drop preserves directory identity and source bytes;
2. actual writer snapshot and the last Session Drop do not authorize retirement;
3. unwind preserves original bytes;
4. an already-claimed Session is not retried by Drop;
5. temporary and malformed pending records remain untouched across repeated admission;
6. an orphan staging directory remains untouched;
7. the actual Service constructor refuses pending metadata before manager open;
8. empty startup retains prior audit bytes without treating them as authority;
9. a substituted catalogue-directory symlink is rejected without following it.

All fixtures create fresh private temporary roots and actual same-UID sockets.
They do not open SQL, invoke external compilers, send signals, change host
permissions or touch retained task roots. Session Drop assertions are physical
file/identity observations, not mock close receipts. No tests were executed.
SQL retention currently has static call-site evidence only; synthetic callback
success would not qualify real PostgreSQL cleanup, backend exit or rollback.

## Independent qualification plan, not authorized to run in this phase

Do not reopen or reuse any old account. Before a new build, inventory the actual
compiler, lockfiles, native/generated inputs, cached dependency identities and
all existing SDK/baseline outputs. The former private graph and704-entry manifest
are absent: do not invent them or label a new inventory as their restoration.
Record a new source SHA/tree and immutable input hashes, plus old/reference refs.

Use an independent evidence root and fixture TMPDIR, no old runtime/data roots,
no DB, external compiler or multiple UID. Pin one legitimate profile, proposed
Rust default-feature lib tests with debug info disabled and incremental off.
Do not execute a full workspace/staticlib/native build merely to obtain these
nine tests. Derive real dependency/type information through supported Cargo;
never simulate critical types, edit fingerprints or forge cached success.

A proposed single new qualification account has360s continuous time,30s closure
reserve, no new command at310s, stop own active commands at330s. Require at least
5905580032B free before every build, maximum growth536870912B with an earlier
503316480B stop, and the existing5368709120B runtime floor. First estimate a cold
or reusable build peak: if the real graph does not fit, prepare a new budget
proposal and do not start an inevitable overflow. No new pruning or threshold
reduction is implied. Time/space counters belong only to that new account.

Proposed checks in that account, after preflight:

- source formatting and git diff --check;
- production metadata/typecheck and strict Clippy for the real l400 library;
- compile the real library test target using the pinned graph/profile;
- run exactly service::retention_reimplementation_tests:: with one test thread,
  require all nine names and zero failures/ignored/zero-match runs;
- select relevant fresh-start/root-lock regressions only after inspecting their
  actual resource needs; do not count legacy replay helpers as product recovery;
- verify final source/input hashes, reference integrity, exact names/results,
  resource growth and all recorded own child groups after wait/join.

Example test selection once the actual Cargo profile is established:
cargo test --offline --locked -p l400 --lib service::retention_reimplementation_tests:: -- --test-threads=1

This is a recipe, not an executed command or an assurance that the cold graph
fits512MiB. Preserve failures and stop safely at a gate instead of opening an
extra account. Write argv/source/profile/exit codes, timings, peak/free bytes,
process identities and observed closure. An unknown session or lost executor
is uncertainty, never proof of a closed process or permission to retry.

## Preservation

Export a UTF-8 JSON source delta with exact base/tree, changed-file hashes and
full-index binary-safe Git patch to the existing authorized Space Page. Read
that uploaded source back through the remote Page file API and compare exact
bytes/digest before claiming an external backup. Preserve unrelated Page
content and use a single attachment identity, without duplicate creates.
The package restores the source tree from the published base; it is not a full
Git history or a substitute for the missing November account. No credentials,
real data, SDK or runtime roots belong in it. A same-filesystem clone alone is
not an external backup. Backup status belongs in the final checkpoint receipt.
