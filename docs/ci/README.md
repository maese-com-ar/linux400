# Linux/400 continuous integration

The [workflow files](../../.github/workflows/) define the checks below.
For results, inspect the run and artifacts for the exact commit.

| Event | Workflow and scope |
| --- | --- |
| Push to `develop` | [Development](../../.github/workflows/develop-ci.yml) runs formatting, lint, tests, userspace packaging, smoke checks and an optional eBPF build. |
| Pull request targeting `testing` or `main` | [Pull request](../../.github/workflows/pr-ci.yml) runs tests and terminal checks before building an ISO and testing two live guest scenarios. |
| Push to `testing` or `main` | [Packaging](../../.github/workflows/branch-packaging.yml) uploads one unstable or versioned ISO artifact for 30 days. |
| Manual dispatch | [ARM64 checks](../../.github/workflows/setup-branch-protection.yml) restrict each job to a specific repository, branch, actor, confirmation and commit. |
| Matching issue or review comment | [Comment automation](../../.github/workflows/opencode.yml) handles requests separately from CI checks. |

See [qualification procedures](qualification.md) for local tests, evidence and
runner requirements. The [automatic ARM64 proposal](proposals/oracle-auto-ci.yml)
is outside the workflow directory and cannot trigger a run.
See [branch policy](../BRANCHES.md) before publishing changes.
