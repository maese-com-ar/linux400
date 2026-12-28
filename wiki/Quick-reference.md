# Command quick reference

**Waimanu Linux® distribution**

Use these examples in a signed-on job. Replace sample names and job numbers
with values from that session. Check F1 for help, F4 for parameters, F5 for
refresh and F12 to return or cancel. Follow the current screen footer.

## Inspect a job

| Goal | Entry |
| --- | --- |
| Return to the main menu | `GO MAIN` |
| Find and inspect commands | `WRKCMD CMD(WRK*)`, `DSPCMD CMD(WRKUSRJOB)` |
| Check the system and current work | `WRKSYSSTS`, `WRKACTJOB`, `WRKUSRJOB USER(*CURRENT)` |
| Inspect one job | `WRKJOB JOB(77)`, `DSPJOBLOG JOB(77)` |
| Check queues and subsystems | `WRKJOBQ JOBQ(QBATCH)`, `L400WRKSBS` |
| Read operator messages | `DSPMSG MSGQ(QSYS/QSYSOPR)` |
| Check job output and writers | `WRKSPLF JOB(77)`, `WRKWTR` |
| Check system values and support status | `WRKSYSVAL`, `L400OPS OP(STATUS)` |
| End the session | `SIGNOFF` |

Before changing a job or replying to an inquiry, confirm the owner,
identity and current state. Use the continuation value returned by the log
viewer for subsequent pages. A held queue stops new dispatches.

## Work with application data

1. Check `DSPLIBL` and the selected library. `STRPDM` opens the development
   menu. Use `WRKMBRPDM` for members and `STRSEU` for source editing.
2. In the sample application, inspect `DSPFD FILE(ORDAPP/ORDHDR)`,
   `DSPFFD FILE(ORDAPP/ORDHDR)` and `DSPDBR FILE(ORDAPP/ORDHDR)`.
3. Use `DSPPFM FILE(ORDAPP/ORDHDR)` or `STRSQL`. Check transaction state
   before making changes. See the [sample order](../examples/order_entry/README.md)
   and [search procedure](ordapp-search-view.md).
4. Run an existing authorized program with `CALL PGM(QGPL/HELLO)`.
   For a prepared batch example, `SBMJOB CMD(CALL PGM(QGPL/MYPGM)) JOB(MYJOB)`
   returns a job number. Inspect its completion and output.

## Administration

Use `WRKUSRPRF` to review profiles and `DSPAUD` for authorized audit
inspection. Check the [operations guide](OPERATIONS.md) before changing
authority, network configuration or power state. Use `WRKPTF` to view
maintenance status. Follow [backup and recovery](BACKUP_RESTORE.md) and
[signed maintenance](PTF_FORMAT.md) for changes that affect persistent data.

The [command matrix](COMMAND_MATRIX.md) lists service parameters. Terminal
menus, prompts and rescue actions also depend on the current environment.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
