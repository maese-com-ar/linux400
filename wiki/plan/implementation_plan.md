# Development plan

**Waimanu Linux® distribution**

The first delivery is an installed multiuser system. The same revision must
support the complete order workflow, application development and system
recovery on Full and Degraded. Development builds provide component evidence.
Review [current results](../PROJECT.md) and [open work](resume.md) before
scheduling another run.

## Scope and method

The [requirements](requirements.md) define the outcomes. The
[verification matrix](verification_matrix.md) assigns a technical owner,
test and evidence to each one. Keep the source revision, tool versions,
media identities, first failure and any rerun. Compare an interrupted
operation with the last committed state before retrying. A feature is
complete only when its positive, rejection and recovery cases have been
reviewed in the applicable environments.

## Milestones

| ID | Depends on | Owner | Exit evidence |
| --- | --- | --- | --- |
| H0 · Source baseline | Initial inventory | Engineering and QA | Restore the committed source independently. Match locks, third-party inputs, platform contracts and command metadata. |
| H1 · Catalog and authority | H0 | Runtime and security | Use two users, a group and three libraries. Verify typed lookup, ownership, temporary scope, revocation and restart. |
| H2 · Work management | H1 | Runtime and operations | Show queue selection, priorities, holds, wait expiry, replies and history. Crash and reopen without duplicating work. |
| H3 · Data integrity | H1, H2 | Data and QA | Run two writers and an observer. Compare SQL and record reads, exact amounts, journals and rollback after injected failures. |
| H4 · Development | H1–H3 | Toolchain and terminal | Edit, compile, link, debug and call the documented languages and formats. Keep a valid program intact on failure. |
| H5 · Order application | H2–H4 | Applications and QA | Build ORDAPP from sources, take concurrent orders, handle cancellation and low stock, close the day and check private output. |
| H6 · Terminal | H1–H5 | User experience | Exercise console and SSH at both geometries. Check keyboard help, cancellation, error navigation, denial and session isolation. |
| H7 · Recovery | H3, H5, H6 | Operations | Restore objects and libraries, survive media loss, apply and remove a signed patch, interrupt a change and verify recovery. |
| H8 · Kernel | H1–H3 | Platform and security | Check the effective Full policy, negative access and lost protection. Verify the visible limitations of Degraded. |
| H9 · Media | H4–H8 | Release engineering | Build both profiles from the same commit. Boot UEFI, install on blank virtual disks, restart twice, upgrade and roll back. |
| H10 · Acceptance | H0–H9 | Independent QA and users | Complete the reference workload, stability, disaster recovery and both operator sessions per profile. Resolve all defects or keep the gate open. |
| H11 · Distribution | H10 | Release and operations | Verify provenance, notices, support, known limits, rollback and the independent offline handover. Record the owner's release decision. |

## Review sequence

The H milestones organize work by dependency. The F phases identify the
review packages. A G decision records acceptance of the corresponding
package. Review them in order, carrying forward the evidence for each decision.

| Phase | Gate | Decision and reviewer |
| --- | --- | --- |
| F00 | G00 | Engineering and QA can reproduce the starting inventory. |
| F01 | G01 | Product and experienced operators agree on scope and expected workflows. |
| F02 | G02 | Architecture, data, security and platform owners have reviewed technical risks. |
| F03 | G03 | Engineering and QA have specified the interfaces and test plan. |
| F04 | G04 | Runtime and security reviewers verify the catalog, authorization and commands. |
| F05 | G05 | Operations verifies concurrent jobs, messages, queues and output. |
| F06 | G06 | Data and QA reviewers verify transaction behavior and recovery. |
| F07 | G07 | Developers and users complete the source, build and application workflows. |
| F08 | G08 | Operators perform daily administration through the console. |
| F09 | G09 | Data and operations reviewers reproduce backup, maintenance and recovery. |
| F10 | G10 | Platform reviewers verify installation, restart, upgrade and rescue. |
| F11 | G11 | Independent QA checks capacity, latency, stability and recovery objectives. |
| F12 | G12 | Product and operators review independent [user exercises](gates/exercises.md). |
| F13 | G13 | Release and operations owners check notices, provenance, support and handover. |

A changed commit or ISO creates a different candidate. Retain older results
under their own identifiers. A change to the verifier also requires a new
review identifying that verifier. Do not transfer results across profiles,
substitute a short run for a long one, or treat a blank worksheet as approval.
Follow the [qualification procedure](gates/System-qualification.md) for repeatable
commands and [branch policy](../BRANCHES.md) for publication authority.

## Deferred clients

These objectives are outside the first acceptance decision. Preserve them
for separate feasibility and authorization reviews.

| ID | Goal | Evidence required before claiming support |
| --- | --- | --- |
| R16 / A12 | Full external editor integration | Pin the client version, inventory its real commands, remote files, source members, custom editors, credentials, diagnostics and build actions. Run each supported path with independent users and revoked rights. |
| R17 / A13 | Native TCP terminal client interoperability | Repeat the [local experiment](../DEVELOPMENT.md#local-tn5250-experiment) at both sizes. Review remote authentication, encrypted transport, character sets, program dialogs and session recovery independently before enabling network clients. |

Keep separate test matrices and implementation decisions for these clients.
The [historical index](history.md) preserves their original inventory and
research along with previous development records.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
