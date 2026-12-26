# Linux/400 continuous integration

[Oracle CI](../../.github/workflows/oracle-ci.yml) runs the native ARM64
build and tests on `oracle-maese`. It accepts pushes to the active work
branch and all three permanent branches. Internal pull requests follow
`wip/cloud-f05-writers-2026-10-08` → `develop` → `testing` → `main`.

Check [runner requirements and evidence](qualification.md) before merging.
The [x86_64 release builds](../DEVELOPMENT.md#build-a-candidate) run on a
separate workstation. Publication follows the [branch policy](../BRANCHES.md).
