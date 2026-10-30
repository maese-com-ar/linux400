# Native launcher and service-work ownership L1 — 2026-10-30

The actual native CALL launcher now passes local qualification, including sealed
ELF admission, its existing child restrictions, `L400_RUNTIME_FD` and two CL RPCs
on the same authenticated Resource Job. A real scheduled C caller also invokes
the reviewed CL-only producer twice, without enabling batch direct ingress.

## Resulting behavior

The service borrows execution through a metadata-only lease tied to the actual
registered child owner and durable Session/UID/profile binding. The Control mutex
serializes admission with hold. It is released before executing the RPC: no
catalog or Control lock is parked to simulate suspension. An in-flight RPC
prevents a false Held acknowledgement; a previously held worker cannot admit
new service work. This is a bounded rejection of unsupported suspension, not a
complete cooperative HLD/RLS implementation.

Qualification exposed a real settlement defect: a child could close an unfinished
private RPC and exit zero, and the scheduler would still report Completed. The
lease now records whether local processing and its full frame write returned
normally. Error/unwind releases the count but retains uncertainty. Settlement
requires healthy idle accounting and an empty process map; otherwise the attempt
stays Interrupted. No error text is parsed and no exit code is invented. Local
frame completion does not assert that the peer received or accepted the result.

The broker also checks cancellation immediately before writing a result. This
does not prove atomic cancellation of a frame already being written, nor does it
qualify real ENDJOB. An interrupted/unknown attempt is never automatically replayed.

## Evidence and resource boundary

**197 distinct Rust tests pass**, including eight new tests: five accounting
properties, a real bound worker with successful and aborted RPC cases, the full
native launcher/direct-CL case and scheduled native/Resource-CL execution.
The bound worker rejects a real submitter Session borrowing the separate worker
binding. Both native success and abort cases observe actual child exit zero,
release their loans and reap their children; the abort remains Interrupted.
No Session/ProcessIdentity, cancellation token or compiler fingerprint is faked.

The C fixture is built with the existing C compiler and its actual output is
cataloged through the production toolchain-manifest writer/verifier. This
qualifies native image admission/launch, not the separate c400c CLI frontend.
The native boot UUID comes from authentic procfs, without a private fallback.
All processes run under the same existing UID; no account transition is exercised.

Strict production Clippy and formatting of the changed Rust files pass in the
private Rust 1.99.1/default/opt0/debug0 profile using the verified dependency
graph. This is not standard Cargo/staticlib/release or an all-targets/CI gate.
Inherited recursive formatting differences remain outside this change.

The rebuilt rlib and explicit own fixture host pass **224 socket controls**.
The ordinary daemon remains the previous qualified binary. All three socket
fixture runtimes exit zero; their owned work directory/socket is removed. Native
caller catalog fixtures clean their own roots. Eight small unit utility artifacts
(67,740 bytes) are retained locally; no cache/evidence pruning occurred.

The new cumulative window closes at **147.533 / 180 seconds**, including failed
attempts and fixture closure. Initial free space: 5,943,443,456 bytes. Sampled peak
growth: 233,377,792 bytes, below 512 MiB. Free space at closure: 5,942,263,808 bytes.
The 5.5 GiB initial build floor and existing final floor/reserve remain intact.
All 704 protected hashes match. No SDK/dependency rebuild, DB, credential, host
permission change, new UID or normal-daemon replacement is included.

## Gates still closed

Normal wire and bare batch direct CL remain closed. No actual HLDJOB/ENDJOB control
was issued during these tests. In-flight ENDJOB still needs a nonblocking witness
inside the actual CL engine, durable ending intent, observed cooperative exit,
reap and final-state ordering. A known immediate-end acknowledgement must be
distinguished from an unknown RPC abort; conservative Interrupted is not Ended
acceptance. Full cooperative pause and controlled cleanup remain unimplemented
or unqualified. The existing Linux signal paths do not establish full IBM cleanup
semantics. See [IBM HLDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=h-hold-job)
and [IBM ENDJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=e-end-job).

MultiUID, new PostgreSQL acceptance, standard Cargo and CI remain unqualified.
The execution window is closed. Its unused time is not a new independent gate.
See the [machine-readable evidence](cl-native-launcher-l1-20261030.json) and
[operational proposal](cl-operational-acceptance-proposal-20261030.md).
