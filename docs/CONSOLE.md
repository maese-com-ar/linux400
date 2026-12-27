# Console reference

**Waimanu Linux® distribution**

The green-screen terminal selects 80×24 or 132×27 according to the
available space. Sign-on uses the system account. The runtime determines
the job context and authorities. Check the effective `dev`, `degraded` or
`full` profile and system messages in the status area. See the
[operator guide](OPERATIONS.md) for installation, SSH enrollment, accounts,
daily checks, network changes and shutdown.

## Navigation

| Key | Usual action |
| --- | --- |
| Enter | Run a command or submit selected rows |
| Tab, Shift+Tab | Next or previous field |
| F1 | Help for the active screen, parameter or command diagnostic |
| F3 | Exit the function |
| F4 | Prompt for command parameters |
| F5 | Refresh the view and recheck access |
| F9 | Recall a command from the session |
| F10 in a command prompt | Show or hide additional parameters |
| F11 in a command prompt | Switch between field labels and keywords |
| F12 | Cancel or return |
| PgUp, PgDn | Page through results |
| Shift+F1 through Shift+F12 | F13 through F24 |

In command entry and prompts, Insert switches between inserting text and
overwriting it. The `OVR` indicator marks overwrite mode. Ctrl+E erases from
the cursor to the end of the field. Ctrl+K also moves to the next input
field or returns to the beginning of a single command. Ctrl+R restores
insert mode. None of these keys submits the form.

In program display files, use Left, Right, Home, End, Delete and Backspace
inside an editable field. Insert toggles insertion. Ctrl+R clears field
errors and restores overwrite mode. Ctrl+E and Ctrl+K erase the remaining
text, with Ctrl+K advancing to the next input. In decimal fields Ctrl+X
sets a positive sign and Alt+M sets a negative sign. Both validate the
digits up to the cursor before advancing. Tab moves without erasing.

