# Operator guide

**Waimanu Linux® distribution**

## Boot and sign in

`Waimanu Linux Live` is the default ISO entry. Select `Waimanu Linux Install`
by name to install, or `Waimanu Linux Rescue` for [recovery](BACKUP_RESTORE.md).
The temporary [Live PostgreSQL demo](CONSOLE.md#isolated-live-postgresql-demo)
is available with D on dev and degraded media. Avoid this option on older
full media that still display it. Live data disappears at shutdown.

Set a new QSECOFR password during installation. Check the displayed UTC
time. Enter keeps it, while changing the system and hardware clocks
requires confirmation with `UTC`. Use QSECOFR on the main local console.
Operators can sign in on tty2 through tty6.

### Enroll SSH terminals during installation

1. Enter each operator's name, optional application group and local password.
   Press Enter at an empty profile prompt to finish enrollment. Operators
   receive individual UIDs and service access through `l400users`. A new
   application group can be shared. Existing system groups are reserved.
2. For local access only, leave the key field blank. For SSH, enter only
   the operator's unique `ssh-ed25519` public key. Verify its fingerprint.
   Choose an interface with a unique MAC, an IPv4 address with prefix
   and an optional gateway. Type `SSH` to enable port 22 on that address
   at the next IPL.
3. Record the displayed host public key and fingerprint. Verify them before
   accepting the first connection. Use the enrolled account and a PTY.
   Each connection starts a new terminal job. Password login, remote
   commands, shell access, file transfer and forwarding are disabled.

The supervisor starts SSH after checking the database and service socket.
Use the local console if the interface or SSH configuration is unavailable.

## Start a shift

1. Check the profile, current library and job on the status bar. Run
   `SESSION` for details. Finish commitment control before `SIGNOFF` to
   retire private SQL files and verified temporary objects. An interrupted
   session or a cleanup warning requires [review](architecture/runtime.md).
2. Open `WRKSYSSTS`. Check effective profile, time and available catalog and
   data storage. Investigate held output and expiration before producing
   more reports when space is low. Obtain owner authorization before deletion.
3. Run `L400OPS` or select `GO COMM` option 3. Check the job service,
   PostgreSQL, kernel policy supervisor, SSH, available memory, load and
   uptime. `NOT CONFIGURED` means that component is absent from the profile.
   A running process alone cannot establish full enforcement.
4. Review `WRKACTJOB`, `WRKJOBQ`, `DSPMSG` and `WRKSPLF`. F5 refreshes,
   F12 returns, F1 opens help and F4 prompts for command parameters.
   See the [console reference](CONSOLE.md) for individual screens.

## Interrupted jobs

1. In `WRKUSRJOB` select option 8 by job number, or use `WRKJOB JOB(77)`.
   Verify number, user, queue and command. The operating system can reuse
   a native PID after exit.
2. Move forward with F11 and back with F12. Check **Log** for messages and
   commands, **Spool** for output and **Lifecycle** for execution history.
   F5 rechecks access. Use arrows, PgUp, PgDn, Home and End to navigate.
   F1 opens help, F12 closes it and F3 exits the detail view.
3. For another log page, use the returned `FROM` value, for example
   `DSPJOBLOG JOB(77) FROM(1025) MAXENT(128)`. On the command line, PgUp
   and PgDn scroll the existing reply without resubmitting it.
4. For `Interrupted`, review records, commits, messages and output with the
   owner. A timeout or `ENDJOB` during SQL can leave committed changes even
   if the program received no reply. A termination signal cannot establish
   rollback. Retain the job number and leave uncertain work pending.

Once effects are known, an operator with `*ALL` on the queue and no SQL
connection can acknowledge the reviewed interruption. Substitute the
verified job number in `RCVJOB JOB(77) CONFIRM(*YES)`. The state remains
`Interrupted`, the result becomes `InterruptedAcknowledged` and the class
reservation is released. Acknowledgment neither repeats nor undoes work.

## Operator accounts

Use an interactive QSECOFR job on the local console with no open transaction
and `*ALL` on the relevant command, `WRKUSRPRF` and `L400OPS`. Never put a
password in a command. Use `WRKUSRPRF` to review UID, status, access method
and application group. Filter with `WRKUSRPRF USRPRF(OPER01)`.

### Create a local operator

1. Press F6. Enter a profile and optionally a new or registered application
   group. Use distinct, available names of 1–10 letters or digits beginning
   with a letter. Tab advances fields.
2. Type the same password twice using 12–128 printable ASCII characters
   without spaces. Enter reviews the proposal. F12 cancels.
3. Confirm with F10. Verify `ENABLED` and test sign-in from another terminal.
   Grant object access with `GRTOBJAUT` and verify under that profile.
   `LOCAL+KEY` identifies an SSH key enrolled at installation.

Up to 32 operator profiles are allowed in addition to QSECOFR. Reserved
names and existing accounts are rejected. After interruption use F5 and
look for `PENDING`. Repeat F6 with the same profile and group to finish
that enrollment first. An already activated password is retained.

### Change or retire an account

Check `DSPUSRPRF USRPRF(OPER01)`. In `WRKUSRPRF` select the row with the
arrows, check name and UID, then use F10 to confirm or F12 to cancel.

| Key | Action and effect |
| --- | --- |
| F7 | Change an enabled profile's local password in two masked fields. The terminal sends it directly to the supervisor over a private channel. The SSH key stays unchanged. |
| F8 | Disable new logins and service connections or re-enable a `DISABLED` profile. Check existing sessions in `WRKUSRJOB`. Refer `LOCKED` accounts to support. |
| F9 | Permanently retire a `DISABLED` profile after checking jobs, ownership and authorities. The login credential is discarded. The name, UID, group membership, history and slot remain reserved. `RETIRED` cannot be reversed. |

For a verified UID of 1102, disable with the command below. Substitute
`STATUS(*ENABLED)` to restore access. After a lost reply inspect operation
events and refresh with F5 before deciding what to do.

```text
CHGUSRPRF USRPRF(OPER01) UID(1102) STATUS(*DISABLED) CONFIRM(*YES)
```

For permanent retirement of a previously disabled and reviewed account,
use `DLTUSRPRF USRPRF(OPER01) UID(1102) CONFIRM(*YES)`.

## Special authorities

In `WRKUSRPRF` select the operator and press F11. Compare **Now** with
**New**. Use arrows and Space to select, F8 to clear all, Enter to review,
F10 to apply and F12 to cancel. Reopen F11 after a lost connection or a
concurrent change. Each update replaces the entire list. Read the actual
UID and global revision before changing it.

```text
DSPUSRPRF USRPRF(OPER01)
CHGUSRPRF USRPRF(OPER01) UID(1102) SPCAUT(*AUDIT *JOBCTL) REVISION(4) CONFIRM(*YES)
DSPUSRPRF USRPRF(OPER01)
```

Only QSECOFR with command authority can replace the list. Change status
or password separately. Use `SPCAUT(*NONE)` and the latest revision to
revoke all grants. This is the only permitted change for an inactive
account. Revoke grants before retirement.

| Authority | Interactive scope, subject to command access |
| --- | --- |
| `*AUDIT` | `DSPAUD SCOPE(*CATALOG) USER(*ALL)` and `L400OPS OP(EVENTS)` |
| `*JOBCTL` | `HLDJOBQ` and `RLSJOBQ` with `*CHANGE` on that job queue. Controls dispatch only. |
| `*SPLCTL` | `HLDOUTQ` and `RLSOUTQ` with `*CHANGE` on that output queue. Contents remain protected. |
| `*SECADM` | `DSPUSRPRF` for one named operator. Excludes the console profile, credentials and changes. |
| `*SERVICE` | `L400OPS OP(SUPPORT)` diagnostics |
| `*IOSYSCFG` | `L400OPS OP(STATUS)` with current and proposed network details |
| `*SAVSYS` | `DSPSAVF` with the receipt's SHA-256 and original identity. Saving, restoring and mapping require the administrator. |
| `*ALLOBJ` | Reserved. Assignment is rejected. |

Operators start without grants. Groups, programs and batch jobs cannot
inherit them. Each use checks profile, UID, primary group, `l400users`
membership and access status. Disabling an account suspends privileges
in existing sessions. Re-enabling restores retained grants.

The private register `/l400/.operator-authorities.json` records profile,
UID, GID, previous and current grants, administrator, job and time. The
service preserves the preceding revision's receipt before atomic replacement.
A system image includes both. Selective object recovery cannot change them.

## Shared access

An authorization list links a verified profile and UID to `*USE`, `*CHANGE`
or `*EXCLUDE`. An object can have one list. A list can have up to 32 profiles
and 32 objects. Check authority in order of owner, private grants, list,
groups and public. Removing a private exclusion can expose an existing grant.

For a catalog list, creating or deleting requires `*ALL` on QSYS. Inspection
requires `*USE` on the list. Editing requires `*ALL` on the list and linking
requires `*ALL` on both list and target. To give OPER01 read access to an
existing private area, first ensure access to the library.

```text
CRTAUTL AUTL(VENTAS)
ADDAUTLE AUTL(VENTAS) USER(OPER01) AUT(*USE) REV(1)
GRTOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA) AUTL(VENTAS)
DSPAUTL AUTL(VENTAS)
DSPOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA)
```

Confirm the profile, UID, target and current revision at each step.
Membership and links change the revision. If no other changes intervened,
remove the grant and link, then delete the empty list as follows.

```text
RMVAUTLE AUTL(VENTAS) USER(OPER01) REV(3)
RVKOBJAUT OBJ(QGPL/ZONA) OBJTYPE(*DTAARA) AUTL(VENTAS)
DLTAUTL AUTL(VENTAS) REV(5) CONFIRM(*YES)
```

Recheck effective access. Use `CHKOBJINT OBJ(QSYS/VENTAS) OBJTYPE(*AUTL)`
on an existing list to inspect integrity. Never edit attributes by hand.
Use a full system image to preserve linked objects together.

### Database lists and SQL transactions

Use qualified persistent PF or LF names and `DOMAIN(*DATABASE)` for SQL
list operations. Names are independent of catalog lists. Administration
requires `*ALL` on QSYS and list ownership. Linking also requires `*ALL`
on the file. Library authority still applies.

```text
CRTAUTL AUTL(PEDIDOS) DOMAIN(*DATABASE)
ADDAUTLE AUTL(PEDIDOS) DOMAIN(*DATABASE) USER(OPER01) AUT(*USE) REV(1)
GRTOBJAUT OBJ(VENTAS/CAB) OBJTYPE(*FILE) AUTL(PEDIDOS) DOMAIN(*DATABASE)
DSPAUTL AUTL(PEDIDOS) DOMAIN(*DATABASE)
DSPOBJAUT OBJ(VENTAS/CAB) OBJTYPE(*FILE)
```

Review pending changes and choose `COMMIT` or `ROLLBACK` before managing
objects, queues or permissions. `CRTOUTQ`, `HLDOUTQ`, `RLSOUTQ`, `HLDJOBQ`,
`RLSJOBQ` and `CHGJOBQ` operate outside SQL transactions. Check queue state
after a failed post-change verification. Coordinate reductions in authority
first. Affected SQL sessions can close and lose uncommitted changes even
if the authorization change later fails.

During a transaction, `L400DSPJRN` and `L400JRNRCV` with `OP(LIST)` or
`OP(HISTORY)` show committed changes only. End the transaction before
creating or deleting receivers. For a re-registered operator, follow
[UID recovery](BACKUP_RESTORE.md#restoring-authority-after-a-uid-change)
only after checking both IDs and the person's identity.

## System values

Use `GO DEFINE` option 1 or `WRKSYSVAL`. Standard operators have read access.
At the administrative console use option 2 on an editable value, review the
proposal, then press F10 to confirm or F12 to cancel. Refresh stale values
before deciding. Check the result in `WRKSYSSTS`.

| Value | Meaning |
| --- | --- |
| `QSYSNAME` | System name of 1–10 letters or digits starting with a letter |
| `QDATEFMT` | ISO, DMY or MDY |
| `QTIMZON` | UTC or a fixed operator clock offset from -1200 to +1400 |
| `QSTGLOWLMT` | Warning threshold of 1–50 percent free space |

The installation clock, audit timestamps and expiration times use UTC.

## Services and network

Use local interactive QSECOFR with `*ALL` on `QSYS/L400OPS` for service
changes. End the job's SQL transaction first. `DSPLOG` displays up to 64
UTC operation events. For one job use its job log. After an error or lost
reply inspect current status and events before retrying.

- `L400OPS OP(ENDSSH) CONFIRM(*YES)` stops new connections until `STARTSSH`
  or IPL. Use `SIGNOFF` for established sessions.
- `L400OPS OP(STARTSSH) CONFIRM(*YES)` requires the enrolled interface,
  keys and profiles. Stay on the local console if it fails.
- `L400OPS OP(STATUS)` displays interfaces and the network revision, which
  is independent of the system values revision.

### Trial a network address

Keep local console access. Replace the example interface, address and
revisions with actual values. Use IPv4 for optional gateway and DNS or
`*NONE` to omit them. An existing third-party resolver is protected.

```text
L400OPS OP(SETNET) IFC(ETH0) ADDRESS(192.0.2.10/24) GATEWAY(*NONE) DNS(*NONE) REVISION(0) CONFIRM(*YES)
```

1. Verify `PENDING` and the new revision. To cancel before reboot use
   `L400OPS OP(CANCELNET) REVISION(1) CONFIRM(*YES)` with that revision.
2. Review sessions, shut down with `PWRDWNSYS` and boot again. Verify
   `TRIAL` in `L400OPS`. Restarting the service during that IPL keeps the
   trial active. Test connectivity and another operator's access.
3. If successful use the displayed revision, for example
   `L400OPS OP(ACCEPTNET) REVISION(2) CONFIRM(*YES)`. Confirm `CONFIRMED`
   and check history for `ACCEPTNET COMPLETED`.
4. If unsuccessful reboot from the console without accepting. The next
   IPL restores the last confirmed configuration or the installer settings.
   Verify `ROLLBACK` in history.

The address applies to one MAC-identified adapter. An address change cannot
enroll new keys. If a restored system has a different MAC, select the new
interface at the local console.

## Support and shutdown

Use `GO PROBLEM` option 6 or `L400OPS OP(SUPPORT)` for processes, kernel,
confirmed PTF level, service, catalog and policy versions, storage and the
latest installation alert. PgDn shows more. The summary excludes usernames,
network addresses, keys and free-form errors. Check `WRKPTF` for active
software and [PTF maintenance](PTF_FORMAT.md) for the rescue procedure.

Coordinate job completion and review pending messages before shutdown.
After SQL, finish any pending transaction with `COMMIT` or `ROLLBACK`.
The same job can request shutdown once the transaction ends.
Enter `PWRDWNSYS`, check the destination and press Enter to confirm or F12
to cancel. The terminal rechecks the job, QSECOFR profile and command
authority. Use `PWRDWNSYS OPTION(*RESTART)` for an orderly restart.

For an [upgrade with rollback](BACKUP_RESTORE.md#upgrade-with-rollback),
stop services, verify `SAVSYS` and use `UPDSYS` under rescue option 4 on
the new medium. Keep the original disk disconnected during the trial.
After interruption, remove the partial replica and recover the prior level
before admitting users.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
