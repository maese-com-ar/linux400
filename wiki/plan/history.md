# Documentation history

**Waimanu Linux® distribution**

The consolidated guides describe current behavior, required outcomes and
measured results separately. Earlier work logs are historical evidence.
Do not use their commands, branch maps, package versions or pass counts as
instructions for a new release.

## Recover the original record

The last revision before consolidation was
`468b896590fde93e0813828db13101c506d9a5de`. Its `docs` tree is
`924861f9ac81e95e933d5c4df3ce6b0e8c2fbadd`. A clone with that history
can inspect every original guide, dated experiment and raw report without
changing the working tree.

```sh
revision=468b896590fde93e0813828db13101c506d9a5de
git rev-parse "$revision:docs"
git ls-tree -r "$revision" -- docs/plan docs/architecture
git show "$revision:docs/plan/resume.md"
```

The [evidence index](../../scripts/dev/documentation-history.tsv) records the Git object ID and SHA-256 of
each of the 89 JSON reports and two tabular inventories from the earlier
plan. Topic labels describe the experiments. To check a record, copy its
`git_blob` value to `BLOB`, run `git cat-file blob "$BLOB" | sha256sum` and
compare the result with the last column. A shallow clone needs the original
revision or a [verified bundle](../BRANCHES.md) for this operation.

## Where to continue

| Earlier material | Current reference |
| --- | --- |
| Baseline, integration cuts, work packages, issue lists and progress logs | [Milestones](implementation_plan.md), [checkpoint](resume.md) and [verification](verification_matrix.md) |
| Object, lifecycle, compiler, storage, scheduler and application decisions | [Architecture by subsystem](../architecture/Architecture.md) |
| Release rehearsals, recovery measurements and user exercises | [RC18 report](rc18-qualification.md) and [acceptance procedure](gates/Acceptance.md) |
| Package audits, optional backends, native SDKs and media inputs | [Dependency record](../DEPENDENCIES.md) and [build guide](../DEVELOPMENT.md) |
| CI experiments and runner controls | [CI qualification](../ci/Runner-qualification.md) |
| Client inventories and compatibility research | [Deferred features](implementation_plan.md#deferred-clients) |

Preserve original logs and signatures with their source and media identifiers.
Translating or editing a raw measurement would change its digest.

## Earlier architecture evidence

For original test receipts and rejected runs, inspect these paths under
`docs/architecture/` in the pre-consolidation tree. They identify the precise historical
builds and environments for comparisons.

| Evidence | Original documents |
| --- | --- |
| Data queue bounds, message definitions and restore | D05BF through D05BN |
| Source publication and compiler packaging | D07I, D07O, D07P, D07CJ, D07CL and D07CN |
| Controlled ending and private process observations | `cl-controlled-stop-review-20261031.md` and `cl-native-control.md` |
| Application concurrency, transaction cuts and restart | D11F, D11M, D11N and D11P |
| Package format, integrity and staging | D13A through D13F |

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
