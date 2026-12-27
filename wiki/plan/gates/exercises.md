# User acceptance exercises

**Waimanu Linux® distribution**

QA runs two sessions for `full` and repeats both for `degraded`. Use one
worksheet for all 32 observations. Acceptance requires technical qualification
at G11 and a signed user decision at G12.

## Prepare the lab and the team

1. Open the [generated worksheet](System-qualification.md#generate-the-review) offline
   with JavaScript enabled. Match the source commit and both ISO SHA-256
   digests against the independent inventory. Archive the old form and generate
   a fresh one whenever either image changes.
2. Reserve an isolated lab, 80×24 and 132×27 terminals, two simultaneous
   sessions, disposable data, a verified backup and a second blank target.
   Simulate disk loss and interrupted maintenance only on replicas.
3. Assign **at least three distinct people per profile**. Each must have
   prior hands-on experience with the command and terminal workflows of
   their assigned roles and be independent of the development of the
   workflows under test. QA verifies both declarations with each person.
   One person may cover multiple roles. The same people may test both
   profiles. Each must own an exercise in a profile to count toward its minimum.
4. Use unique participant codes such as `P001` (P and three to six digits).
   Record the roles and both declarations before assigning exercises.
   Unassign a person's exercises before editing their details. Keep names,
   credentials and identifying information out of the form.

For [RC18](../rc18-qualification.md) only, the worksheet identifies these inputs.

| Input | Commit or SHA-256 |
| --- | --- |
| Source | `0be8d35fa85ec0d3b7a2bfa0f52511b8db216c21` |
| Full | `c550c11199ebabbd8d64d9af4c7a2710c0d0b8c75d8d891b8a15214330b9c989` |
| Degraded | `144333de249dd6cfd3b20dddcc65f3851028cc4b889072f1229012415d4f2b51` |

## Two sessions per profile

Check the effective profile on the console. Assign one responsible participant
to each row, even when several users are needed. Keep the protocol codes below
unchanged in the JSON record.

| Role and code | Session 1 · Normal operation | Session 2 · Incidents |
| --- | --- | --- |
| Operations (`operations`) | A01, A05, A07, A09, A11 | A05-blocked, A09-loss |
| Security (`security`) | A02, A08, A10 | A08-denied, A10-interruption |
| Programming (`programming`) | A03, A04, A06 | A06-error |

**Session 1** starts with a blank installation. Complete A01 through A11 in
order. Keep the A09 backup and record the last confirmed change before
shutdown. **Session 2** starts each incident from a known state. Record the
diagnosis, recovery, permissions and checks for partial or duplicate effects.

| Exercise | Task and expected evidence |
| --- | --- |
| A01 | Install on a blank disk. Set the time zone, date, network and access. Sign in locally and over SSH. Check the second IPL and the effective profile. |
| A02 | Create two operators and a group in WRKUSRPRF. In two sessions, change library lists, resolve identical names by type, compare QTEMP, grant access and revoke it. |
| A03 | Create members and use STRSEU to edit and build CL, C, COBOL, RPG, DDS and SQL sources. Navigate from an error, fix it, debug, call across languages and test an invalid link. |
| A04 | Enter two orders concurrently on screen. Test cancellation and insufficient stock. Compare prices and balances through SQL and record access. |
| A05 | Hold a queue, submit a closing job, release it, change priority and end a job. Check pending work, history and output after restart. |
| A06 | Use F4, F10 and F11 on a command prompt. Consult F1 on a diagnostic and follow the recovery procedure. Handle one message and allow another to escape. Reply from QSYSOPR, wait on a data queue and read a data area from the intended job. |
| A07 | Check report pages, totals, queue, hold, release and delivery. Verify that another user's report is inaccessible. |
| A08 | Compare the same authority decision through the terminal, a program and SQL. QA independently checks direct access on the host and its audit record. |
| A09 | Save an object under load and remove it from the disposable system. Restore its version, contents and authorities. Check rejection of a modified copy and review system recovery. |
| A10 | Check the signature, prerequisites and inventory. Apply the authorized lab PTF, verify the next IPL, roll back and check data and services. |
| A11 | Inspect system status, messages, values, storage and support information. Test a service and confirm local shutdown. |
| A05-blocked | Identify and end a blocked job. Check that resources are released, the outcome is recorded and the job did not run twice. |
| A08-denied | Revoke authority during an active session. Verify immediate denial and access to the audit record only by authorized users. |
| A06-error | Diagnose and correct an application error. Verify that the failed order left no debit. |
| A09-loss | Recover data and the journal on a separate machine from the preserved backup. Verify the last confirmed change. |
| A10-interruption | Recover from interrupted maintenance. Verify the inventory, successful startup and preservation of the order. |

## Record and evaluate

- Record steps, elapsed seconds, built-in help requests, unexpected steps
  and errors. Steps and seconds must be positive. Enter zero where appropriate.
  A blank field is unanswered. Record completion, developer help, shell use
  and recognition of concepts and keys, including failed attempts.
- At the end of each session choose **Save draft** and verify the download.
  The page does not persist data. Use **Open draft** to resume with the
  latest unbound JSON for these images. Keep earlier attempts separately.
- Retain original evidence privately. For each exercise prepare one sanitized
  file without an extension named `<profile>-<exercise>`, for example
  `degraded-A08-denied`. Include the participant code, terminal size,
  keys used (F1, F4, F5, F10, F11 and F12 where relevant), observed result and differences.
  Remove personal data, credentials and keys.
- After all 32 observations, choose **Export record**. Give the downloaded
  `workday-<commit-prefix>.json` and the 32 files to QA for
  [evidence verification](System-qualification.md#verify-the-user-record).
- Evaluate each profile separately. All 16 tasks must be completed without a
  shell and with recognition of concepts and keys. At least 15 of 16 must
  be completed without developer help. Built-in help is allowed.
- QA reviews each file with its author. Product owners and users record
  decisions by role, outstanding gaps and repeat results. Resolve functional
  gaps before signing. Release authorization is a separate decision.

## Operational measurement

Freeze the [version 1 calculation](../../../scripts/test/operational_score.py)
and task assignments before the sessions. The goal is to reach 90–95% on
the measured workflows. Each area contributes one ninth of a profile's
score. Within an area, divide the number of exercises that meet all four
conditions by the number assigned. The participant must finish, recognize
the workflow and use neither a shell nor developer assistance. Built-in
help is permitted. Do not combine profiles or include untested application
compatibility in the calculation.

| Area | Assigned exercises |
| --- | --- |
| Console and navigation | A01, A11 |
| Libraries and objects | A02 |
| Jobs, queues and subsystems | A05, A05-blocked |
| Commands and messages | A06 |
| Output and spool | A07 |
| Authority | A08, A08-denied |
| Transactional data | A04, A06-error |
| Programming | A03 |
| Recovery and maintenance | A09, A09-loss, A10, A10-interruption |

Set `CANDIDATE` to the independently verified JSON object containing
`version`, `source_commit` and `media_sha256` with `full` and `degraded`
digests. Set `BOUND` to the completed, evidence-bound record and `FILES`
to the evidence directory. Investigate duplicate files before scoring.

```sh
python3 -B scripts/test/operational_score.py --candidate "$CANDIDATE" \
  --workday "$BOUND" --evidence "$FILES"
```

Report the per-area results, missed tasks and separate review findings.
The percentage describes this exercise set and these participants only.
All qualification criteria above still apply even at the target score.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
