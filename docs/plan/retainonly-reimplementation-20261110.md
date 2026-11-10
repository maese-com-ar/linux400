# RetainOnly local reimplementation 20261110

This is new unqualified source from published commit
987dca22dfe34b81f8ece5c342d1d52db66a4148, not a restoration of November commits.
The reference clone remains unchanged. No build or test has run in this phase.
One bounded formatting/source-check account has completed; see below.
The historical 82 PASS belong only to b9637afab6f53fe1e40c06ab93b1c2cb5de502a9.
The Toolchain account on 4bb1f7e4ef4850f6ec21f869d2b56cc57cac68d6 remains uncertain.
Neither its paths, session34867, budget nor resources are adopted or recreated.

## Contract matrix

| Boundary | Published source | Verified historical decision | New source and remaining evidence |
| --- | --- | --- | --- |
| Ordinary Session Drop | Closes DB, evicts cache and may recursively remove its directory | RetainOnly until original authority and all consumers are accounted for | Stops existing own writers/tears down local DB state, but never evicts cache or removes the namespace; eleven cases are prepared, not run |
| Startup catalogue | Automatically replays pending operations, deletes temporary intents and unclaimed staging | Preserve partial or uncertain original evidence, no replay/adoption from a path | Under the original root lock, product startup validates existing catalogue directories and rejects pending/staging entries before socket probing/removal or manager creation; missing catalogue directories are created only after empty admission |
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

Module service::retention_reimplementation_tests contains eleven cases:

1. ordinary owning Session Drop preserves directory identity and source bytes;
2. actual writer snapshot and the last Session Drop do not authorize retirement;
3. unwind preserves original bytes;
4. an already-claimed Session is not retried by Drop;
5. temporary and malformed pending records remain untouched across repeated admission;
6. an orphan staging directory remains untouched;
7. the actual Service constructor refuses pending metadata before manager open;
8. empty startup retains prior audit bytes without treating them as authority;
9. a substituted catalogue-directory symlink is rejected without following it;
10. a live real sled backend remains reusable through the product cache after Session Drop;
11. pending evidence rejects actual Service admission while preserving a stale socket inode and leaving manager/catalogue directories absent.

All fixtures create fresh private temporary roots and actual same-UID sockets.
They do not open SQL, invoke external compilers, send signals, change host
permissions or touch retained task roots. Session Drop assertions are physical
file/identity observations, not mock close receipts. No tests were executed. These fixtures do not attach messages workers to Session.
The cache case uses an actual sled backend, not a spool worker; its references
are released before explicit fixture-only cache closure. Real spool worker
join, persistence errors hidden by stop_spool_session, and bounded Session
shutdown remain unqualified.
SQL retention currently has static call-site evidence only; synthetic callback
success would not qualify real PostgreSQL cleanup, backend exit or rollback.

## Independent qualification account and technical gates

Do not reopen or reuse any old account. Before a new build, inventory the actual
compiler, lockfiles, native/generated inputs, cached dependency identities and
all existing SDK/baseline outputs. The former private graph and704-entry manifest
are absent: do not invent them or label a new inventory as their restoration.
Record a new source SHA/tree and immutable input hashes, plus old/reference refs.

Use an independent evidence root and fixture TMPDIR, no old runtime/data roots,
no DB, external compiler or multiple UID. Pin one legitimate profile, proposed
Rust default-feature lib tests with debug info disabled and incremental off.
Do not execute a full workspace/staticlib/native build merely to obtain these
eleven tests. Derive real dependency/type information through supported Cargo;
never simulate critical types, edit fingerprints or forge cached success.

The coordinator authorized one independent qualification account with360s continuous time,30s closure
reserve, no new command at310s, stop own active commands at330s. Require at least
5905580032B free initially and throughout execution, maximum own-artifact
growth536870912B. An early sampling stop alone is not a hard growth bound: the
plan must account for maximum writes during sampling, termination latency and
closure. No build starts without a defensible bound. First estimate a cold
or reusable build peak: if the real graph does not fit, prepare a new budget
proposal and do not start an inevitable overflow. No new pruning or threshold
reduction is implied. Time/space counters belong only to that new account.

Proposed checks in that account, after preflight:

- source formatting and git diff --check;
- production metadata/typecheck and strict Clippy for the real l400 library;
- compile the real library test target using the pinned graph/profile;
- run exactly service::retention_reimplementation_tests:: with one test thread,
  require all eleven names and zero failures/ignored/zero-match runs;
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

## Review boundaries and current graph inventory

Creating or opening .runtime.lock under the original root lock is a permitted
admission effect. Refusing pending/staging is not a promise of zero root IO.
The protected check is not replaced by a precheck outside the lock. Existing
path checks do not establish atomicity against non-cooperating rename.

RetainOnly remains a restriction of this development/qualification phase, not
a global prohibition enforced across the published API. Service::run and
authenticated DLTOBJ remain preexisting explicit routes; move_or_delete /
movement_actions can close_sled_under, and commit_using / resume_using /
Action::Remove can remove selected files/directories. They are outside this
execution selection and have not been requalified. No normal wire/runtime or
destructive route is run by this phase.

The new checkout has no target graph. The accessible older checkout has no
compatible RPG frontend, format-bindings or PRTF compiled dependencies. The
exact locked graph has missing required cached sources including cc1.10.0,
serde_json1.0.154, rustix1.1.6, sha2 0.11.1, xattr1.7.0 and libc0.2.191.
Default libl400/build.rs also builds the real RPG frontend to generate Rust
input and compiles the PRTF C adapter with cc. No graph/private artifacts or
704-entry protected manifest from November were restored. Existing old
artifacts remain intact and are not relabelled as this graph.

No credible bound for the cold graph plus closure under512MiB and360s has
been established. Therefore typecheck, Clippy, test compilation and all eleven
prepared cases remain pending. The account may be used for bounded formatting
and source checks; doing so does not qualify runtime behaviour. Completing the
Rust gate needs exact locked dependencies and a measured/contained compatible
graph with a justified budget; no lock changes, forged fingerprints, simulated
critical types or historical PASS may substitute.

## Recorded source checks

The sole new account ran from2026-11-10T21:36:07.860673Z through
2026-11-10T21:36:08.645511Z; final receipt accounting was0.816384233s
continuous. It is closed and will not be reopened. Rustfmt from the installed
Rust1.99.1 toolchain formatted and then checked the four changed Rust files
with edition2024 and skip_children=true. Both commands and git diff --check
exited0. This checks formatting/parsing, not Rust name/type resolution.
The final Rust hashes are in evidence/qualification-1/budget.json outside
the source repository and are included in the preservation package.

Initial free space31734296576B, final/minimum observed31734292480B;
measured growth4096B. All three recorded child process groups were waited;
no Cargo, tests, fixture, real worker or dependency acquisition was launched.
The conservative output bound for this source-only selection was16MiB, with
per-child2MiB file limits, bounded logs and explicit four-file formatting;
that bound does not apply to a future Rust compilation. No second account
is opened. All eleven product tests, typecheck and Clippy remain pending
for the graph/budget reasons above; the source increment is not qualified.
