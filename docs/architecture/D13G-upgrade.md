# Maintenance, upgrade and rollback

**Waimanu Linux® distribution**

Choose the procedure by what changes. A PTF replaces a bounded set of
inventoried files within a release. `UPDSYS` migrates a specific command and
database catalog pair on a spare disk. `RSTSYS` restores a complete saved
system. Start with the [operator procedures](../BACKUP_RESTORE.md) and
[PTF format](../PTF_FORMAT.md).

## From source files to a reviewed PTF

1. [The creator](../../l400-ptf-create/src/package.rs) stages 1–128 regular,
   single-link sources in a private location. Check unique basenames,
   normalized destinations, explicit modes and stable file identity. The
   staging limits are 256 MiB per source, 512 MiB in aggregate and 513 MiB
   for the archive. Stable ordering and normalized timestamps make repeated
   construction comparable.
2. [The verifier](../../l400-ptf-create/src/verify.rs) reads the manifest,
   checksums and payload entries without installing or executing them. The
   checksum list covers content. Validate modes independently. The
   [read-only inventory](../../libl400/src/ptf/inventory.rs) admits at most
   128 entries with a total inspection budget of twice the maximum archive.
   Inspect rejected files individually. A cache entry is not installed state.
3. [Planning](../../libl400/src/ptf/planning.rs) checks the proposed ordered
   chain of origins, targets and removals. The installed policy additionally
   requires an exact current origin, unchanged major and minor versions,
   increasing patch number, unique active ID and a real content change.
4. [Detached signing](../../scripts/runtime/l400_ptf_signature.py) covers
   the versioned domain and all compressed bytes. Verify the Ed25519
   signature with an independently trusted key. Keep the private key on
   the signing station. Check the current policy and public key fingerprint
   separately from the three distributed files.

## Distribution and installed checks

[Release delivery](../../l400-ptf-server/l400_ptf_github.py) identifies a
GitHub Release by `ptf-ID-origin-target-profile-arch` and checks the exact
three assets. Never select an unqualified latest release. Authorized
publication reads back a new draft's assets before publishing and checks
the resulting tag and commit. Preserve an uncertain draft for review.
The [delivery guide](../HANDOVER.md) also covers offline transfer.

**The absolute ceiling is 2,000,000,000 bytes per file.** Apply the smaller
[installed limits](../../scripts/runtime/l400_ptf_payload.py) to both
declared and received sizes.

| Asset | Required bound |
| --- | --- |
| `package.tar.gz` | At most 64 MiB compressed and 64 MiB total expanded payload |
| `signature` | Exactly 64 bytes |
| `public.pem` | At most 8,192 bytes |

A larger change needs separately usable, individually signed PTFs with
consecutive levels. Keep a Full loader change together with its eBPF
artifact. Never split that pair to meet a size limit. Boot files, account
changes and catalog migrations need their own reviewed procedures.

In rescue, `DSPPTF` reads the confirmed level, loaded package, pending
actions and key state. `LODPTF` accepts a single verified package from the
separate `L400PTF` volume. Check trust, revocation, architecture, profile,
ELF layout, destinations, modes and original hashes. The
[maintenance ledger](../../scripts/runtime/l400_maintenance.py) lives in
`/var/lib/l400/maintenance`. An installation without a valid base inventory
requires migration before maintenance.

`APYPTF` can stage now or defer to IPL. `RMVPTF` removes the top level.
Preserve originals and synchronize intent, replacement and directory
updates. Interrupted replacements revert to the last confirmed state. A
failed trial boot rolls back on the next IPL. Unknown bytes block startup.
The supervisor confirms only after [platform checks](kernel-policy.md).
Keep unsigned inspection, signature verification and authorization to
change a disk as separate decisions.

## Catalog transition on an independent disk

The [upgrade implementation](../../scripts/runtime/l400_upgrade.py) targets
Linux/400 0.2.0 installations and a 0.3.0 maintenance base. The [catalog validator](../../scripts/runtime/l400_upgrade_catalog.py)
compares full command definitions. A matching version string is insufficient.

| Check | Source | Destination |
| --- | --- | --- |
| Command schema | 103 or 116 | 123 |
| System commands | 173 or 190 | 195 |
| PostgreSQL catalog | 7 with 103 or 8 with 116 | 8 |
| Profile | Full or Degraded | Same as source |

Use verified rescue media, an authenticated complete backup, a separately
held key and a confirmed empty spare. Disconnect the original. Verify the
profile, cluster, compiler configuration, available space, system files,
`QSYS` and the Full pool GUID. Reject a prior transition or any loaded,
scheduled or active PTF. Preserve EFI, kernel, base distribution, PostgreSQL
19, identities, maintenance history and trust keys.

| Phase | Required behavior |
| --- | --- |
| `STAGING` | An incomplete-installation marker blocks startup. Prepare the system payload and catalog. Existing command identities and grants must survive definition changes. Stop on collisions or unexpected edits. |
| `PENDING` | Verify and synchronize the new files and definitions. The source command schema fixes the required database level at first boot. |
| `TRYING` | Persist the trial before starting the data service. If interrupted here, stop and recover again from the verified backup. |
| `CONFIRMED` | Verify catalog 8, expected initial authorization-list state, service readiness and profile health. Future opens require level 8. |

A source at command level 116 must still have its original service header.
On the first start, the service records one digest of all database
authorization lists, users and object attachments. Startup must preserve the
same digest through confirmation. The older level 103 path creates the
database list tables and checks for zero attachments. The confirmed service
allows subsequent authorized changes. The transition preserves the signer
policy and records the new numeric maintenance base.

For rollback, power down and disconnect the destination. Boot the unchanged
original or restore the saved system to a separate empty disk. Never open
catalog 8 with the previous service or attach duplicate copies of the pool.

## Checks

Under `scripts/test/`, exercise `test_ptf_package_construction.py`,
`test_ptf_staging_integrity.py`, `test_ptf_effect_barrier.py`,
`test_ptf_content_review.py`, `test_ptf_signature.py`, `test_ptf_github.py`
and `test_ptf_maintenance.py`. Catalog checks include `test_upgrade_catalog.py`
and `test_upgrade_system.py`. For A10, pin both ISO digests and commits
independently. Use a fresh work directory. The following example is for Full.

```sh
set -- --iso "$OLD_ISO" --iso-sha256 "$OLD_SHA" --source-commit "$OLD_COMMIT" \
  --upgrade-iso "$ISO" --upgrade-sha256 "$SHA" --upgrade-commit "$COMMIT" \
  --work-dir "$WORK" --accel kvm --require-kernel
python3 -B scripts/test/test_ci_iso_install.py "$@"
python3 -B scripts/test/test_ci_iso_install.py "$@" --verify-only
```

For Degraded omit `--require-kernel`. Use independent machines for capture,
migration and rollback. Check two boots without the ISO and compare application
data, catalog levels, markers and pool identity. Keep the signed maintenance
drill and [disaster recovery exercise](installed-capacity.md) separate.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
