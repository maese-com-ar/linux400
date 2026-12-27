# Continuous integration

**Waimanu Linux® distribution**

[Oracle CI](../../.github/workflows/oracle-ci.yml) runs the native ARM64
build and tests on `oracle-maese` only for pushes by `andrescastiglia`.
Pull requests, reviews and comments start no workflows. Promotion follows
`wip/cloud-f05-writers-2026-10-08` → `develop` → `testing` → `main`.

Check the [approved tree and merge parents](qualification.md) before merging.
Require a successful push run on each destination before advancing.
The [x86_64 release builds](../DEVELOPMENT.md#build-a-candidate) run on a
separate workstation. Publication follows the [branch policy](../BRANCHES.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
