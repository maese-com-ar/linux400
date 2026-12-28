# Continuous integration

**Waimanu Linux® distribution**

[Oracle CI](../../.github/workflows/oracle-ci.yml) requires a private repository
and an approved maintainer push. The public repository skips these jobs.
A skipped job provides no build evidence. The self-hosted runner stays
isolated from public contributions.
The separate [channel workflow](publication.md) handles trusted branch
merges and new version tags. Project workflows do not run for pull
requests, reviews or comments. GitHub code scanning is a separate service. Promotion follows
`wip/cloud-f05-writers-2026-10-08` → `develop` → `testing` → `main`.

Check the [approved tree and merge parents](Runner-qualification.md) before merging.
For the public alpha.3 delivery the maintainer authorized independent,
offline ARM64 validation of the exact revisions. Record the commit, tree,
platform, test logs and site hash separately. Do not represent a manual
run as an Actions result or use it to obtain a website publishing token.
The [x86_64 release builds](../DEVELOPMENT.md#build-a-candidate) run on a
separate workstation. Publication follows the [branch policy](../BRANCHES.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
