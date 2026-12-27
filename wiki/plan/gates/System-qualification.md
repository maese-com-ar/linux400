# Candidate qualification

**Waimanu Linux® distribution**

Start after the [release builds](../../DEVELOPMENT.md). Use the candidate's
checkout for the commands below. Record the exact test revision if a later
verifier is required. Recheck historical evidence with the matching scripts.
Run one reference VM at a time, without competing builds.

## Preserve the inputs

- Keep both original output trees and their `rc-evidence/<version>` directories
  at the recorded absolute paths. Use `FULL` and `DEGRADED` for those directories.
  Both must record the same version and source commit, different ISO digests
  and successful installation tests. Archive the development checks separately.
- Check `SHA256SUMS`, `artifacts/components.json`, the original ISO,
  `install-qemu/guest.qcow2`, installation logs and both IPLs. Keep the
  [guest check inventory](../../../scripts/test/fixtures/installed_checks.json)
  under independent review. Never regenerate it from the run under evaluation.
- Keep `live` for both profiles and `live-postgres` for degraded only.
  Preserve `installed-kernel` for full and `installed-orders` for degraded.
  The reviewer compares media, source, emulator, firmware, boot arguments,
  job identities and terminal redraws. Keep the original serial streams,
  including rejected commands and failed attempts.
- Verify the source and ISO hashes independently of the test output.
  Reuse the recorded QEMU binary and both firmware images. Use private,
  separate destinations for each new run. Keep the first failure intact.

## Test each installed profile

Use an unprivileged KVM account. In Bash, set `RC` to the profile's evidence
directory, `ISO` to its original ISO, `SHA256` to its trusted digest and
`COMMIT` to the full source commit. Use new absolute paths for `CAP`, `DR` and
`UP`. Save each command's status. Stop and investigate a failed verification.

### Degraded application

For degraded, check the console grant and revocation for NEWOPER and the
container test. When the installed snapshot result already exists, run only
the verification command. Otherwise test the original installation on a
private snapshot and then verify it.

```sh
set -- --degraded-orders --iso "$ISO" --install "$DEGRADED/install-qemu" \
  --evidence-dir "$DEGRADED/installed-degraded"
python3 -B scripts/test/test_installed_capacity.py "$@"
python3 -B scripts/test/test_installed_capacity.py "$@" --verify-only
```

The snapshot checks application behavior, persistence on ext4 and service
diagnostics without the loader or per-job cgroups. The report records
`application_snapshot` only when available. Its runtime contributes no load
samples.

### Capacity and latency

Reserve 4 vCPUs, 8 GiB of guest memory and at least 10 GiB free on SSD.
Use a private snapshot of the installed 16 GiB disk. Run 24 continuous hours
**per profile** after preparation. The last two commands recheck saved
evidence without booting another VM.

```sh
set -- --iso "$ISO" --install "$RC/install-qemu" --evidence-dir "$CAP" --seconds 86400
python3 -B scripts/test/test_installed_capacity.py "$@"
python3 -B scripts/test/test_installed_capacity.py "$@" --verify-only
python3 -B scripts/test/capacity_report.py "$@"
```

Check one million records, 1,000 spool files, 18 service sessions, two
terminals and ten batch jobs. Local p95 limits are 100 ms for echo and
navigation at both sizes and 1,000 ms for indexed queries and listings.
Review per-round variation, SSD evidence, resource trends and restart
integrity. Keep SSH timings separate for each IPL and terminal size.

For a short run using the full dataset, replace `--capacity-full "$CAP_FULL"`
in the review below with `--baseline-full "$CAP_FULL" 600`, using the actual
requested duration from 0 to 86,399 seconds. Apply the same rule to degraded.
A baseline leaves N05 pending. A `--quick` run only exercises the protocol.

### Recovery and upgrade

