# Installed qualification

**Waimanu Linux® distribution**

Qualify Full and Degraded independently from a clean checkout of the same
commit and version. Preserve both original output directories and the exact
test revision. A different ISO requires a new evidence set. The
[acceptance gates](../plan/gates/Acceptance.md) define the complete review.

## Build and installation inputs

1. Run the [dependency audit](../DEPENDENCIES.md) with `--check-locks`,
   `--berkeleydb`, `--media-tools` and `--alpine-cache "$L400_APK_CACHE"`
   against the final inputs. Keep the report, time and an independently
   stored SHA-256. Preserve unresolved restrictions explicitly.
2. Use [the RC builder](../../scripts/build/build_release_rc.sh) once per
   profile with fresh output, `RUN_E2E_INSTALL=1` and `L400_RELEASE_GATE=all`.
   Supply the verified media tools, package cache and native RPG package
   with its build receipt. Retain `rc-evidence/<version>`, archive checksums,
   component inventory, live transcripts, both disk boots, installed kernel
   or application observations and the original guest disk.
3. Match the actual QEMU binary and both OVMF files throughout installation,
   recovery and [upgrade](D13G-upgrade.md). Check remote terminal sessions,
   order console, system recovery and maintenance. The live database demo
   belongs to Degraded. Check Full kernel policy independently.

## N03–N05 load and latency

[The load harness](../../scripts/test/test_installed_capacity.py) takes an
unprivileged x86-64 KVM snapshot of the self-contained 16 GiB installed
disk. It uses four virtual CPUs, 8 GiB RAM, no network, no shared folders
and no host disks. Keep at least 10 GiB free on the SSD for each run.
Confirm non-rotational storage for the original disk and the temporary
snapshot. If the host can support only one such guest, run the profiles
in sequence without competing builds.

Use a fresh evidence directory for every measurement. In the example,
`ISO` is the original file, `RC` is the matching `rc-evidence/<version>`
directory and `CAP` is an unused path.

```sh
set -- --iso "$ISO" --install "$RC/install-qemu" \
  --evidence-dir "$CAP" --seconds 86400
python3 -B scripts/test/test_installed_capacity.py "$@"
python3 -B scripts/test/test_installed_capacity.py "$@" --verify-only
python3 -B scripts/test/capacity_report.py "$@"
```

A separate 600-second baseline can exercise N03 and N04. Use `--seconds 0`
for the initial peak. `--quick` reduces the data to 4,000 records and 20
outputs and exercises only the protocol. Neither partial runs nor combined
short runs demonstrate 24 continuous hours.

| Criterion | Required observations |
| --- | --- |
| N03 data and concurrency | Four PFs with 250,000 records each, 1,000 spool files across 20 queues, 18 service sessions, two local PTYs at 80×24 and 132×27 and ten active C batch workers. Verify identities, counts, sums, job results and persistent effects across restart. |
| N04 responsiveness | Per-operation p95 at most 100 ms for local echo and navigation on both geometries and 1,000 ms for indexed queries and listings. Use rank `ceil(0.95 × n)` over the full series. |
| N05 stability | At least 86,400 seconds after preparation per profile. Renew sessions and batches hourly while the service stays active. Check transaction isolation and one rollback per four transactions. |

The [guest probe](../../scripts/test/installed_capacity_probe.py) measures
terminal state completion. Each round also supplies 18 indexed reads and
18 listings of a 50-file queue. A round with 18 samples has its maximum as
p95. The [round report](../../scripts/test/capacity_report.py) exposes
outliers and does not replace the full-series decision. Report SSH timings
from the isolated terminal-pair exercise separately because they use a
different link and workload.

For N05 inspect the following conditions in the reconstructed witness.

- Samples must span at least 85,980 seconds. Require eight or more in each
  of 24 hours and no gap over 420 seconds. Check at least 24 rounds,
  240 resource samples and 2,880 transactions.
- Require one service process, 512 MiB or more available RAM and at least
  512 MiB free on each data and catalog volume.
- Investigate hourly median RSS growth over 64 MiB from first to last, or
  over 16 MiB across six strictly increasing consecutive medians. Review
  sustained growth even below those triggers, including retained jobs,
  database logs, journals and spool.

Preserve `guest.log` and `RESULT.json`. Verification reconstructs the
measurement layer from the checked ISO, test code, plan and guest identity.
It compares the kernel, initramfs, boot parameters, emulator and original
disk digest. Missing observations or an unconfirmed SSD leave the relevant
gate open. Preserve anomalous runs alongside any repetition.

## N06 loss and independent recovery

Use [the recovery procedure](../BACKUP_RESTORE.md) and a new isolated
`--recovery-reference` run per profile. The test requires KVM, four CPUs,
8 GiB anonymous guest memory and at least 40 GiB free at start. Use a
private work directory and leave `L400_TEST_FILE_RAM` unset. The virtual
system disk is 48 GiB and the backup medium 32 GiB.

```sh
set -- --iso "$ISO" --iso-sha256 "$SHA" --source-commit "$COMMIT" \
  --accel kvm --require-kernel --recovery-reference --work-dir "$DR"
python3 -B scripts/test/test_ci_iso_install.py "$@"
python3 -B scripts/test/test_ci_iso_install.py "$@" --verify-only
```

Omit `--require-kernel` only for Degraded. The
[reference verifier](../../scripts/test/recovery_reference.py) checks
163,840 records totaling 10 GiB, journal count, content digest and distinct
machine identities. The source must exist at capture and be absent at loss
and verification. Compare the last recovered commit with loss for an RPO
of at most 15 minutes and loss with verified recovery for an RTO of at most
60 minutes. Preserve monotonic and wall-clock evidence. A small restore
exercise or a successful upgrade does not meet this criterion.

## Independent review

[Candidate review](../../scripts/test/candidate_review.py) joins the two RC
directories, `--dependency-audit` report and digest, and separate
`--upgrade-<profile>`, `--reference-<profile>` and `--capacity-<profile>`
inputs. For a baseline use `--baseline-<profile> DIRECTORY SECONDS` instead
of the full measurement. Supply the original upgrade ISO, its verified
hash and source commit with each transition.

Inspect `pending` in the report. A valid report with open gates returns 1.
Invalid evidence returns 2. Keep missing licenses, unverified tools and
dependency adaptations open until addressed. A successful consistency
check alone grants no authorization to publish or install.

[The workday review](../../scripts/test/workday_review.py) requires at
least three independent, experienced participants per profile covering
operations, security and programming. Preserve 11 tasks and five incident
exercises per profile, 32 de-identified evidence files in all. Record
completion, recognition, shell use, help, time, steps and errors. Require
completion and recognition without a shell and at least 90% autonomy per
profile. A generated worksheet only prepares the sessions. Keep N07 open
until participants supply their actual observations.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
