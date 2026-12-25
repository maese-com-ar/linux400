# PostgreSQL real wire ACK loss and stalled driver — 2026-11-12

## Exact result

Qualified Rust **6a2f68f8a248df75766be0ca1ea598b13b629313** from clean baseline
dc3ded1b9904c4a2ee6fc632a9d8505ef3046dc6. **66 distinct tests PASS**:
3 new real-wire PostgreSQL cases,28 related actual PostgreSQL regressions and
35 directly affected noSQL unit regressions. The old526 PASS are not transferred
or added. Actual Cargo check, strict Clippy lib AND test targets, and affected
package formatting all passed. Independent static review gave scoped LGTM on this
exact source, no P1/P2 pending. [Compact receipt](postgres-wire-faults-20261112.json).

This closes the two concrete evidence gaps left in the
[prior SQL checkpoint](postgres-original-lifetime-20261112.md). It does not close
G05/A05 or global lifecycle acceptance. No new production logic/API is introduced:
the delta is the real-transport test fixture and lint corrections. The exact
bound_deadline function is moved unchanged before its test module; existing
panic=unwind qualification remains a constant assertion, not removed/suppressed.
Profiles, authority checks, Original leases and RetainOnly policy are unchanged.

## Real fixture, not a replacement driver

The approved official18.6 regression baseline was obtained again by immutable ref:
`docker.io/library/postgres@sha256:e3d24f6906d0760bf4da0dae872415391ededefad23fd471c47dc53b0ddf3c42`.
Image ID `sha256:8bca9649e52d948114ccc8164b55b7ab26b64e729893e420114bb5c87bf7c7cc`;
actual server18.6 Debian18.6-1.pgdg13+2, amd64. The current
[Official Images library](https://github.com/docker-library/official-images/blob/master/library/postgres)
now advertises18.7; the earlier unavailable-manifest observation is historical.
Repeating the expressly approved18.6 digest isolates this regression comparison;
this does not claim latest upstream or18.7 qualification. Cargo.lock is unchanged.

Only owned container `l4-wire-e9615eb84e40` (a9fbff3551ba…) was created: network none,
no exposed ports, no privilege/capabilities, readonly rootfs, existing UID999,
1.5GiB/2CPU/128PIDs, tmpfs-only PG/socket/config/work. No user mounts, host firewall,
network/security/account/service changes, Oracle, production or external DB.
Synthetic SCRAM credentials stayed in private fixture memory/files, never logs,
commits or exported packets. No real user roles were changed.

A test-only Unix relay sits on the configured product connection path. Actual
Service→Database→Session→Job and actual postgres/tokio-postgres clients/driver run
against that PostgreSQL. The independent test observer connects directly to its
own fresh database; it never replaces the production Job or replays an operation.
The private test configuration explicitly uses existing NoTls/Unix transport;
there is no host or product-wide TLS/configuration change.

Frames are length-checked and read fully. Startup authentication and CancelRequest
are forwarded opaquely without logging secrets. The relay associates simple Query
and extended Sync cycles with their server ReadyForQuery; startup's initial Z is
not a query result. It does not fabricate protocol replies or client outcomes.
Only counters are exported. Framing is qualified for the pinned driver's protocol
3.0 and private Unix/NoTls fixture, not protocol3.2, TLS or arbitrary middleware.
[PostgreSQL message formats](https://www.postgresql.org/docs/current/protocol-message-formats.html)
define the C/CommandComplete and Z/ReadyForQuery boundaries used by the fixture.

## Independent observations

| Case | Server/relay fact | Client/resource fact |
| --- | --- | --- |
| Pass-through control | Actual SCRAM and SQL; one COMMIT ACK received and forwarded; marker committed. | Job succeeds through the same relay without injection. |
| Real COMMIT ACK cut | Independent marker count0 before COMMIT,1 after; relay received actual C/COMMIT but forwarded neither that ACK nor later Z. | Job returns error; new SQL/admin and COMMIT retry reject. Counters: one Job startup, one marker INSERT, one COMMIT request, one server ACK and zero client ACKs. |
| Stalled response and close | Tagged SELECT's actual C and idle Z held; owned backend independently remains idle/alive after local driver interruption. | Real pending query cancelled through its existing token; driver hit the unchanged2s wait then abort/join returned actual JoinError::is_cancelled. Measured2.028639189s after cancellation; cached second close remains error and sends no new CancelRequest. |

For stalled close, the relay deliberately retains its owned upstream peer after
client EOF. Failed Job keeps the genuine Original flock while its Box survives
owner destruction. Only after local resource disposal and explicit relay shutdown/
joins does the independent observer see that backend disappear. This is **not** a
claim that aborting/collecting the local driver closed the PostgreSQL backend.
No backend exit is inferred from a missing response, counter or close flag.

The ACK-cut test observer knows the marker was committed; the disconnected client
does not. Neither error nor timeout is treated as rollback. No replacement Job,
reconnection, compensating SQL, automatic rollback/replay or namespace disposal
occurs. The observed single execution in these fixtures is not a general exactly-
once guarantee, caller-delivery receipt, continuous integrity or powerloss proof.

## Review, failures, controls and limits

Initial source de82a83 had2PASS/1FAIL: a global hold captured a preceding SET cycle's
Z, yielding two ReadyForQuery observations. The fix correlates real Q/Sync cycles
and pops only on their Z; it does not broaden the assertion. The reviewer also
required the uncommitted marker0 oracle before cutting COMMIT. Original failure
and five strict test-lint diagnostics remain archived unchanged; all were fixed
without lint suppressions. Final source was rebuilt and all66 selected tests rerun.

Measured final phase times sum163.36s, all measured attempts481.81s; overlaps are
included, so these are NOT a continuous budget or wall window. Older accounts and
historical4bb1f7e are untouched. Rust1.99.1, jobs1/debug0/incremental0, locked/offline,
default l400 library/sled; tests use unwind. Soft monitoring observed minimum free
26,714,968,064B, peak cgroup7,492,046,848B and maximum target699,748,352B. These are
observations, not a hard quota guarantee. Own test process groups have closure
receipts; relay peers are registered before workers start, shut down and joined.

The actual forced-driver abort/join path is now exercised. The SECOND post-abort
collection timeout and CancelRequest-send timeout are still unexecuted; ordinary
pending IO cancellation does not prove those branches. No acceptance of abort
containment, uncooperative callbacks, global Session/SQL namespace disposal,
recovery, runtime native/BDB, full workspace/release/daemon, remote CI,18.7 or TLS.
RetainOnly, NotRecorded/NotAttested and closed Ended/retirement/wire/cleanup-global
gates continue. Do not manufacture a stalled driver mock to mark these complete.

## Cleanup and recovery

Before shutdown, the owned server reported zero fixture DBs, zero product fixture
roles and zero other client backends. Its pg_ctl stop and Docker stop/rm-v completed;
only this freshly pulled image was removed without force/prune; no volumes remain.
Observed free increase4,241,838,080B. After fresh-bare source recovery verification,
removed the regenerable565,231,616B allocated target, archived raw logs before
removing them and retired redundant own bundles. Additional observed free increase
546,693,120B. The three previous helper directories remain untouched; one new
nonempty helper directory is conservatively retained for the same inactivity gap.
Code/configuration/SDK/Git, prior backups and uncertain4bb1f7e materials are preserved.

`Linux400-Postgres-Wire-Faults-local-20261112.json` preserves source/configuration,
full original failure logs and compact receipts, verified in fresh bare Git with
no alternates and fsck, without executing recovered code. It is on the **same
Cloud filesystem**, not external backup. Final identity is recorded in
`evidence/postgres-wire-faults-20261112/final-recovery-proof.json`.
The previous1,667,834B packet remains byte-identical with SHA256
d8524c9f6d9a6cf298dec0ac7e63e4e2768efae08d90dd0da5be266530265793.
No publication, Space, PR, merge, tags or deployment was performed.

Next: reconcile these real SQL close facts with the existing lifecycle consumer
and identify any remaining producer/reference gap before controlled cleanup.
Keep unexecuted timeout/abort/global gates explicit; do not add another declarative
layer or promote RetainOnly based only on these three transport tests.
