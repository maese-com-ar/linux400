# Operator notes

**Waimanu Linux® distribution**

This draft is **pending acceptance**. Complete the release details and remove
this instruction before handover. The final notes and accompanying manuals
must be usable without access to the repository.

| Release detail | Owner's record |
| --- | --- |
| Version, commit, initial PTF level and changes | Pending |
| Full ISO, SHA-256, tested hardware and restrictions | Pending |
| Degraded ISO, SHA-256, unavailable controls and permitted uses | Pending |
| Supported source versions and tested rollback procedure | Pending |
| Known issues and language support | Pending |
| Licenses, notices and access to component sources | Pending |
| Authorization, notification channel and support period | Pending |
| Operations, on-call and security contacts and deputies | Pending |
| Retention of backups, journal receivers, audit records and spool files | Pending |
| Restore drill frequency and most recent result | Pending |

## Before installation

Use the verifier supplied through the trusted channel. Follow
`docs/HANDOVER.md` and compare the media and platform against the authorized
record. Stop on missing or conflicting evidence. Keep the original and
contact support. Each profile includes `SHA256SUMS` and five artifacts,
the ISO, EFI loader, kernel, initramfs and component inventory.

Use only the approved profile. Full requires active BPF LSM, BTF, cgroups v2
and a ZFS catalog with `xattr=sa`. Degraded reports unavailable controls.
Stop commissioning if the effective profile differs from the agreed one.

## Install on a blank disk

1. Disconnect data and backup disks. Boot in x86_64 UEFI mode and choose
   `Waimanu Linux Install`. Verify the target by device name and capacity.
   Cancel if uncertain. Enter `INSTALL` only to erase the approved blank disk.
2. Set and confirm the QSECOFR password. Check UTC time and create individual
   operator profiles. For remote terminals, follow the SSH enrollment steps
   in `docs/OPERATIONS.md`. Keep the host key fingerprint separately and verify
   it before the first connection.
3. Select P to power off, remove the ISO and boot from disk. Sign in locally,
   check the profile and run `WRKSYSSTS` and `WRKPTF`. Verify another
   operator's sign-on and library access. End the session with `SIGNOFF`.

## During a shift

- **Operations** — Review `WRKACTJOB`, QSYSOPR messages, job queues and
  output. Identify the owner and last confirmed effect before releasing
  or resubmitting a waiting job. Consult `docs/OPERATIONS.md` and `docs/CONSOLE.md`.
- **Security** — Confirm grants and revocations from a second session.
  Record object and job IDs. Exclude passwords and customer data.
- **Programming** — Use F1 for help and F4 for parameters. Check the
  examples in `examples/order_entry` and `examples/order_close` with isolated
  data. Verify totals, stock movements and one closing report. Keep build
  diagnostics and corrections. F5 refreshes, F12 cancels or returns and F3 exits.

## Recovery and maintenance

- Check storage, jobs and the last confirmed transaction. Follow
  `docs/BACKUP_RESTORE.md` for selective or whole-disk recovery. Store backups
  and journal receivers off the protected disk. Separate encrypted copies,
  keys and trusted digests. Never run two machines with cloned identities.
- Before retiring a backup, verify that another complete generation, its
  receivers and keys can restore service. Record lost or recovered commits,
  recovery time, authorities, stock, journal and output. Repeat after system
  or key changes and at the agreed interval.
- Check affected levels in `WRKPTF`. Security verifies origin and revocations.
  Operations tests the change and rollback on a replica. Follow
  `docs/PTF_FORMAT.md` for rescue maintenance. For a system upgrade, keep
  the original disk disconnected and intact until the replacement is verified.
- Verify new distribution keys through an independent channel. Test the new
  signature before retiring the old key. If compromised, revoke the key,
  isolate affected packages and verify them again from a trusted source.
  Keep distribution, PTF and backup policies separate.

## Escalation and handover

Preserve the first failure. If the console is available, use `GO PROBLEM`
option 6 to collect diagnostics. Send only reviewed information to the
on-call contact. Exclude keys, backups and raw disk images. Coordinate
shutdown with the team and use `PWRDWNSYS`.

An independent operator records the steps completed without builder assistance
and any missing instructions. Security, data loss or recovery failures block
acceptance until the affected test passes on a documented repeat.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
