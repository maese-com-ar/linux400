# Acceptance requirements

**Waimanu Linux® distribution**

R01–R15, N01–N08 and the A01–A11 exercises are required for the first
delivery. This is a specification. See the [verification matrix](verification_matrix.md)
for evidence and the [project report](../PROJECT.md) for measured results.

## Test environment

Use synthetic data and a clean installation of each profile from the same
source commit. Record the profile, ISO SHA-256, role, steps, keystrokes,
help requested, shell use, elapsed time, result and evidence reference.
Exclude secrets, personal identifiers, sensitive SQL and private output.

Exercise the local console and two independent SSH sessions at 80×24 and
132×27. Check F1 help, F4 prompting, F5 refresh where available, F12
cancellation, cursor position on return and denial messages. Verify that
local-only administration is refused remotely.

## Functional outcomes

| ID | Required behavior | Rejection or recovery exercise | Cases |
| --- | --- | --- | --- |
| R01 | Authenticate, identify the job, navigate menus and rows, obtain help, cancel and sign off. | Disconnect and reject an invalid identity, profile or channel without alternate access. | A01, A03, A11 |
| R02 | Resolve type, library, name and member, use library lists and the current library, inspect dependencies and isolate temporary objects. | Reject an unauthorized first match without selecting a later object of the same name. | A02, A03 |
| R03 | Create users and groups, assign ownership, public and private rights, group rights, lists and special authorities. Audit actor and outcome. | Revoke during two active sessions and with an open descriptor. Reject impersonation. | A02, A08 |
| R04 | Share validation, defaults, parameters, help and messages between the line, program and prompt. | Reject duplicate and malformed parameters before any effect. Check the diagnostic and escape. | A03, A06 |
| R05 | Identify jobs, queues, classes, descriptions, limits, priority, subsystem, status and history. | Hold, release and end jobs. After restart distinguish pending work from effects whose outcomes are uncertain. | A05, A06 |
| R06 | Send and answer messages, use data areas and queues, respect wait limits. | Reject duplicate or unauthorized replies. An expired wait leaves the next record available. | A05, A06 |
| R07 | Use SQL and record operations over the same files, members, keys, locks, journal and transaction. | Reject duplicate keys and overflow. Interrupt writes and confirm rollback, reopening and prior commits. | A04, A09 |
| R08 | Create, edit, compile and debug members. Reach a failing source line from a diagnostic. | Reject a stale source, signature, module or identity before publication or execution. | A03 |
| R09 | Use CL, RPG, COBOL, C and SQL in the order flow while retaining the caller's job. | Reject unsupported constructs, link failures, mismatched arguments and expired resources. | A03, A04 |
| R10 | Edit display forms and subfiles, validate fields and generate paginated reports with totals. | Cancel without saving. Reject obsolete formats and screen sequences. | A04, A07 |
| R11 | Inspect, hold, move, release, export and print output. Manage writer state and retention. | Reject private access and early deletion. Reconcile uncertain delivery without a duplicate. | A05, A07 |
| R12 | Inspect resources, storage, values, network, services and events. Confirm changes and shut down locally. | Detect low capacity, stale revisions and unconfirmed network changes. Recover prior networking at restart. | A01, A05, A11 |
| R13 | Save under controlled load, verify integrity and restore objects, libraries and the system to another machine. | Reject altered copies, incompatible identities and occupied targets. Demonstrate authorized remapping and journal recovery. | A09 |
| R14 | Check origin, signatures, requirements, inventory and migration. Confirm maintenance after restart. | Reject the wrong key or version. Interrupt each change and recover or roll back with verified data and inventory. | A10 |
| R15 | Build from identified sources, install on blank media, upgrade, start services and operate without a checkout. | Loss of a required capability invalidates Full status. Provide a diagnosis and recovery action. | A01, A10, A11 |

## Language and application tests

Use cataloged source members. Record the location and explanation for a
rejected construct in each language. The following are acceptance targets.
The [compiler guide](../architecture/languages.md) describes implemented subsets.

- **CL** covers typed parameters, expressions, conditions, loops, procedures,
  commands, calls, error monitoring, messages, batch, files, areas and queues.
- **RPG** covers free form, the documented fixed subset, structures,
  indicators, procedures, decimal arithmetic, keyed and sequential reads,
  writes, updates, deletion, display, printing and embedded SQL.
- **COBOL** covers Data Division records, exact decimals, flow control, calls,
  sequential and indexed access, formats and embedded SQL through GnuCOBOL.
- **C** uses the runtime headers and ABI. Check calls across languages,
  parameters, authority, messages and compilation diagnostics.
- **SQL** covers schema and data changes, constraints, joins, filters, ordering,
  aggregates, parameters, cursors and transactions. Compare money values to
  record access without floating-point rounding.
- **Formats and linking** cover physical and logical files, selection,
  duplicate and composite keys, display fields, keys, indicators, subfiles,
  printer pages and totals. Verify imports, modules, programs, service
  bindings and resource lifetime after success, error and cancellation.

For the concurrency case, find customer `C1` through a logical file. Start
with 100 units of `TAPE` at 0.10. Two operators order 7 and 5 units. Expect
0.70 and 0.50, two movements and 88 units left in either commit order. Retry
with a duplicate key, an interruption between header, detail and stock, and
revocation before commit. The confirmed balances, movements and orders must
remain intact. Check revision, close and paginated output separately. The
console walkthrough may use different quantities.

## Nonfunctional criteria

| ID | Pass condition |
| --- | --- |
| N01 | No lost confirmed commits or partial changes after a service failure within the durability contract. Include synchronization failures, storage errors and restart. |
| N02 | Zero unauthorized operations in the access matrix. Compare permissions, audit events and revocation. Logs and support files exclude secrets. The host administrator is trusted. |
| N03 | On x86_64 KVM with four vCPUs, 8 GiB RAM and SSD storage, demonstrate 20 concurrent sessions, 10 batch jobs, 1,000,000 records and 1,000 outputs. Preserve the inventory. |
| N04 | Under N03, local p95 is at most 100 ms for echo and navigation and 1,000 ms for indexed queries and listings. Report SSH separately. Check progress and cancellation of long operations. |
| N05 | After N03 setup, run 86,400 uninterrupted seconds of mixed load per profile. Verify integrity, exactly one effect per operation, progress and bounded resource growth using the [capacity protocol](../architecture/installed-capacity.md). |
| N06 | Recover 10 GiB after media loss on another machine with RPO at most 900 seconds and RTO at most 3,600 seconds. Compare every record, journal, last commit and boot. Service crashes remain subject to N01. |
| N07 | For each profile, at least three independent, experienced operators must cover operations, security and programming. All tasks must be completed and recognized without a shell. At least 90% must be completed without developer help. Built-in help is allowed. |
| N08 | Trace each requirement to responsibility, decisions, reproducible tests, versions, provenance, upgrade and recovery of the supported prior contract. |

Qualify Full and Degraded independently. Development results only cover the
tested component. The [plan](implementation_plan.md) records deferred clients
and distribution decisions.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
