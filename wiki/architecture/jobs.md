# Jobs, scheduling and pools

**Waimanu Linux® distribution**

## Ownership and dispatch

The [batch service](../../libl400/src/service/batch.rs) supplies authenticated
identity, enforces command authority and owns execution. The
[scheduler](../../libl400/src/scheduler.rs) serializes decisions for one
runtime owner in `state.json`. A durable job number identifies the submission.
Interactive jobs and executor sessions have their own IDs. Use the recorded
association to correlate them. A PID can be reused.

1. `SBMJOB` captures the submitting and effective identities, current library
   and list, command and queue. A named profile needs explicit admission.
   Resolve qualified queue, subsystem, job description, class and optional
   routing entry against current catalog identities. Preserve definition
   revisions. Exact routing rules have sequence numbers 1–9999. Recheck
   authority before launch without silently choosing a replacement route.
2. The queue and subsystem must be active, the job released and due, and
   all relevant slots and declared budgets available. Queue-control changes
   affect dispatch. They cannot rewrite a submitted job's original context.
3. Persist `Starting` **before** launching. Record boot, PID and start-time
   evidence for process observations. A live executor association is required
   for controls. A failed worker or lost receipt cannot justify a second
   execution. Reconcile the recorded attempt and application effects first.

| State | Operator consequence |
| --- | --- |
| `Queued` or `Held` | A pending hold prevents dispatch. Cancellation here need not stop a process. |
| `Starting`, `Running`, `RunningHeld`, `Ending` | All consume slots. A suspended process still holds its slot. A stopped child alone cannot prove service-side work has stopped. |
| `Completed`, `Failed`, `Ended`, `Cancelled` | Preserve the result, job log and output references. |
| `Interrupted` | Treat execution as uncertain. Review the original attempt and retained reservations before acknowledging. Never resubmit solely because a worker disappeared. |

[Calendar resolution](../../libl400/src/scheduler/calendar.rs) preserves the
UTC instant and local-zone provenance. Dynamic zones require explicit
coverage. Finite daily and weekly occurrences are admitted with persistent
ordinals. Series controls affect eligible pending occurrences. A durable
[cursor](../../libl400/src/scheduler/cursors.rs) records progress separately.
Its service adapter must authorize the current original definitions before
advancing it. A clock tick cannot recreate a submitted occurrence.

## Ordering, limits and isolation

| Control | Meaning |
| --- | --- |
| `JOBPTY` | Pending dispatch priority 1–99. Lower values go first. [Aging](../../libl400/src/scheduler/aging.rs) credits confirmed eligible opportunities. `AGESTEP` accepts 1–1,000 or `*NONE`. Waiting on the clock alone earns nothing. |
| `RUNPTY` | Execution priority 1–99 or `*INHERIT`. The [mapping](../../libl400/src/scheduler/priority.rs) targets Linux nice 0–19 without elevating inherited privilege. |
| Elapsed limit | Batch host budget defaults to 30 seconds and is bounded to 120. A tighter class budget wins. |
| Program limits | [Native calls](../../libl400/src/service/call.rs) default to 20 CPU seconds and 2 GiB address space. File size is bounded to 8 MiB and open files to 128. |
| Reservations | [Resource accounting](../../libl400/src/scheduler/resources.rs) tracks declared class address-space caps and active attempts by scope. A reservation is a logical admission constraint. |
| Physical isolation | [Delegated job leaves](../../libl400/src/service/job_cgroup.rs) under `/sys/fs/cgroup/l400` contain forked workers. The broker and database remain separate. Read actual controller values and membership, including limits and pressure, before drawing conclusions about consumption. |

`DSPPOLICY` shows policy, `WRKSYSSTS` gives a system view and `WRKACTJOB`
shows active work. Distinguish observations bound to a process identity
from stale or unavailable values. Review history in authorized pages and
use the returned continuation cursor. Do not infer hidden jobs from page
counts. A job log and the completed catalog audit cover different events.

The [connection directory](../../libl400/src/service/interactive_log/live.rs)
tracks server-owned connections in memory. It drops the entry on disconnect
or sign-off. On restart an open history alone never creates a live job.
The six-digit number is unique among live connections in this service.
The virtual device label and number are display selectors. The console
keeps the full session ID through every detail and log request. Only the
same UID and profile can see a connection. Interactive log access checks
both the job log and session log commands. Each review has a finite endpoint
because reading the current job log also records observations.

## Ending and failure handling

Refresh the captured identity and state immediately before an `ENDJOB`
decision. In the console, option 4 requests controlled ending, F10 immediate
ending and F11 detail. If the refreshed job is ineligible, cancel the
remaining controls. Acknowledgment is distinct from process exit.

The [ending ledger](../../libl400/src/scheduler/ending.rs) binds a finite
delay to the remaining host budget and records at-most-once cleanup claims.
A persisted observation cannot issue a signal, authorize deletion or prove
an `Ended` result. Preserve uncertain state after disconnect, timeout,
worker panic or loss of the original session. Check [job retention](runtime.md)
before assuming a temporary namespace or data role can be reclaimed.
Queue polling and diagnostic views should remain usable during contention.
Never retry a command that may already have run.

The private native CL test distinguishes a busy boundary before publication
from an uncertain outcome after publication. In-flight validation keeps its
turn, including checks around an effect. The controller announces preparation
in memory, checks the active phase and readers again, and retains the session
before publishing intent, even for zero delay. Retry only a typed
`BoundaryBusy` refusal before intent after rechecking identity and state.
Full disconnect, cancellation or deadline expiry invalidates the invocation's
receipt. A write-side half-close still permits a response. This test path
remains disabled in normal service operation.

The archived test includes three initially unsuccessful series followed by
12 complete five-process series. The latter observed 0–53 pre-intent
refusals per controlled close. This observation supplies no retry bound.
The separate review of all 15 series has SHA-256
`13fc1f762c43a6d0dc60f39bf009ff527dd18859060faa80080f2940a3bee2d4`.
See the [evidence index](Architecture.md) for the original logs and digest list.

## Registry and cold conversion

The normal scheduler uses schema 16. Controlled ending explicitly promotes
the ledger to schema 18. The separate [qualified registry](../../libl400/src/scheduler/registry.rs)
uses schema 17 for a cold conversion. Schema numbers alone do not define
a compatible upgrade sequence.

The registry reads complete schema 16 or 17 state and projects older
unqualified names into `QSYS` with object identity. A cold candidate requires
no starting, running, held-running or ending claims and no unacknowledged
interrupted attempt. Also prove that the owner is offline. A valid state
file on its own cannot establish quiescence.

[Joint validation](../../libl400/src/scheduler/registry/cohort.rs) covers
scheduler state, executor sessions, pool memberships and catalog sidecars.
Check directory identity, queue/subsystem links, job descriptions, classes
and routing as one set. Reject duplicate keys, changed preimages, unknown
versions and missing dependencies. A validated proposal preserves untouched
documents. It conveys no authority to select or install a new live registry.
Installed conversion, safe reclamation and general dynamic pool sizing
require separate acceptance.

## Checks

Run `cargo test -p l400 --locked scheduler::`. Under `scripts/test/`, use
`test_job_registry_cold.py`, `test_job_registry_catalog.py` and
`test_job_registry_package.py` for offline validation. Use
`test_runtime_batch_deadlines.py`, `test_job_dispatch_aging.py`,
`test_job_run_priority.py`, `test_profile_resource_budget.py`,
`test_batch_history_pages.py` and `test_cgroup_isolation.py` for operational
boundaries. The installed jobs probe and [application](orders.md) supply
evidence of execution on a particular image.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
