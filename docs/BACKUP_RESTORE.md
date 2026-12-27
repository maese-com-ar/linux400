# Backup and recovery

**Waimanu Linux® distribution**

Use a selective save for an accidentally lost object in an intact installation.
Use a library save to recover a supported application in its original library.
Use an independent, encrypted disk image for media loss and system migration.
Keep the expected SHA-256 digest and a tested recovery procedure off the
source disk. Only accept program bytes from a trusted backup. The digest
detects a changed file when compared with the original independent receipt.

## Selective saves

Sign in to an interactive job as the service owner. End that job's SQL
transaction. The owner needs `*ALL` on QSYS, the commands, the library and
every selected object. Other jobs can stay connected. The service locks the
catalog during the operation.

The catalog and library must belong to the service and have mode `0700`.
Check older libraries, including QGPL, before relying on them. QTEMP, QSYS
and QUSRSYS cannot be selected. Use a new save name of 1–10 letters or
digits starting with a letter. The service stores an unencrypted local copy
in its private `.save-files` directory.

Enter `GO BACKUP` or choose option 9 from `GO GENERAL`. Use option 1
to list local names, 2 or 3 to save, 4 to verify and 5 or 6 to restore.
Every change opens a prompt. Check additional fields with F10.

`WRKSAVF` lists up to 128 names at a time. `WRKSAVF SAVF(WEEK1)` selects
one file. For the next set use the last name, for example
`WRKSAVF AFTER(WEEK1)`. The interactive list supports F7 and F8 between
sets, F5 to refresh, 5 to verify, 6 to restore an object and 7 to restore a
library. The list passes only the local name to the next prompt. It shows
modification times in UTC. `UNCHECKED` means the name and file metadata
passed initial checks. `REJECTED` entries cannot be selected. A supervisor
with `*SAVSYS` may verify a known receipt in its original boot with
`DSPSAVF`. Listing requires the interactive service owner.

1. Save the object or library. Record the returned 64 hexadecimal digits
   separately for each save. Substitute that value for `DIGEST` below.
2. Use `DSPSAVF` to validate the contents and identities in temporary storage.
   Compare the library, object name, type, permissions and expected data.
3. Run the restore command only after confirming the loss. The original
   library must retain its identity and authorities. Existing saves and
   objects are never overwritten. If a reply is lost, inspect the catalog
   and save before considering another operation.

### Live data areas

```text
SAVOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1)
DSPSAVF SAVF(LUN1) SHA256(DIGEST)
RSTOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1) SHA256(DIGEST) CONFIRM(*YES)
```

The service supports `*CHAR`, `*LGL` and `*DEC` data areas with a 1 MiB
save limit. Compare `DSPOBJD`, `DSPOBJAUT` and `RTVDTAARA` under the
relevant profiles.

### Live data queues

Stop the queue's producers and consumers. Let waits finish or cancel them.
The queue must be idle and healthy, with no attached authorization list.

```text
SAVOBJ OBJ(ORDERS/INPUT) OBJTYPE(*DTAQ) SAVF(QUEUE1)
DSPSAVF SAVF(QUEUE1) SHA256(DIGEST)
RSTOBJ OBJ(ORDERS/INPUT) OBJTYPE(*DTAQ) SAVF(QUEUE1) SHA256(DIGEST) CONFIRM(*YES)
```

The physical save requires the same platform and sled format. It preserves
FIFO or keyed ordering, order within equal keys, sequence counter, capacity
and binary data. Limits are 4,096 entries, 8 MiB of payload, 128 files,
64 MiB of physical data and a 1 MiB manifest. Check identity, queue type,
entry count, byte count and authorities with `DSPDTAQ` and `DSPOBJAUT` before
resuming traffic. `RCVDTAQ` consumes messages and requires change authority.

### Data files and libraries

With PostgreSQL configured, save one physical file (PF) including its members,
or a library containing PFs, logical files (LFs) based on those PFs, permanent
data areas, idle queues and supported application objects. Stop queue traffic first. An unsupported object
fails the entire save. File permissions, members and records come from a
single repeatable-read snapshot.

