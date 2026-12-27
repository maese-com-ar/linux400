# Architecture

**Waimanu Linux® distribution**

Start with the [project status](../PROJECT.md) and [platform requirements](../KERNEL.md).
These guides describe contracts at implementation boundaries. Paths in code
spans are relative to the repository root unless they start with `/`. Commands
assume that root as the working directory.

| Question | Guide |
| --- | --- |
| Who owns a request, and where is authority checked? | [Runtime, terminal and catalog](runtime.md) |
| What does a protected installation actually enforce? | [Kernel policy and platform status](kernel-policy.md) |
| How do SQL and record operations share state? | [Files, transactions and journals](data.md) |
| How does a job get admitted, stopped or retained? | [Jobs, scheduling and pools](jobs.md) |
| Where do operator decisions and program output survive? | [Messages, data queues, areas and spool](messaging.md) |
| How does a source member become a program? | [Source tools and native languages](languages.md) |
| What bytes and fields may a program exchange? | [Record, display and printer formats](D07AL-prtf-layout.md) |
| How do modules bind and share the caller's resources? | [Service programs and call boundaries](services.md) |
| Which checks exercise the complete application? | [Order entry and close](orders.md) |
| How do maintenance and migration affect recovery? | [Maintenance, upgrade and rollback](D13G-upgrade.md) |
| What proves a candidate works on both installed profiles? | [Installed qualification](installed-capacity.md) |

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
