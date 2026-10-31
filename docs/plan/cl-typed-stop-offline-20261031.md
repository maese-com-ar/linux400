# Typed owned CL stop — limited private qualification, 2026-10-31

Source delta: `40a6ab52f5a043786daf6c441256a417d9386f45`, based on limited E2 `ae9980533f7a9e7fa06d5b9c15598bf2929e9790`. Production code is byte-identical to that draft. Qualification adds test-only Context probes and an optional cooperative shutdown for the explicit fixture host/driver. Normal runtime/wire admission stays closed.

## Behavior and acceptance boundary

The actual Control issues opaque request provenance after durable Ending intent. A private RPC binds its actual authenticated Resource Owner. The real Context can return a typed stop and record its exit after its local CL frames reach zero. The broker separates recognized stop from uncertain transport and suppresses output. An absent intent, different Control, repeated receipt or peer loss cannot authenticate that receipt. Earlier failures remain sticky.

The new positive Context unit uses a real retained Resource Job, Context, frame and budget. Its test Host requests cancellation after its first CL message; the next check returns the typed error. This test supplies in-memory protocol intent. It does **not** prove durable scheduler intent, actual ENDJOB signalling, child reap or full job termination. A cancellation arising within identity validation remains an unacknowledged failure instead of being reclassified afterwards.

Resource finish still executes once at the existing boundary and records acquired teardown, retention, possible SQL state and display poison. Session/QTEMP and SQL settlement remain uncertified. Recognized stop is not idle or a Held acknowledgement. The worker still settles aborted service execution as Interrupted. No Ended promotion, controlled/DELAY completion, cooperative pause or durable stop-recovery protocol is introduced.

## Local qualification

- 187 distinct Rust tests passed in the selected CL/resource/authority/alias/quota, cancellation, RPC accounting and delivery groups, including seven new protocol/counter/actual Context tests. Repeated regressions are counted once. Native control tests were ignored/excluded; this is a different selection from the previous E2 total.
- Private Rust 1.99.1/default, opt0/debug0/`embed-bitcode=no`: test executable and rlib built; strict production Clippy `-D warnings` passed; changed Rust files passed rustfmt with `skip_children=true`. Verified existing dependencies/generated build outputs were reused. Standard Cargo/staticlib/release/all-targets/global format and CI were not run.
- 224 controls passed against the explicit CL-only socket fixture, with no database or new credential. Three fixture processes exited zero, interactive jobs closed durably and sockets were retired. The ordinary phase used the fixture host's default Service wiring; the immutable normal daemon was preserved and is not newly qualified by that phase.
- Optional `--shutdown-stdin` closes the fixture Service after its parent pipe closes. The driver selected that mode for all three processes; no termination signal or signal handler was used on that selected path. Legacy fixture invocation keeps its previous shutdown behavior. Configuration gets its private mode at creation, without a chmod operation.
- Execution consumed 118.103521/180 accumulated seconds including fixture shutdown and final protection checks. Sampled peak 234029056 bytes (223.19 MiB), below512 MiB. Initial free 5922603008 bytes, minimum observed 5688573952, final 5921034240. Each build met the fresh5.5GiB floor; the final5GiB floor/reserve was preserved. Outputs were reused rather than copied. All704 manifest hash entries (702 unique paths) matched, including immutable baseline/SDK inputs. No pruning, host permission changes, multiUID, merge or deploy.

## Failures preserved and resolved within the same window

1. The driver failed before service launch because `Path.open` has no opener parameter. It was corrected to builtin `open` with a private creation mode. No command or uncertain effect was replayed; its exact empty pre-start fixture was removed at close after identity/content checks.
2. A fresh socket fixture exceeded Unix `SUN_LEN` at startup. Its child exited and its owned root was removed. A shorter fresh root then passed all224 controls and closed normally.
3. The first extra Context probe cancelled within identity validation, which correctly produced no typed receipt. That behavior is retained as a negative regression; the deterministic Host-effect probe separately tests an actual engine return. Production error handling was not relaxed to satisfy the probe.

## Next implementation work

IMMED can kill the owned child and close the peer before an acknowledgement is collected. That race stays uncertain. Design a bounded stop/drain/cleanup handshake before proposing another owned-process control window. Controlled ending still needs its application cleanup/DELAY contract, SQL rollback/cursor handling, Session/QTEMP close, teardown failures and restart recovery. Full HLD/RLS must pause all relevant service/child work, not just a child process. None is accepted here. No further execution window or publication beyond this qualified block is implied.

Primary IBM i contracts already reviewed: [ENDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=e-end-job), [HLDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=h-hold-job). Unix child death alone is not proof of those complete contracts.