Follow the [10 GiB media loss drill](../../BACKUP_RESTORE.md#10-gib-media-loss-drill)
in addition to the installation's functional recovery test. For both commands
below set `kernel=(--require-kernel)` for full or `kernel=()` for degraded.

```bash
set -- --accel kvm "${kernel[@]}" --recovery-reference --iso "$ISO" \
  --iso-sha256 "$SHA256" --source-commit "$COMMIT" --work-dir "$DR"
python3 -B scripts/test/test_ci_iso_install.py "$@"
python3 -B scripts/test/test_ci_iso_install.py "$@" --verify-only
```

Check the recovered data and journal, RPO ≤ 900 seconds and RTO ≤ 3,600
seconds. Use a separate installation to test upgrade and rollback. Set
`OLD`, `OLD_SHA` and `OLD_COMMIT` from a trusted inventory of a supported
earlier ISO of the same profile.

```bash
set -- --accel kvm "${kernel[@]}" --iso "$OLD" --iso-sha256 "$OLD_SHA" \
  --source-commit "$OLD_COMMIT" --upgrade-iso "$ISO" --upgrade-sha256 "$SHA256" \
  --upgrade-commit "$COMMIT" --work-dir "$UP"
python3 -B scripts/test/test_ci_iso_install.py "$@"
python3 -B scripts/test/test_ci_iso_install.py "$@" --verify-only
```

Check the two boots of the updated disk, catalog levels, ORDAPP state and
independent rollback. Keep the original disk disconnected while testing
the replacement. Run PTF interruption and rollback tests separately.

## Generate the review

Use the profile suffixes `_FULL` and `_DEGRADED` for each run's `CAP`, `DR`,
`UP` and `OLD`. Here `SHA_FULL` and `COMMIT_FULL` identify the **previous**
full ISO, with the same convention for degraded. Use the complete
[dependency audit](../../DEPENDENCIES.md) with lock, media, native and optional
database checks in `DEPS` and its independently saved digest in `DEPS_SHA`.
Set `QA` to an existing private directory outside the distribution tree.
Use distinct new filenames. Keep the following arguments in the same shell.

```sh
umask 077
set -- --full "$FULL" --degraded "$DEGRADED" \
  --dependency-audit "$DEPS" "$DEPS_SHA" \
  --upgrade-full "$UP_FULL" "$OLD_FULL" "$SHA_FULL" "$COMMIT_FULL" \
  --upgrade-degraded "$UP_DEGRADED" "$OLD_DEGRADED" "$SHA_DEGRADED" "$COMMIT_DEGRADED" \
  --capacity-full "$CAP_FULL" --capacity-degraded "$CAP_DEGRADED" \
  --reference-full "$DR_FULL" --reference-degraded "$DR_DEGRADED"
python3 -B scripts/test/candidate_review.py "$@" --template "$QA/blank.json" \
  --operator-notes "$QA/draft.md" --report "$QA/review.json" --worksheet "$QA/workday.html"
```

Expect exit 1 while N07 is pending. For preparation alone, supply just
`--full`, `--degraded` and the desired output options. The report lists
missing measurements. Use the [exercise guide](exercises.md) with the
offline worksheet. The operator draft binds the exact JSON bytes. Preserve
each report without reformatting it.

## Verify the user record

Set `FORM` to the completed export and `FILES` to the private directory
containing the 32 sanitized exercise files. Use the same review arguments
as above. Create the bound record once, preserving the original export.

```sh
python3 -B scripts/test/workday_review.py --form "$FORM" --files "$FILES" \
  --output "$QA/bound.json"
python3 -B scripts/test/candidate_review.py "$@" \
  --workday "$QA/bound.json" --workday-files "$FILES" \
  --operator-notes "$QA/operator.md" --report "$QA/final-review.json"
```

The first command fills only empty digests and rejects conflicting hashes,
incomplete answers or existing output. The second checks the commit, both
media, the record and each evidence file. Review repeated file contents with
the participants. Omitting the evidence directory or failing the assessment
leaves N07 pending. A missing or mismatched file in a supplied directory
invalidates the review.
QA must verify the work, experience and independence of the participants.

## Interpret the result

For `candidate_review.py`, exit 2 signals invalid inputs. Exit 1 means
`pending` still contains controls. Check missing live evidence (A01), upgrade
and rollback (A10), load (N03–N05), recovery (N06), users (N07), inventory,
tools and dependency exceptions (N08) and license declarations (F13).
Modified or inconsistent evidence can invalidate the entire review.

Exit 0 establishes evidence consistency only. Obtain the independent
decisions required by the [matrix](../verification_matrix.md). Complete
the [operator notes](operator-handover.md) against the final report and
retain each `archive_manifest_sha256` for [offline delivery](../../HANDOVER.md).

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