For one missing PF, use its own digest.

```text
SAVOBJ OBJ(SAVDATA/OTHER) OBJTYPE(*FILE) SAVF(PF1)
DSPSAVF SAVF(PF1) SHA256(DIGEST)
RSTOBJ OBJ(SAVDATA/OTHER) OBJTYPE(*FILE) SAVF(PF1) SHA256(DIGEST) CONFIRM(*YES)
```

For a library, confirm that the original container is empty and that
no selected files have been renamed. Never remove objects just to make
room for a restore. Check dependencies, data currency and authorization.

```text
SAVLIB LIB(SAVDATA) SAVF(WEEK1)
DSPSAVF SAVF(WEEK1) SHA256(DIGEST)
RSTLIB LIB(SAVDATA) SAVF(WEEK1) SHA256(DIGEST) CONFIRM(*YES)
```

`RSTLIB` rebuilds files, keys, members, views and permissions in one
transaction. It checks definitions, exact contents and next relative record
numbers before commit. Files receive new IDs with links to prior history.
Areas and queues keep their IDs, permissions and data. Allow space for a
private staged generation and temporary copies during inspection and restore.

| Save format | Contents and limits |
| --- | --- |
| `L400-FILES-1` | Up to 64 files, 16,384 records, 16 MiB of row images and 32 MiB total. Up to 256 members and 256 authorities per file. |
| `L400-LIBRARY-1` | Up to 64 objects including files and 96 MiB total. Individual component limits still apply. No `MAPUSER`. |
| `L400-LIBRARY-2` | Same aggregate limits as version 1. Each application component fits within 64 MiB including a header of at most 16 MiB. No `MAPUSER`. |

File-only libraries use `L400-FILES-1`. Mixed saves have an LF-terminated
ASCII header. Each component starts with a type byte and a four-byte
big-endian length. Data areas (1) and queues (2) appear in name order.
An optional file set (3) comes last. Application libraries add component
type 4 to the same name order and require a version 2 reader.

#### Application libraries

Use the same three library commands above. The service saves the whole
library or fails the request. It accepts the following managed formats.