Try `SBMJOB` with F4. The first four fields, required fields, confirmation
fields and explicitly supplied values are visible initially. F10 changes
visibility without clearing edited values. Hidden values still participate
in submission. F11 changes labels only. Use PgUp/PgDn for long forms and
help. Enter validates the form. F12 cancels without executing the command.
A syntax error or unknown keyword leaves the original command available for
correction. F1 on a failed submission shows the diagnostic and recovery steps.
F1 also explains CPF errors on the current screen or the job status line.
An active prompt error takes priority. For a service error with a
[SQLSTATE code](https://www.postgresql.org/docs/current/errcodes-appendix.html),
the guidance distinguishes missing files, insufficient authority, record
constraints, lock conflicts and uncertain transaction outcomes. Opening
help leaves the request and transaction untouched.

Follow the active footer for exceptions. In a display form's help or error
dialog, PgUp and PgDn page through the text. Enter dismisses the dialog
without submitting the underlying form. Esc cancels the operation.

`WRKLIB`, `WRKOBJ`, `WRKACTJOB`, `WRKUSRPRF` and `DSPOBJAUT` process marked
rows in screen order. Return from a detail to continue. Destructive
operations require individual confirmation. Canceling an entry or
confirmation, a failed operation or a changed identity stops the rest.
Refresh tracks the selected target where possible. Job lists defer
automatic refresh while options or dialogs are pending.

An authenticated screen uses the current service session. If access is
revoked or the connection fails, recheck the target before proceeding.
Never resubmit a write merely because the reply was lost. An explicit
local development session uses different storage and job identifiers.

### Installed power controls

`PWRDWNSYS` requests a controlled shutdown. `OPTION(*RESTART)` selects
a restart. Review the exact action on the installed QSECOFR console.
Enter confirms and F12 cancels. `CONFIRM(*YES)` still requires a separate
keystroke. The service checks the active job and current grants. An API
request can only review the action. Live and container sessions cannot
power off a host through this command.

### Initial menus

Create a private `*MENU` in a permanent library with change authority.
Use your assigned UID in the profile change. The example uses 1001.

```text
CRTMNU MENU(QGPL/MYTOOLS) TEXT('My tools') OPTIONS('[{"number":1,"label":"Jobs","command":"WRKACTJOB"},{"number":5,"label":"Review report","command":"CALL PGM(QGPL/REPORT)"}]')
DSPMNU MENU(QGPL/MYTOOLS)
GO MENU(QGPL/MYTOOLS)
CHGUSRPRF USRPRF(*CURRENT) UID(1001) INLMNU(QGPL/MYTOOLS) CONFIRM(*YES)
GO MENU(*INL)
```

Use 1 to 11 entries with unique numbers from 1 through 89. Option 90 signs
off. Navigation commands use the current job and its authorities. The
[menu definition](../libl400/src/menu.rs) lists accepted commands and
parameters. A saved `CALL` opens the command prompt for review. F12 cancels.

The next sign-on selects the saved menu. A renamed, replaced or inaccessible
object returns the operator to `MAIN` with a diagnostic. The terminal checks
access and identity again when selecting a number. Use `INLMNU(MAIN)` to
reset the preference. The profile change requires a separate command and
cannot be combined with password, status or special authority changes.

### Source browser and editor

`STRPDM` lists authorized libraries. Use `STRPDM LIB(APP)` to open
its source files directly. `STRSEU FILE(APP/QCLSRC) MBR(START)` opens a
member with the revision that the editor must present on save. A revoked
editor grant or a newer revision stops the write. Review the current
member before retrying.

### Application commands

An operator with change authority on a persistent library can bind a
private command to a managed native program in that library. Use distinct
names of up to ten characters. The example assumes an existing report
program that takes two character arguments.

```text
CRTCMD CMD(APP/SHOW) PGM(APP/REPORT) TEXT('Order report')
WRKCMD CMD(APP/SH*)
DSPCMD CMD(APP/SHOW)
CHKOBJINT OBJ(APP/SHOW) OBJTYPE(*CMD)
APP/SHOW PARM('Open orders' 'North')
```

Enter the qualified name and press F4 to edit the optional `PARM` list.
Shared commands keep their unqualified names. The job checks current
access to the library, the command, `CALL` and the program. It never
adopts the owner's authority. Only managed native CL, C, COBOL and RPG
images are supported. Use `CALL` for a job plan or terminal channel.

An application command retains the original program identity. A replacement
with the same name cannot receive a call until you review the new program
and recreate the command. Include the program in the same library save.
Check grants again after recreation.

### Libraries and records

Use `WRKLIB` to review the authorized inventory. Specify `LIB(APP)` for
one name or `LIB(APP*)` for a prefix. The other selectors are `*ALL`,
`*ALLUSR`, `*CURLIB` and `*LIBL`. F5 repeats the selected query and
F17 narrows its result locally. Clearing F17 keeps the original selection.
Option 2 changes the
current library, 3 lists its contents and 5 displays its attributes.
`DSPLIB LIB(APP)` displays accessible objects from both storage providers.
`ADDLIBLE LIB(APP) POSITION(*LAST)` appends to the list. To replace the
list, use `CHGLIBL LIBL(APP QGPL QSYS)`. Check the result with `DSPLIBL`.

In a configured database session, option 4 requires F10 to remove **one
empty library**. Enter leaves the confirmation open. F12 cancels. The
service checks the reviewed ID, `*ALL` on QSYS and the library, every
database object, filesystem entries, active selections, scheduled work and
job descriptions. A name change or replacement invalidates the selection.
There is no recursive delete. System and temporary libraries are reserved.
For command entry use `DLTLIB LIB(APP) OBJID(reviewed-id) CONFIRM(*YES)`
only after reading the current ID with `WRKLIB`.

Use `F4` for the record fields accepted by the configured service.
`CRTPF` accepts field definitions, DDS or source members. For `WRTPFM`
supply a quoted JSON object in `VALUES` or use `KEY` and `DATA` for the
two-column format. Review the file and member before changing `CONFIRM`
on `CLRPFM`. The underlying program interface still accepts an omitted
confirmation. `STRSQL` accepts raw SQL or one `STMT` parameter.
`RUNSQL SQL('SELECT 1')` requires access to both SQL commands. Use
`STRCMTCTL`, then `COMMIT` or `ROLLBACK` in the **same session** for
related SQL and record changes. These three commands take no arguments.
A new shell process starts a different job. F12 only exits the prompt.

`DSPPFM FILE(ORDERS) LIB(APP) MBR(*FIRST)` selects the same target as
`DSPPFM FILE(APP/ORDERS)`. Use either spelling. An unqualified name without
`LIB` uses the job library list. The default is `LOCK(*NONE)`. To review
and edit with record locks, start commitment control, then request
`LOCK(*UPDATE)` with change authority. F5 repeats that request. Option 2
submits the edited JSON values for the selected relative record number.
Return to command entry and commit or roll back in the same job to release
the locks. Review active file overrides with `DSPOVR` first.

The database editor checks the displayed revision even without a lock.
If another job changed the row, the update affects zero rows and reports
SQLSTATE `02000`. Press F5 and compare the current values before editing
again. A logical file has no editable revision. Select its physical file.
For a command client use `DSPPFM FILE(APP/ORDERS) DETAIL(*EDIT)`, then
pass the exact `*REVISION` value in `REVISION('value')` along with `RRN`
on `WRTPFM`. An ordinary read returns the original columns. Omitting the
revision on a direct write leaves concurrency control to the caller.
Record input accepts a single JSON object with unique field names.
Use a string for an exact amount and JSON null for a missing value.

Use the arrow keys or Page Up and Page Down to move through records.
Option 5 shows all fields, including text that does not fit in the table.
Text appears in quotes. An unquoted `null` is a database null. F12
returns to the selected record. F10 and F11 move between columns.
F17 accepts a filter such as `NAME=Garcia`. Field names ignore case.
The text must match the case of the stored value. Clear the filter
and press Enter to show all rows from the current query.

### Objects with the same name

In a database-backed session a program and a physical or logical database
file can share a library and name. `WRKOBJ OBJ(APP/SALES)` lists each
authorized object separately. Select option 5 for details. Use
`DSPOBJD OBJ(APP/SALES) OBJTYPE(*PGM)` for the program or `OBJTYPE(*FILE)`
for the file. `CALL` selects the program and record commands select the file.
Use an explicit type for `CHKOBJINT`, `CHGOBJD`, `RNMOBJ`, `CPYOBJ` and
`DLTOBJ` when names coincide. Each object retains its own identity and
authorities. A source file or another filesystem object still needs a
distinct pathname.

### Retiring an application file

Review the exact object in `WRKOBJ` or `DSPOBJD`. Check references and
retain a verified backup. Stop jobs using the file. Only use this action
to retire an object you have reviewed. Option 4 in the object browser
retains the selected type and identity for confirmation.

For a source file, first inspect `WRKMBRPDM FILE(APP/SOURCE)`. Remove
each obsolete member separately with its current revision. The service
will refuse to remove a source directory containing any entry. The two
values in angle brackets below come from the current member and object.

```text
DLTMBR FILE(APP/SOURCE) MBR(OLD) REVISION(<revision>) CONFIRM(*YES)
DLTOBJ OBJ(APP/SOURCE) OBJTYPE(*FILE) OBJID(<id>) CONFIRM(*YES)
```

The same typed `DLTOBJ` form accepts a display or printer format, a binding
directory or a service package file. It requires `*CHANGE` on the library
and `*ALL` on the object. A replacement ID, an attached authorization list
or an extra link to a regular file blocks the request. Database files
continue to follow their database dependency checks.

### Selective recovery

For selective recovery enter `GO BACKUP`. Open `WRKSAVF`, select an
unchecked row with 5, then supply the original SHA-256 receipt. Options
6 and 7 on the list open the restore prompts. On the `BACKUP` menu, use
7 to list journal receivers, 8 to inspect commit times and 9 to recover
one PF into QTEMP. See [journal review](BACKUP_RESTORE.md#review-one-file-from-its-journal)
before confirming a recovery.

## Jobs and scheduling

### Inspect connected jobs

Use `WRKACTJOB TYPE(*INTERACT)`, option 5 on the User Tasks menu or F9
from the batch list. This read-only view is limited to the same authenticated
UID and profile. `ACTIVE` covers a request and its delivery. `WAIT` means
the connection is waiting for input. The function column shows a catalog
command name or `OTHER`. Use `JOB` and `USER` to filter. Sort by
`SEQ(*JOBNBR)`, `*JOB`, `*USER` or `*STATUS`.

Enter 5 for details or 10 for the job log. F10 also opens the log from
detail. A drill-down checks the session ID again, even if the number
has been reused. Use `WRKJOB JOB(*)` or `DSPJOBLOG JOB(*)` for your current
connection. Supply `TYPE(*INTERACT)` with a numbered interactive job.
An unqualified number selects a batch job by default.

The interactive log contains command observations without arguments.
`FROM` starts at an event sequence. `MAXENT` limits each page to at most
128 events. Page Up and Page Down scroll within a page. F7 and F8
move between pages up to the original review endpoint. F5 starts a new
review. Use `L400DSPSESSIONLOG SESSION(*ALL)` for retained histories.

An interruption can leave a private temporary file in `.interactive-logs`.
On restart, the service keeps up to 1,024 such files from its two writers.
It never reads their contents or replays a command from them. Only committed
history appears in the inventory. Leave the directory unchanged while the
service runs. A missing or changed temporary file invalidates the inventory.

### Submit and inspect

The `SBMJOB` form takes `CMD(CALL PGM(...))`, `JOB` and `JOBQ`. The
authenticated user is fixed. Record the returned durable job number.
The command line also supports job descriptions, routing and scheduling.
An admitted batch job can outlive its submitting connection.

- `WRKACTJOB` lists active batch jobs. Filter by `SBS`, `USER` and `JOB`.
  A bare subsystem name selects QSYS. Use a name, number or
  `number/user/name` for the job. Only jobs already visible to the
  authenticated user qualify. F4 reopens the query and F5 retains its filters.
  Use `SEQ(*JOBNBR)`, `*SBS`, `*USER`, `*JOB` or `*STATUS` for ascending order.
  `SEQ(*CPU)` sorts by cumulative process CPU milliseconds and `SEQ(*STG)`
  by estimated resident KiB. Both put the largest observation first and
  unavailable samples last. F11 shows the selected process measurements.
- `WRKUSRJOB USER(*CURRENT)` or
  `WRKUSRJOB USER(*ALL)` includes authorized pending work and history.
  Use 3 to hold, 6 to release, 4 to request termination and 8 for detail.
  The screen rechecks eligibility at confirmation. An accepted request
  does not establish that a process has exited.
- `WRKJOB JOB(77)` shows job details. F11 and F12 cycle through tabs.
  Use `WRKJOB JOB(000077/OPERATOR/CLOSE)` to require a matching job number,
  user and name. The same selector works with `DSPJOBLOG`, `HLDJOB`,
  `RLSJOB`, `CHGJOB`, `ENDJOB` and `RCVJOB`. A mismatched qualifier stops the
  operation. The number is the durable submission number, independent of PID.
  CPU time and estimated RSS are observations. **Database** reflects the
  worker's database at job start. **Log** includes commands, outcomes and
  potentially incomplete intentions. **Spool** checks the original job,
  session, queue, subsystem and current output access.
- **Wait** uses `L400DSPWAIT JOB(77)` for state, queue and message number.
  Closing it leaves the wait intact. `HISTORY_REMOVED` means the reply
  is no longer available. Historical session IDs cannot resume a worker.
- `ENDJOB JOB(77) OPTION(*IMMED)` with the reviewed job number also cancels SQL
  waits. Check committed effects before [acknowledging an interruption](OPERATIONS.md#interrupted-jobs).
  A disconnected caller, deadline and explicit cancellation have different
  outcomes.

For a legacy attempt without a queue binding, the original UID and profile
with current `*ALL` on QSYS can run `L400DSPLEG JOB(77)`. Check logs,
possible launches without a recorded PID, descendants and durable effects.
Use the returned library ID and review hash in
`L400RCVLEG JOB(77) LIBID(id) REVIEW(hash) CONFIRM(*YES)` only after review.
Acknowledgment leaves the job interrupted and unbound. It neither launches
nor kills a process.

### Register queues and subsystems

Creation and scheduler registration are separate. Replace the example
IDs with the persistent `OBJECT_ID` values returned by creation.

```text
L400CRTSBSD SBS(QSYS/MYSBS)
L400CRTJOBQ JOBQ(QSYS/MYJOBQ)
L400ADDSBSD SBS(QSYS/MYSBS) OBJID(sbs_id) MAXACT(1)
L400ADDJOBQE JOBQ(QSYS/MYJOBQ) OBJID(queue_id) SBS(QSYS/MYSBS) SBSID(sbs_id) MAXACT(1)
```

Registration starts the subsystem in stopped state and the queue on hold.
`MAXACT` accepts 1–64. Use `WRKSBS` and Enter to inspect visible
registered queues, or `DSPSBS SBS(QSYS/MYSBS) OBJID(sbs_id)` for a
reviewed identity. Omit `OBJID` for an initial inquiry. Counts include
only authorized bindings. The configured maximum describes capacity.
Press F6 on the list or detail to filter active jobs by that subsystem and
its captured object ID. A replacement with the same name fails the query.

```text
WRKACTJOB SBS(QBATCHSBS) USER(*CURRENT) SEQ(*CPU)
WRKACTJOB JOB(000077/OPERATOR/CLOSE) SEQ(*STG)
```

The existing `L400WRKSBS` and `L400DSPSBS` names remain available.

Submit with `JOBQ(MYJOBQ)`. Both `STRSBS SBS(MYSBS)` and
`RLSJOBQ JOBQ(MYJOBQ)` are required for dispatch. The worker rechecks
captured IDs at launch. For ordinary queued or held jobs,
`CHGJOB JOB(77) JOBPTY(20)` changes dispatch priority within 1–99.
It leaves execution priority unchanged and excludes series and cursor jobs.

To retire an unused queue, first hold it and verify there are no jobs,
history or dependent job descriptions. Use `L400RMVJOBQE` with `JOBQ` and
reviewed `OBJID`, then `L400DLTJOBQ` with the same values and `CONFIRM(*YES)`.
For an unreferenced subsystem without queues, use `ENDSBS`, `L400RMVSBSD`,
then `L400DLTSBSD` with the reviewed ID and confirmation. Removing a
registration retains the object. Deletion never purges references.
The bootstrap objects QBATCH and QBATCHSBS have their own lifecycle.

### Job descriptions, classes and routes

Use `L400CRTCLS` and `L400DSPCLS` for classes, `L400CRTJOBD` and
`L400DSPJOBD` for job descriptions. `SBMJOB JOBD(LIB/OBJ)` captures
defaults and limits while retaining the authenticated identity.
Current descriptions pin the default queue ID. Overriding `JOBQ` still
requires a valid default dependency. Older unpinned v1 descriptions remain
readable but cannot admit new work.

1. Review `L400DSPDEF OBJ(QGPL/MYDESC) OBJTYPE(*JOBD)` or specify `*CLS`.
   Record `OBJID` and `DIGEST`. Each revision creates a new object under an
   unused name. It needs `*USE` on the source and dependencies and `*CHANGE`
   on the target library. Ownership and grants are separate.
2. Use `L400REVCLS FROMCLS(QGPL/OLD) CLS(QGPL/NEW) OBJID(id) DIGEST(hash) CONFIRM(*YES)`.
   Adjust `CPUSEC`, `MEMMB`, `TIMEOUT` or `RUNPTY` as needed. `RUNPTY` accepts
   `*INHERIT` or 1–99, highest priority first. It cannot grant privileged
   scheduling.
3. For `L400REVJOBD` supply `FROMJOBD`, `JOBD`, reviewed ID and digest and
   confirmation. Omitted values are inherited. Options include `JOBPTY`,
   `CURLIB`, `INLLIBL` and `AGESTEP` (1–1,000 eligible dispatches per
   priority point or `*NONE`). A queue change requires `QUEUEID`. A class
   change requires `CLSID` and `CLSDIGEST`. Revising v1 requires an
   explicit queue and ID.
4. To remove an unused definition use `L400DLTJOBD JOBD(QGPL/MYDESC)`
   or `L400DLTCLS CLS(QGPL/MYCLASS)` with `OBJID(id) DIGEST(hash) CONFIRM(*YES)`.
   The object requires `*ALL` and its library `*CHANGE`. Job history,
   dependent descriptions and descendant revisions retain their references.

Use `L400CRTRTG` with reviewed subsystem and class identities and explicit
confirmation, `L400DSPRTG` for inspection and `L400DLTRTG` with current ID,
digest and confirmation for removal. Supplying `RTGDTA` on `SBMJOB` requires
a job description and authority on the matching route. Omitting it skips
route selection.

### Scheduled work

Omit timing fields for immediate submission. For scheduled work use
`AT(YYYY-MM-DDTHH:MM:SS)`, `TIMEZONE` with an explicit IANA zone,
`MISSED(*RUNONCE)` or `MISSED(*SKIP)`, and `GRACE` in seconds from 0
through 86,400. A missing local hour is invalid. For a repeated hour use
`FOLD(*FIRST)` or `FOLD(*LAST)`. The default rejects ambiguity. Check the
resolved UTC time, offset and policy in `WRKJOB`.

| Recurrence | Submission and controls |
| --- | --- |
| Finite | Add `REPEAT(*DAILY)` or `REPEAT(*WEEKLY)` and `COUNT(2)` through `COUNT(32)`. The entire series must have valid local times. Use `L400DSPSER SERIES(first_job)` and `L400CTLSER` with that series number. |
| Ongoing | Use the same recurrence with `COUNT(*UNBOUNDED)` and `WINDOW(1)` through `WINDOW(32)`. The window bounds pending and uncertain jobs only. Inspect `L400DSPCUR CURSOR(id)` and use `L400CTLCUR` with that ID. |

Controls require current queue and subsystem `*ALL`, `ACTION(*HOLD)`,
`ACTION(*RELEASE)` or `ACTION(*CANCEL)`, the latest `REVIEW(token)` and
`CONFIRM(*YES)`. Requery after concurrent changes. Series controls affect
pending jobs and reject active or uncertain members. Cursor controls also
govern future generation. Ending a single job leaves the cursor active.
Check `ORIGINAL_AUTH_CURRENT` because generation depends on the original
submitter's authority.

### Runtime limits and reservations

The runtime's `--batch-execution-seconds` accepts 1–120 seconds, default 30.
`SBMJOB` cannot override it. The effective ceiling is the lower of that
captured value and class `TIMEOUT`. Class versions 1 and 2 allow at most
30 seconds. Later classes support up to 120. `WRKJOB` shows both ceilings.

`L400DSPBUD SCOPE(*JOBQ) OBJ(QSYS/QBATCH) OBJID(id)` displays limits and
reservations. Also supported are `*SBS` and `*USRPRF`. Use `L400CHGBUD` with
the reviewed identity, `ASMB` of 64–1,048,576 MiB or `*NONE`, and
`CONFIRM(*YES)`. Profile changes also require the current `UID` and allow
`MAXACTIVE` of 1–1,024, `*KEEP` or `*NONE`. Current `*ALL` is required.

Reservations sum declared class `MEMMB`. Starting, running, held-running
and ending jobs reserve capacity. Interrupted jobs retain it until reviewed.
An active memory ceiling requires classified work. Oversized submissions
fail before receiving a number. Earlier pending jobs wait for capacity.
Limits cannot be lowered below existing reservations. These values measure
declared address space independently of actual RSS or kernel enforcement.

### Logical pools

**Use changes only in an isolated test environment.** The physical pool
backend is unavailable. A pool configuration blocks dispatch before launch,
even after removing all nodes. `WRKPOOL` alone queries without creating a
configuration. Open it directly or with `GO CMDSYS` or `GO GENERAL` option 8.
Use F4 and PgUp/PgDn to review the full token. Administration needs command
`*USE` and `*ALL` on all registered job queues and subsystems.

Each change requires a fresh `REVIEW` covering the scheduler and pool stores
and explicit confirmation. Replace every token, generation and job number
with the reviewed values.

```text
WRKPOOL
WRKPOOL ACTION(*CRT) POOL(SYSTEM) CPUUS(200000) MEMMB(256) HIGHMB(192) PIDS(128) CPUWGT(100) IOWGT(100) REVIEW(token) CONFIRM(*YES)
WRKPOOL ACTION(*CRT) POOL(BATCH) PARENT(SYSTEM) PARGEN(parent_generation) CPUUS(100000) MEMMB(128) HIGHMB(96) PIDS(64) CPUWGT(100) IOWGT(100) REVIEW(token) CONFIRM(*YES)
WRKPOOL ACTION(*ROUTE) JOBQ(QBATCH) POOL(BATCH) GEN(generation) REVIEW(token) CONFIRM(*YES)
WRKPOOL ACTION(*RECONCILE) JOB(number) REVIEW(token) CONFIRM(*YES)
```

`*CHG` requires all limits and generation. `*UNROUTE` requires the queue.
`*RMV` requires an empty, unreferenced node and its name and generation.
`CPUUS` uses a 100,000 μs period. Memory limits use MiB and `PIDS` counts
tasks. Unassigned capacity is the difference between configured limits.
`*RECONCILE` can release only an exact failed launch association without a
process. `RETAIN` means the association cannot safely be released.

## Data areas and queues

Use `CRTDTAARA` to create, `CHGDTAARA` to change, and `DSPDTAARA` or
`RTVDTAARA` to read a value.

- `TYPE(*CHAR)` accepts fixed printable ASCII of length 1–2,000. Spaces
  are preserved. `POS` and `LEN` select a range.
- `TYPE(*LGL) LEN(1)` accepts exactly 0 or 1 as a whole value.
- `TYPE(*DEC) LEN(18 2)` specifies precision and scale. Decimal operations
  use whole values without `POS` or a partial length.

`DSPDTAQ` displays bytes and order without consuming entries. F5 rechecks
access and F21 toggles five-second refresh. F6 prepares a send. F7 confirms
consumption of the current FIFO head. F12 cancels.

For keyed queues, F8 sets a hexadecimal search key using two digits per
byte. Tab cycles `EQ`, `NE`, `LT`, `LE`, `GT` and `GE`. The viewer shows
actual keys in key order and FIFO order within a key. F7 takes the first
current match, which can change after the preview. Check the consumed
`KEYHEX` against `SEARCH_KEYHEX`. F6 always sends to the exact threshold
key. No keyed operation proceeds without the key. `RCVDTAQ` also supports
`PEEK`. After an uncertain result check queue state before further action.

## Messages

Use `GO OPERATOR` or option 10 under General System Tasks. Options 1 to 3
open pending inquiries, unattended messages or the complete history of
`QSYS/QSYSOPR`. Option 4 prompts for a new message. Supply the type, text and
a unique retry key. Selecting the menu alone never sends a message. The
same menu opens active jobs, subsystems, queues, writers, system status,
recovery and installed operator events. Each command checks its own
authority. Installed events require the operations service.

Enter a qualified queue or use a filtered command.

```text
DSPMSG MSGQ(QGPL/MIQ) MSGTYPE(*INFO) ATTENDED(*NO) SEV(40)
```

This selects unattended informational messages of severity 40 or higher.
For inquiries use `STATUS(*PENDING)` for unanswered requests and
`STATUS(*ANSWERED)` for replies. An answered inquiry remains unattended until
the recipient acknowledges it. The two filters are independent.
Use `*ALL` for type or attendance, severity 0 for all levels, and an optional
`MSGKEY` for one number. F4 keeps the current criteria. Finish pending row
actions first. F5 rechecks identity, filters and authority. A concurrent
change can invalidate the selected message.

| Option | Effect |
| --- | --- |
| 5 | Review text, historical origin and reply. PgUp/PgDn scroll. F12 continues selected rows and Esc cancels the batch. |
| 6 | Review and confirm a UTF-8 reply of 1–2,048 bytes. Reply authority is checked separately. |
| 7 | Acknowledge answered inquiries or informational and diagnostic messages. Sets attendance while retaining contents and capacity usage. |
| 4 | Remove attended history after administrative review. Requires current `*ALL` and no active wait. |

F8 in detail or `L400DSPMDE MSGQ(QGPL/MIQ) MSGKEY(123)` shows recorded
send, reply and acknowledgment actors for a live message. Missing values
stay unknown. The service retains the original message severity, source
IDs and any known acknowledgment time.

`RCVMSG` with `RMV(*NO)` reads the oldest match or a positive message
number. `WAIT` accepts 0–30 seconds. `EMPTY` and `TIMEOUT` are status
results. Reading leaves the message unacknowledged and in place.
`RMV(*YES)` requires an explicit number and `KEY` with neutral filters.
`L400DLTMSG MSGQ(QGPL/MIQ) MSGKEY(123) KEY(request_id)` retains the
decision and audit identity while discarding content. An identical send
after removal returns the original number and `REMOVED`. The retired
decision limit is 4,096. `L400WAITMSG` cannot return a removed reply.

### Retention and authority review

F6 opens `L400RTNMSG` with `OP(*PLAN)` for the **whole queue**, regardless
of display filters. Choose `KEEP` from 0 through 64. Optional `BEFORE` is
an absolute acknowledgment cutoff in Unix milliseconds. Inspect the
queue ID, full plan digest, counts, capacity and every selected number.
Planning requires administrative authority. F12 returns without changes.
Applying requires `OP(*APPLY)`, matching policy and `OBJID`, `PLAN`,
a durable `KEY` and `CONFIRM(*YES)`.

`L400DSPGRANT OBJ(...)` inspects message queue grants. `L400AUTPLAN` with
`OBJ`, `PLAN` and `OP(PREPARE)` or `OP(DISPLAY)` reviews immutable proposals
without activating them. Both need queue `*ALL` and library `*USE`.
`GRTOBJAUT` and `RVKOBJAUT` wait up to one second for the exclusive catalog
lock. On contention `CPF3202` means the requested change did not run.

### Message definitions

Use `CRTMSGF`, `ADDMSGD` and `DSPMSGD` for cataloged messages. In
`SNDPGMMSG` use `MSGF` and `MSGID` with `TOMSGQ` and `KEY`, keeping
literal `MSG` and `MSGTYPE` out of that form. Templates use `PARMS`,
`{n}` and text arguments `ARG1` through `ARG8`. CL's C backend accepts
complete seven-character literal CPF identifiers in `MONMSG`. `CPF0000`
is the explicit generic filter.

## Spool and writers

`WRKOUTQ` lists accessible queues, including empty queues. It reports
only the files you can inspect. F4 accepts `OUTQ(LIB/*ALL)` or one queue.
Use 5 to open its files, 3 to hold dispatch or 6 to release dispatch. F10
confirms a change. F12 cancels it. These actions check the selected name
and object ID. F5 refreshes the list. A result over 256 queues requires
a narrower scope.

`WRKSPLF` accepts `OUTQ`, `SPLF` and `JOB` filters. Specify a job number or
`number/user/name`. F6 selects a queue unless the parent list supplied an
`OUTQID`. In that case use F12 to return and select another queue.
`DSPSPLF` uses the durable file number. The viewer checks byte count
and digest. F5 reloads. F12 continues queued options and Esc cancels them.
Each action rechecks ownership, queue and current authority.

| Option | Action |
| --- | --- |
| 2, 3 | Hold or release output |
| 4 | Confirm cancellation individually. The command form `DLTSPLF` requires `CONFIRM(*YES)`. |
| 5 | Display contents |
| 6 | `CPYSPLF SPLF(123) TOFILE(QGPL/EXPORT)` copies to a PF uniquely keyed by `SPLF` with CHAR fields `SPLF(20)`, `SHA256(64)` and `PAYLOAD(65536)`. |
| 7 | `CHGSPLFA SPLF(123) OUTQ(QGPL/REPORTQ)` moves ready or held output without resending. A hold stays in effect. |
| 8 | `CHGSPLFA SPLF(123) RTNDAYS(14)` extends retention by setting 1–3,650 days. Expiration still requires explicit deletion. |

For `CHGSPLFA` select exactly one of `STATUS`, `OUTQ` and `RTNDAYS`.
Moving needs `*CHANGE` on the destination. The producer needs `*CHANGE` on
the source queue and another operator needs `*ALL` there. Number, producer,
payload and admission key stay intact.

Use qualified queues with `WRKOUTQ`, `DSPOUTQ`, `HLDOUTQ` and `RLSOUTQ`.
`CRTOUTQ` creates a queue. `DLTOUTQ` requires the reviewed `OBJID`,
confirmation and no retained spool or writer references. Check dependencies
before a rename or owner change. `L400SPOOL` accepts an explicit queue,
stable key, inline text and optional output name.

### Synthetic writers

`WRKWTR` or `L400DSPWTR` opens the authenticated writer view, also available
from `GO GENERAL` option 6. These writers use synthetic destinations only.
`Delivered` records a test result without proving physical printing.

- F6 prepares a writer name, qualified output queue and destination label.
  Check the current queue identity and confirm to create it stopped.
- Options 1, 2 and 3 start continuous operation, request a stop or dispatch
  once. Option 5 shows metadata. Controls require the original owner and
  current queue `*ALL`. A continuous worker stops on disconnect or shutdown.
  A later session cannot adopt it.
- For `Interrupted` claims, review evidence before option 6 to confirm
  delivery with proof or 7 to cancel the claim. Both require a second
  check and confirmation. F12 cancels the confirmation.

## System values

Use `WRKSYSVAL` option 5 for details and option 2 or F4 for editing.
Only an interactive service owner with `*ALL` on `CHGSYSVAL` can apply
changes. End any transaction first. Compare the old and new values and
use F10 to confirm, F12 to discard or F5 to refresh the revision.

For revision 0, `CHGSYSVAL SYSVAL(QTIMZON) VALUE(-0300) REVISION(0)` sets
the operator clock offset. After a lost reply recheck `WRKSYSVAL`. Restore
a damaged configuration from a verified backup. See [system values](OPERATIONS.md#system-values)
for the supported settings and `WRKSYSSTS` for resulting time and space.

## Source members

In `WRKMBRPDM` choose the library and source file. To list a subset use
`WRKMBRPDM FILE(APP/QCLSRC) MBR(ORD*)`. An exact name includes its
extension when present. The default `MBR(*ALL)` lists all members.
F6 creates a member.
Specify an extension such as `CALC.RPGLE`, `DRIVER.CLP`, `FIX.C`, `SAY.CBL`,
`INPUT.DSPF`, `LIST.PRTF` or `TOTAL.SQL`. Row options run in screen order.
Use 2 to edit, 5 for read-only source, 14 to compile and 16 to run a
cataloged program. Display and printer formats never call a program of
the same name.

### Editor and diagnostics

- F3 saves on exit. With changes pending, F5 or F12 asks for confirmation.
  Enter discards changes and F12 keeps editing. A failed save leaves the
  editor open. Ctrl+Z restores the editing snapshot.
- F13 goes to a line, F16 searches and F7 displays saved compilation
  references. F4 opens compiler options. F14 saves and compiles. F15
  jumps to the next diagnostic by line and column.
- For an RPGLE member, F21 (Shift+F9) inspects the current buffer including
  unsaved changes. Choose 1 for free format or 2 for column format.
  Navigate with arrows, Home, End or paging keys. Tab switches between one
  exact symbol and all symbols. Enter jumps to source. F4 changes format
  and F3, F12 or Esc closes the lookup. This is a static query limited to
  65,536 bytes of pure RPG without SQL or file operations.

### Local calculation preview

Open F22 (Shift+F10) on the current source. The preview reads unsaved edits
without compiling, invoking an installed program or performing external I/O.
Isolate a calculation if a statement requires the service.

- For CL, C and free-format COBOL select a statement with the arrows.
  F9 toggles a breakpoint, F5 continues and F6 executes one statement.
  `>` marks the next instruction. Tab switches between source and variables.
- For RPG use F9 for free or F10 for column format before starting. The
  interpreter uses declaration initializers. Set breakpoints with F9 and
  run with F5. While paused, F11 steps in, F10 steps over, F6 leaves the
  procedure, F5 continues and F12 or F3 stops execution. The local profile
  excludes SQLRPGLE, `DCL-F`, `EXEC SQL` and external calls.

F1 shows help without advancing. F12 returns from the finished preview.
Use F14 separately to save and compile the actual member.

### SQL members and output

For SQL members options 14 and 16 open the editor. F14 requests confirmation,
F12 resumes editing and F10 saves, checks the revision and submits the whole
member to the current job. Statements can modify data. Decide on `COMMIT`
or `ROLLBACK` before publishing source changes or compiling.

In `STRSQL` results use F19 for a tab-separated copy with headings. Enter
the qualified queue, for example `EDLIB/EDOUT`. Press Enter to review,
F12 to cancel or F10 to submit. Keep the spool number and check `WRKSPLF`.
Identical content in the same job and queue returns the existing receipt.

## Display and printer files

Use qualified names and a `*FILE/SRC` source with supported UTF-8 DDS.
The target must be unused and outside private QTEMP. The commands require
`*USE` on the command and source and change/add authority in the target
library. A new `*FILE` receives a new ID and `*PUBLIC *EXCLUDE`. `TEXT`
accepts up to 256 bytes. Replacement is unsupported.

```text
CRTPRTF FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT) TEXT('Report')
DSPOBJD OBJ(ORDAPP/REPORT) OBJTYPE(*FILE)
L400DSPPRT PRTF(ORDAPP/REPORT)
CRTDSPF FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)
L400DSPDSP DSPF(ORDAPP/DISPLAY)
```

The inspection commands return identity, SHA-256 and the compiled manifest.
Later member edits leave the compiled format unchanged. A cataloged
printer snapshot requires current library and object access.

### Program-generated reports

`l400::report_spool::PreparedReport` validates records, totals and page
breaks before submitting through the caller's session. Supply a qualified
queue, stable key and explicit name. The report limit is 65,536 bytes.
Oversized or invalid reports fail as a whole. Verify the returned number
with `WRKSPLF` or `DSPSPLF`. After an uncertain result inspect the queue
and key before another attempt.

`CatalogedPrinter::resolve` reads the reviewed printer file.
`ReportCollector` captures records using the C and COBOL context in
`libl400/include/l400_prtf_records_v1.h` or qualified data structures
from a completed RPG execution. `CatalogedPrinter::run_native(&plan, entry)`
checks the layout and totals and lends the ABI context for one in-process,
single-threaded invocation. The caller manages language initialization,
cleanup and explicit `submit_cataloged`. `L400PRTF` rechecks the reviewed
`OBJID`, `DIGEST` and output authority before admitting caller-rendered
text. The service does not execute DDS during submission.

```text
CRTPGM PGM(ORDAPP/PRINT) SRCFILE(ORDAPP/CSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
CRTCBLPGM PGM(ORDAPP/CBLPRINT) SRCFILE(ORDAPP/CBLSRC) SRCMBR(PRINT) RPTSRCFILE(ORDAPP/CONFIGSRC) RPTSRCMBR(SETUP)
```

For C and free-format COBOL, `SETUP` is `PRTFPGM1` JSON validated by
`report_spool::program::Config`. It records printer file, plan, producer
symbol, queue and name. Supply both report source parameters. The build
rechecks member access and revision. The compiler generates the entry
point and the producer receives the record context. Pass one explicit
submission key at execution. Exclude modules, includes and SQL. Rebuild
the configuration and program after a printer format change.

For RPG, `CRTRPGPGM` accepts `RPTSRCFILE` and `RPTSRCMBR` for `PRTFPGM2`.
Use `SRCFMT(*FREE)`, `PARMVAR` in configuration order and `RESULTVAR(*NONE)`.
Supply the key first and up to 63 typed arguments. Omitted values keep
their initializers. The program selects qualified data structures at
completion. Dynamic output, SQL, includes and modules are outside this
path. In-process producer tests alone cannot qualify installed job execution.

### Local service packages

Create a private C package with `c400c --srvpgm --service-descriptor descriptor.json`
and the applicable source and output arguments. Use the following commands
with accessible catalog files and the independently reviewed digests.

```text
CRTSRVPGM SRVPGM(APP/COUNTER) FROMFILE(APP/PACKAGE)
DSPSRVPGM SRVPGM(APP/COUNTER)
L400BNDSRV SRVPGM(APP/COUNTER) CONTRACT('contract_digest')
CRTBNDDIR BNDDIR(APP/BIND) ENTRY(APP/COBOL APP/RPG)
DSPBNDDIR BNDDIR(APP/BIND)
L400BNDSRV BNDDIR(APP/BIND) CONTRACT('manifest_digest')
```

Creation never replaces an existing package. Binding validates an explicit
contract or immutable `*FILE/BNDDIR` manifest with pinned entries. A
`*FILE/SRVIMG` source also requires a consistent image receipt and package.
`DSPSRVPGM` shows construction and image digest. Inspection and binding
do not load code or establish provenance. Local loading requires separate
review.

## Isolated Live PostgreSQL demo

Select `Waimanu Linux Live PostgreSQL demo (ephemeral)` or press D on dev or
degraded media. The installer, installed system, rescue and full profile
reject this mode. Both consoles share synthetic data and the service under
`/run/l400-live-demo`. PostgreSQL 19 uses a private Unix socket without
TCP. Reboot discards all demo data.

1. Sign in with the public live account. Submit
   `SBMJOB CMD(CALL PGM(QGPL/BATCHPG)) JOB(DBDEMO)` **once**. Record the
   returned job number.
2. Press F12 and run `WRKACTJOB`. During the roughly ten-second pause
   between writes, check for that number, DBDEMO, QSECOFR, ACTIVE and QBATCH.
3. Use option 8, then F5 until the job shows `Completed`. Check number,
   profile and PID.
4. Press F11 twice to reach **Log**. Check `LIVE-DEMO-NATIVE`,
   `LIVE-DEMO-POSTGRES-OK` and QGPL/BATCHPG. Compare the printed PID to
   **Detail** for this invocation.
5. Use F3 to return to the list and F12 for the menu. Run
   `DSPPFM FILE(QGPL/BATCHDB)`. Expect one row with ID 1 and VALUE 42.

The guest compiles the C program from BATCHSRC. The job retains QSECOFR's
request identity. The native process runs as `nobody` with no supplementary
groups, `no_new_privs`, an authenticated SQL channel and a 30-second limit.
Administrative access uses the local socket identity and job roles use SCRAM.
Treat startup or submission uncertainty as a failed demo. Preserve the first
error and avoid resubmission.

### Boot verification

`scripts/test/test_ci_iso_boot.py` uses UEFI, OVMF and TCG by default.
Use `--accel kvm` for a suitable host. Pair `--iso-sha256` with
`--source-commit` to bind the evidence to the ISO inventory. The guest uses
read-only media, disposable EFI variables and no network. The test checks
sign-on and the menu, reconstructs terminal cells from the bounded serial
log and records offsets, screenshots, versions and input digests. Use
`--postgres-demo` for the demo above. Installation, reboot and protection
checks run separately through `test_ci_iso_install.py` and
`test_installed_kernel.py`.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
