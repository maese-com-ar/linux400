# Linux/400 development checkpoint

Recorded on 2026-12-26 UTC. The [project status](../PROJECT.md) distinguishes
the installed candidate from subsequent changes. Verify live jobs before
allocating a VM. A log entry showing a start is insufficient to claim a pass.

## Continue the installed review

1. Check the isolated RC18 queue. At this checkpoint Full was running the
   86,400-second series and Degraded was scheduled next. This host can
   run one reference VM at a time. Preserve the first attempt and keep
   physical installation disks untouched during technical qualification.
2. Inspect `RESULT.json`, the guest log, independent replay and the per-round
   report for each profile. Compare against [RC18](calificacion-rc18.md).
   Review `final/revision.json` and `final/incidents.json` before accepting
   either run. Restart an interrupted series for its full duration.
3. Keep the new candidate separate. Its queued rebuild uses the frozen
   source `468b896590fd`. The queue waits for a completed RC18 review without
   load incidents. Rebuild both profiles, then repeat installation, recovery,
   upgrade, rollback and reference load. A later documentation commit does
   not change an already frozen build or its packaged manuals.
4. Complete independent [operator exercises](gates/exercises.md), resolve
   dependency constraints and review license declarations. Record explicit
   decisions before preparing a signed handover. No publication is implied.

### Local laboratory paths

These paths describe a single workstation. Use the [build procedure](../DEVELOPMENT.md)
and [review commands](gates/qualification.md) to create fresh evidence elsewhere.

| Unit | Relative evidence path under `target/l400-dec24/` |
| --- | --- |
| `linux400-rc18-8hdfhsya-accept` | `accept18.8HDfhsyA/queue.log` and `accept18.8HDfhsyA/baseline/revision.json` |
| `linux400-ptf-468b8965` | `ptf.R6OcEju2/run.log`, then `build.exit` and `qualification/queue.log` in that directory |

## Maintenance changes

The maintenance station supports [GitHub Releases](../PTF_FORMAT.md#github-releases),
local copy and mutual TLS. Distribution requires an independent digest and
signer policy. The absolute file size limit is 2,000,000,000 bytes. Installed
packages have a stricter 64 MiB limit. The installer asks only for local
credentials. Legacy save-file helpers reject unsupported destinations before
writing.

The source checks covered 180 Python tests, 26 signature checks, 9 Rust
creator tests, 66 backup tests and 446 terminal tests. The GitHub tests
used signed fixtures with a simulated remote. They did not publish a release.

The [dependency audit](../DEPENDENCIES.md) identified 29 transitive versions
held by parent requirements. Update those consumers or adapt the affected
interfaces and repeat the relevant gates. See [history](history.md) for
older investigations and original evidence.

## Application library recovery

On 2026-12-26 the local PostgreSQL 19 matrix passed 461 checks with no
blocked cases. The application drill restored 14 objects, including a program
and data file with the same name. It checked six damaged envelopes, rebuilt
a program from its restored source and module, and resolved a service through
the original binding directory. A separate disposable cluster exercised
aborted and committed votes, interrupted publication, a changed staged menu
and two restarts. All 26 local checks passed, including menu inspection
within an open transaction. See [selective saves](../BACKUP_RESTORE.md).

Use a private build of the runtime, bootstrap, CL and C compilers, and
the runtime library in the same directory. Run as an ordinary user.

```sh
python3 -B scripts/test/test_application_restore_local.py \
  --bin-dir target/debug --postgres-bin-dir "$PG_BIN" \
  --evidence target/restore-application.json
```

Repeat this drill on each installed profile. The local fixture uses the
original account and boot. It does not establish recovery after media loss
or recovery to an arbitrary journal position.