- Source projects with member names, descriptions, types and text.
- CL job plans, managed native programs, C, CL and COBOL modules.
- Compiled display and printer definitions, menus and binding directories.
- [Application commands](CONSOLE.md#application-commands) and their original
  native programs. A missing or changed program identity stops the operation.
- Validated service packages and images, service programs and resource
  program definitions with their pinned local service dependencies.

A program and a data file may share a name. Filesystem objects retain their
identities. External service pins, unknown attributes, unsupported layouts
and attached authorization lists on application objects stop the save.
The service rebuilds and reads back a private catalog to check the component
bytes and bindings. Inspection and restore never invoke application code.
Review runtime admission, external data, menu targets and dependencies such
as dynamic calls separately before restarting work.

Each type 4 payload starts with the four-byte big-endian size of a canonical
JSON header, followed by the header and the component bytes. The header
includes the original platform, account bindings, metadata and content
digests. Source projects preserve individual member digests and attributes.

After restore, check `DSPOBJD`, `CHKOBJINT`, `DSPOBJAUT`, `DSPPFM` for each
member, and SQL results. Test both allowed reads and expected denials
from another account.

The [installed recovery exercise](../scripts/test/installed_application_probe.py)
uses a disposable library to rehearse the full command sequence. Two jobs
edit the same record. After one succeeds, the earlier edit must fail.
The exercise saves the committed value, tests rejection of ambiguous
deletion and nonempty source removal, then simulates loss using
[reviewed object commands](CONSOLE.md#retiring-an-application-file).
After restore and a service restart it checks the logical file, menu,
application command and program, then compiles a new program from the
recovered source. Keep this destructive rehearsal on an isolated copy.

#### Interrupted library restore

Before commit the service records the staging directory, identities,
digests, cluster, database and 64-bit transaction ID. It blocks catalog
access pending a decision and publishes the prepared directory with one
rename after commit. On startup it checks the database outcome before
admitting jobs. A confirmed rollback leaves the library empty. A commit
requires matching accounts and objects, including any already published.

If the outcome is pending or unavailable, the database differs or a digest
changes, preserve the disk, `/l400/.restore-library`, `.catalog-pending` and
the external backup. Review logs and verify the original database before
another IPL. **Do not delete the staging directory or repeat `RSTLIB`.**
If the outcome cannot be determined, restore a verified system image to a
separate disk.

### Review one file from its journal

Use this procedure in one interactive job with a configured PostgreSQL
service. End commitment control and verify `*ALL` on the permanent PF,
permission to run `L400JRNRCV` and `CRTPF`, and `*CHANGE` on QTEMP.
Use a fresh destination. The source, journal and receiver stay in place.

1. Capture a receiver before making changes or select an existing receiver.
   Option 7 on `GO BACKUP` opens the receiver list prompt.

   ```text
   L400JRNRCV FILE(QGPL/ORDERS) OP(CREATE) RCV(CLOSE)
   L400JRNRCV FILE(QGPL/ORDERS) OP(LIST)
   ```

2. Verify the file, receiver name, capture time, entry count and identifier.
   Substitute your reviewed receiver ID for `7`. Option 8 lists commit times
   in UTC. With a qualified file, select 5 from the receiver list to
   open its times. PgUp and PgDn scroll, F7 and F8 fetch adjacent sets
   and F5 refreshes the current set. From a client, follow `NEXT_FROMID`
   with `FROMID` to read the next page.

   ```text
   L400JRNRCV FILE(QGPL/ORDERS) OP(POINTS) RCV(CLOSE) RCVID(7)
   ```

3. Select 6 on a receiver or time. The terminal refreshes access and
   keeps the reviewed identity and time protected in the prompt. Enter
   a new QTEMP name and confirm separately. Option 9 on `BACKUP` also
   opens the recovery prompt. Omit `ATUTC` to recover the
   complete sealed observation. To include commits up to and including a
   given time, use the second form with the reviewed UTC value. The example
   requires six decimal places and a final `Z`.

   ```text
   L400JRNRCV FILE(QGPL/ORDERS) OP(RECOVER) RCV(CLOSE) RCVID(7) TOFILE(QTEMP/REVIEW) CONFIRM(*YES)
   L400JRNRCV FILE(QGPL/ORDERS) OP(RECOVER) RCV(CLOSE) RCVID(7) TOFILE(QTEMP/EARLIER) ATUTC(2026-12-25T23:59:59.000000Z) CONFIRM(*YES)
   ```

4. Compare counts, member names, keys and representative rows with the
   business records. Use `DSPFD FILE(QTEMP/REVIEW) TYPE(*MBR)` and
   `DSPPFM FILE(QTEMP/REVIEW)`. Finish this review before signing off.
   The copy belongs to this job. It has its own identity and grants.

The copy preserves record numbers, deleted gaps, the first member and
members represented in the selected journal entries. Empty members without
entries, logical files, related files and external effects require separate
recovery. Use a consistent system backup for a whole application.

Each receiver is limited to 4,096 entries and 16 MiB of logical content.
UTC recovery also requires at most 4,096 live journal entries for that PF,
the original inserting transactions and retained commit times. The
installed service enables commit tracking. Pre-existing, expired or
reloaded history may lack those times. If a timestamp cannot be verified,
review the sealed observation separately. A missing receiver, changed
source identity or inconsistent image stops recovery.

### Identity after an IPL

Selective saves default to the current boot. After an IPL, add
`IDENTITY(*REVALIDATE)` to both `DSPSAVF` and `RSTOBJ` or `RSTLIB`.
The user namespace, UID/GID maps, profiles and groups must match.

### Restoring authority after a UID change

For a re-registered profile with the same name, check the original UID in
the source records and the new UID with `WRKUSRPRF`. Use the unchanged
save digest. This example maps OPER01 from 42010 to 42011.

```text
DSPSAVF SAVF(LUN1) SHA256(DIGEST) IDENTITY(*MAPUID) MAPUSER(OPER01:42010:42011)
RSTOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(LUN1) SHA256(DIGEST) IDENTITY(*MAPUID) MAPUSER(OPER01:42010:42011) CONFIRM(*YES)
```

- Compare the object, profile and both UIDs before confirming. One profile
  is allowed per save. Each UID must match its private primary GID in
  1000–59999. The old IDs must be unused. The service checks installed
  access, supplementary groups, namespace and identifier maps.
- Only private `*USE` and `*CHANGE` grants on an area, queue, PF or file-only
  library's PFs and LFs qualify. Supply both parameters to `RSTLIB` as well.
  Ownership, library grants, groups, `*ALL`, `*EXCLUDE`, `*PUBLIC`, list
  authorities and historical actors cannot be mapped. Collisions block restore.
- Verify `DSPOBJAUT`, an authorized read and an expected denial. Private
  `.save-files/.mapuid-*` receipts record operator, job, target, digest and
  mapping. Inspect the target if `RESTORED` is missing or `REVIEW` appears.

Cold component restores and `RSTSYS` retain the original identities.

## Full disk recovery

Rescue runs offline with services stopped. The image includes the entire
installer-created GPT disk, EFI, ext4, PostgreSQL 19, catalog, optional ZFS,
machine keys and free blocks. Protect the image and keep its private key
separate.

1. On a trusted machine generate a recovery identity with `age-keygen` 1.4.0.
   Keep the private key off the server. Saving requires only the public
   `age1pq1…` recipient. Prepare a separate ext4 volume labeled `L400SAVE`
   with enough space, root directory owned by UID 0 and no group or other
   write access. Use one volume per generation.
2. Shut down with `PWRDWNSYS`. Boot trusted rescue media and select option 4.
   Check the disk and volume names and sizes. `SAVSYS` requires PostgreSQL
   stopped and, on full, the pool exported. It creates `linux400.savsys.age`
   without replacement. Record the displayed SHA-256 separately.
3. Select `VERIFY`. On the published alpha.2 image, type the option shown
   between `SAVSYS` and `RSTSYS`. Supply the digest and enter `AGE-SECRET-KEY-PQ-1…` at
   the hidden prompt. This authenticates the entire backup without a target.
4. Disconnect the source disk. Boot the same rescue media, attach the backup
   volume and select `RSTSYS`. Review the inventory before confirming. Use a
   completely zeroed disk with identical capacity and sector size. Rescue
   never erases a target to prepare it. After interrupted writes, set the
   partial disk aside and use a fresh one.
5. After successful readback, disconnect the backup volume. Boot the restored
   disk alone. Check IPL, users, catalog, pending jobs and SQL data. UIDs,
   GUIDs and machine identities match the original. **Never run both copies
   simultaneously.**

Keep the rescue ISO and its digest. Test recovery before retiring an older
generation. Current media write v2 images using separate Zstandard frames
of up to 4 MiB or zero markers, with bounded decompression and exact length
checks. They can read zlib v1 images. Older v1 media cannot read v2.

Both formats encrypt the inventory, blocks and original inventory/content
digest with age. Disk size is limited to 16 TiB with 512- or 4096-byte
sectors. Rescue opens the volume read-only without journal replay, checks
the external digest and authenticates all data before writing. It repeats
the authenticated read, synchronizes and verifies the written data, then
publishes the GPT tables last.

### Encrypted backup transfer

Keep rescue offline. First run `VERIFY` and record the exact encrypted
file size and trusted `SAVSYS` digest separately. Transfer only
`linux400.savsys.age`. Keep the recovery key off both stations and prevent
writes to the source during transfer.

Use the packaged utility or build it on a Linux host with Python, TLS 1.3 and
`renameat2`. Use trusted absolute paths owned by the effective user and
protected from third-party writes. The image must be a private regular file
with one link. Rescue volumes require UID 0. A transit volume can belong
to the station operator.

```bash
umask 077
python3 -I -B scripts/build/build_ptf_server.py --tool savsys ./l400-savsys-transfer
expected=(--sha256 "$SAVSYS_SHA256" --size "$SAVSYS_BYTES")
./l400-savsys-transfer copy "${expected[@]}" --volume "$SOURCE" --output "$DESTINATION"
```

For network transfer, follow the [SERVICE certificate procedure](PTF_FORMAT.md#service-distribution)
with a dedicated CA and separate sender and recipient identities. Exchange
the DER certificate fingerprints, literal sender IP and port independently.
Set the same `expected` array at both ends. Start the sender for one transfer.

```bash
./l400-savsys-transfer serve "${expected[@]}" --volume "$SOURCE" \
  --address "$IP" --port "$PORT" --ca "$CA" --cert "$SENDER_CERT" \
  --key "$SENDER_KEY" --peer-sha256 "$RECIPIENT_DER_SHA256"
```

Choose an empty destination with sufficient space on the recipient.

```bash
./l400-savsys-transfer fetch "${expected[@]}" --output "$DESTINATION" \
  --address "$IP" --port "$PORT" --ca "$CA" --cert "$RECIPIENT_CERT" \
  --key "$RECIPIENT_KEY" --peer-sha256 "$SENDER_DER_SHA256"
```

The protocol uses mutual TLS 1.3, ALPN `l400-savsys/1`, an initial size
and digest check, and chunks up to 1 MiB. Keep both receipts. Require
`SENT` on the sender and `COPIED` after readback and publication without
replacement on the recipient. Inspect prior or partial copies and
`.receiving-*` directories after interruption. Recovery status stays
`UNVERIFIED` until you run `VERIFY` in isolated rescue before `RSTSYS`.

The loopback test encrypts, transfers, restores and compares a temporary image.

```sh
python3 -B scripts/test/test_savsys_transfer.py --age-bin /usr/bin
```

### Upgrade with rollback

1. Retain a verified image and disconnect the original disk. Boot trusted
   new media of the same profile. The supported source is 0.2.0 with
   PostgreSQL 19 and either command level 103 with SQL catalog 7 or command
   level 116 with catalog 8. Use a system without a prior upgrade record or
   loaded, scheduled or active PTFs. The 0.3.0 preview targets command
   level 130 and SQL catalog 8. Repeat the installed recovery drill before
   relying on this transition.
2. Select option 4, `UPDSYS`. Choose the backup and a blank disk of identical
   size and sector geometry. Enter the recorded digest and private key.
   Review the inventory and confirm the exact target name. The upgrade
   replaces the distribution software, compilers and catalog while retaining the
   Alpine base, EFI and kernel.
3. Remove the backup volume. Boot only the upgraded disk. Wait for automatic
   first-IPL confirmation. Check `DSPCMD`, `WRKSYSSTS`, an application read
   and a report. Repeat IPL before returning to service.
4. On failure disconnect the partial target. Boot the original or use
   `RSTSYS` with another blank disk and the previous backup. Rolling back
   loses changes made after that backup.

## 10 GiB media loss drill

Run one profile at a time as an unprivileged KVM user. Reserve 4 vCPUs,
8 GiB of guest RAM plus host memory and at least 40 GiB free on storage
supporting direct I/O. Leave `L400_TEST_FILE_RAM` unset. Avoid concurrent
heavy builds. QEMU uses private data disks with `cache=none`.

```sh
python3 -B scripts/test/test_ci_iso_install.py --accel kvm --require-kernel \
  --recovery-reference --iso "$ISO" --iso-sha256 "$SHA256" \
  --source-commit "$COMMIT" --work-dir "$EVIDENCE"
```

Omit `--require-kernel` for degraded. Append `--verify-only` to recheck
recorded evidence. Run a separate `--system-recovery` test on the same
media to exercise ORDAPP compilation and operation. Both are required.

- Install on a 48 GiB disk and check two IPLs. New ZFS installations reserve
  6 GiB for the root and PostgreSQL up to 16 GiB of disk, then add 1 GiB
  per additional 2 GiB. The catalog receives the space left after EFI and
  root. Existing partitions stay unchanged.
- On a working copy, check for at least 20 GiB on the database volume and
  16 GiB free. Preparation has a four-hour limit and stops below 1 GiB free.
  Create two operators, a decimal data area, a queue, a journal receiver and
  163,840 records of 65,536 bytes. Write up to 32 rows or read up to 64 per
  batch. Rotate jobs after 128 confirmed operations.
- Only the single-writer synthetic generator may subdivide a timed-out write.
  Close the job, verify no backend or prepared transaction remains, and
  compare the key sequence, journal size and batch images from a separate
  read-only connection. Keep committed batches. Split a batch only after
  proving its absence in both stores. Abort on ambiguity, lost replies or
  more than three incidents. Never automatically replay operator commands.
- Compare ordered keys, members, record numbers, contents, every journal
  image and the final commit marker on both systems. Record logical bytes
  and physical database size separately. The comparison has a 64 MiB
  temporary-file limit. For full, mount, pool GUID, health, `xattr=sa` and
  loader checks have eight seconds each and must refresh together in under
  ten seconds. Missing or late evidence fails validation.
- Save to a separate 32 GiB volume. After rescue shutdown discard only the
  populated working copy and verify the unchanged base disk digest. Restore
  to a blank disk using the backup read-only and a separate in-memory key
  device. Compare recorded timings with the original clocks and results.
- Require RPO ≤ 900 seconds from the last committed UTC marker to observed
  media loss. Require RTO ≤ 3,600 seconds on a monotonic clock from loss to
  successful application and data checks after independent IPL. These
  measurements cover cold recovery only.

For an independent check of the verifier, use the image binaries and
PostgreSQL 19 in a private directory. The test uses two temporary clusters
over Unix sockets and tests journal corruption with 96 MiB of images.

```sh
python3 -B scripts/test/test_postgresql_backup_local.py --bin-dir "$BIN" \
  --postgres-bin-dir "$PG_BIN" --evidence "$EVIDENCE/backup-local.json"
```

## Component tools

Use `capture`, `verify` and `restore` on trusted private local paths.
These tools cover one component each. They cannot establish a consistent
system-wide recovery point.

### PostgreSQL snapshot

Restore only a trusted dump to an isolated, empty staging database. Use
matching client and server major versions with private socket configuration.
The defaults are 300 seconds per tool and 1 GiB. Adjust `--seconds` up to
3,600 and `--max-bytes` up to 64 GiB for capture and restore when needed.

```sh
l400-pg-backup capture --config "$SOURCE_CONFIG" --output "$PACKAGE"
l400-pg-backup verify --input "$PACKAGE"
l400-pg-backup restore --config "$STAGING_CONFIG" --input "$PACKAGE"
```

Check content, schema and sequence safety before use. Keep the target
isolated if final validation fails. Supply filesystem objects and accounts
separately.

### Offline component recovery

Stop the runtime and direct writers. Resolve outstanding claims and stop
spool writers before capture. Preserve the returned digest independently.
Restore to an absent target with matching identities and catalog. Inspect
uncertain publication outcomes before any further action.

```sh
l400-spool-backup capture --root "$SOURCE_ROOT" --output "$PACKAGE"
l400-spool-backup verify --input "$PACKAGE" --sha256 "$REVIEWED_SHA256"
l400-spool-backup restore --root "$TARGET_ROOT" --input "$PACKAGE" --sha256 "$REVIEWED_SHA256"
```

The same pattern applies to the other offline tools. Use the following
options only for reviewed missing components. Recreating a library shell
restores only the selected contents.

| Tool | Additional capture argument | Optional restore scope |
| --- | --- | --- |
| `l400-spool-backup` | None | `--restore-queues` for captured output queues. Add `--restore-libraries` for missing private containers. |
| `l400-message-backup` | None | `--restore-msgq`, `--restore-msgf` and `--restore-libraries` for referenced private objects. QSYS must match. |
| `l400-dtaara-backup` | `--area LIB/AREA` | `--restore-library` for the captured private library and area |
| `l400-dtaq-backup` | `--queue LIB/QUEUE` | `--restore-library` for the captured private library and queue |

The legacy Rust `l400::backup` API accepts only `LOCAL` or `*LOCAL` under
`/var/lib/l400/savf`. It is independent of authenticated `.save-files`.
Preserve and test older copies in isolation before retiring their storage.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
