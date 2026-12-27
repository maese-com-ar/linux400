# Command matrix

**Waimanu Linux® distribution**

Use `WRKCMD CMD(WRK*)` to search the installed catalog and `DSPCMD CMD(WRKUSRJOB)`
to inspect a definition. Press F4 to prompt for values. See the
[command examples](Quick-reference.md) for common operations.

## Reading the table

The [compiled catalog](../libl400/src/cmd.rs) assigns a level to each command.
L2 marks partial coverage and L3 marks an
operational path within its supported scope. A command name does not establish
that every invocation is available. Authority, job type, profile and the current
transaction still apply.

Installed, live and SSH container supervisors use
`--require-command-catalog`. For each public command the service checks
the authenticated identity, the QSYS library, the command definition and
its current `*USE` grant before dispatch. A missing or modified definition
returns `CPF2204`. Replace system definitions only during a catalog upgrade.
Target object and operation checks still apply.
Development runtimes without a bootstrapped library may omit this option.
Private transport messages are outside this public inventory.

Each definition includes an example in `DSPCMD` and console help.
Examples illustrate syntax. They may refer to a different job or a
destructive action. Review the target, authority and confirmation.
Use actual inventory identifiers and fresh receipts in place of the
sample IDs, keys and zero-filled digests. Opening help runs no commands.

The table lists parameter names in service order. **Required** and **Optional**
reflect the metadata flags. Use the installed help for defaults, value sets and
conditional rules. A **Job** entry marks [service-specific metadata](../libl400/src/cmd/runtime_jobs.rs)
that differs from the base command, including changes to authority or help.
Menu items and offline maintenance actions have separate entry points.

Regenerate this section with `python3 -B scripts/dev/check_documentation.py --update-commands`.

<!-- generated from cmd.rs -->

## Schema 130

199 commands. L2 (171), L3 (28).

| Command | Level | Override | Required | Optional |
| --- | --- | --- | --- | --- |
| `ADDAUTLE` | L2 | - | AUTL USER AUT | DOMAIN REV |
| `ADDLIBLE` | L3 | Job | LIB | POSITION |
| `ADDMSGD` | L2 | - | MSGF MSGID MSGTYPE MSG | PARMS SEV |
| `ADDPFM` | L2 | - | FILE MBR | SRCTYPE TEXT |
| `CALL` | L2 | Job | PGM | PARM DSPMODE BRKPT |
| `CHGAUTLE` | L2 | - | AUTL USER AUT | DOMAIN REV |
| `CHGCURLIB` | L3 | - | LIB | - |
| `CHGDTAARA` | L2 | - | DTAARA VALUE | POS LEN |
| `CHGJOB` | L2 | - | JOB JOBPTY | - |
| `CHGJOBQ` | L2 | - | MAXACT | JOBQ OBJID |
| `CHGLIBL` | L3 | Job | LIBL | - |
| `CHGMBRD` | L2 | - | FILE MBR | TEXT SRCTYPE REVISION |
| `CHGOBJD` | L3 | - | OBJ | OBJTYPE LIB TEXT OBJATTR OBJID |
| `CHGOBJOWN` | L2 | - | OBJ OBJTYPE NEWOWN | CUROWNAUT OBJID |
| `CHGPFM` | L2 | - | FILE MBR | TEXT SRCTYPE REVISION |
| `CHGSBSD` | L2 | - | SBS MAXACT | - |
| `CHGSPLFA` | L2 | - | SPLF | FILE STATUS STATE OUTQ RTNDAYS |
| `CHGSYSVAL` | L2 | - | SYSVAL VALUE REVISION | - |
| `CHGUSRPRF` | L2 | - | USRPRF UID CONFIRM | STATUS ACTION SPCAUT REVISION INLMNU |
| `CHKOBJAUT` | L2 | Job | OBJ OBJTYPE | USER AUT |
| `CHKOBJINT` | L3 | - | OBJ | LIB OBJTYPE REPAIR OBJID |
| `CLRPFM` | L2 | Job | FILE CONFIRM | MBR LIB |
| `COMMIT` | L2 | - | - | - |
| `CPYMBR` | L2 | - | FILE MBR TOMBR | TOFILE REVISION |
| `CPYOBJ` | L3 | - | OBJ TOOBJ | LIB TOLIB OBJTYPE DATA OBJID |
| `CPYSPLF` | L2 | - | SPLF TOFILE | - |
| `CPYSRCF` | L2 | - | FROMFILE TOFILE FROMMBR | TOMBR MBROPT TEXT SRCTYPE REVISION TOREVISION |
| `CRTAUTL` | L2 | - | AUTL | DOMAIN |
| `CRTBNDDIR` | L2 | - | BNDDIR ENTRY | TEXT |
| `CRTCBLMOD` | L2 | - | MODULE SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ INCSRCFILE INCSRCMBR SRCFMT SQLPREFIX RCDSRCFILE RCDSRCMBR |
| `CRTCBLPGM` | L2 | - | PGM SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ INCSRCFILE INCSRCMBR SRCFMT MODULE SQLPREFIX RPTSRCFILE RPTSRCMBR |
| `CRTCLMOD` | L2 | - | MODULE SRCFILE SRCMBR ENTRY | REPLACE TEXT OUTPUT OUTQ |
| `CRTCLPGM` | L3 | - | PGM SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ INCSRCFILE INCSRCMBR |
| `CRTCMD` | L2 | Job | CMD PGM | TEXT |
| `CRTCMOD` | L2 | - | MODULE SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ INCSRCFILE INCSRCMBR |
| `CRTDSPF` | L2 | - | FILE SRCFILE SRCMBR | TEXT |
| `CRTDTAARA` | L2 | - | DTAARA TYPE LEN | VALUE TEXT |
| `CRTDTAQ` | L2 | - | DTAQ | LIB SEQ KEYLEN MAXLEN MAXENTRIES MAXBYTES |
| `CRTLF` | L2 | Job | FILE | LIB SRCFILE SRCLIB KEY DDS SRCMBR |
| `CRTLIB` | L3 | Job | LIB | TEXT |
| `CRTMNU` | L2 | - | MENU TEXT OPTIONS | - |
| `CRTMSGF` | L2 | - | MSGF | TEXT |
| `CRTMSGQ` | L2 | - | MSGQ | TEXT |
| `CRTOUTQ` | L2 | - | OUTQ | TEXT |
| `CRTPF` | L2 | Job | FILE | LIB FIELDS KEY UNIQUE DDS SRCFILE SRCMBR |
| `CRTPGM` | L2 | - | PGM SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ INCSRCFILE INCSRCMBR MODULE RPTSRCFILE RPTSRCMBR |
| `CRTPRTF` | L2 | - | FILE SRCFILE SRCMBR | TEXT |
| `CRTRPGPGM` | L2 | - | PGM SRCFILE SRCMBR | REPLACE TEXT OUTPUT OUTQ SRCFMT PARMVAR RESULTVAR RCDSRCFILE RCDSRCMBR RPTSRCFILE RPTSRCMBR |
| `CRTSRCPF` | L2 | - | FILE | TEXT |
| `CRTSRVPGM` | L2 | - | SRVPGM FROMFILE | TEXT |
| `CRTUSRPRF` | L2 | - | USRPRF CONFIRM | GROUP |
| `DLTAUTL` | L2 | - | AUTL REV CONFIRM | DOMAIN |
| `DLTLIB` | L2 | Job | LIB OBJID CONFIRM | - |
| `DLTMBR` | L2 | - | FILE MBR | CONFIRM REVISION |
| `DLTMSGQ` | L2 | - | MSGQ OBJID CONFIRM | - |
| `DLTOBJ` | L3 | - | OBJ | OBJTYPE LIB CONFIRM OBJID |
| `DLTOUTQ` | L2 | - | OUTQ OBJID CONFIRM | - |
| `DLTOVR` | L2 | - | FILE LVL | - |
| `DLTSPLF` | L2 | - | SPLF | FILE CONFIRM |
| `DLTUSRPRF` | L2 | - | USRPRF UID CONFIRM | - |
| `DSPAUD` | L2 | - | - | SCOPE USER CMD LIMIT BEFORE |
| `DSPAUTL` | L2 | - | AUTL | DOMAIN |
| `DSPBNDDIR` | L2 | - | BNDDIR | - |
| `DSPCMD` | L3 | - | CMD | - |
| `DSPDBR` | L2 | - | FILE | MBR RCDFMT OUTPUT |
| `DSPDTAARA` | L2 | - | DTAARA | POS LEN |
| `DSPDTAQ` | L2 | - | DTAQ | LIB KEYHEX KEYORDER |
| `DSPFD` | L2 | - | FILE | TYPE OUTPUT |
| `DSPFFD` | L2 | - | FILE | - |
| `DSPJOBLOG` | L2 | Job | - | JOB FROM MAXENT TYPE SESSION |
| `DSPLIB` | L3 | Job | - | LIB |
| `DSPLIBL` | L3 | - | - | - |
| `DSPLOG` | L3 | Job | - | - |
| `DSPMNU` | L2 | - | MENU | OBJID |
| `DSPMSG` | L2 | - | MSGQ | MSGTYPE ATTENDED SEV MSGKEY STATUS |
| `DSPMSGD` | L2 | - | MSGF | MSGID |
| `DSPOBJAUT` | L2 | Job | OBJ OBJTYPE | - |
| `DSPOBJD` | L3 | - | OBJ | OBJTYPE LIB |
| `DSPOUTQ` | L2 | - | OUTQ | OUTQID |
| `DSPOVR` | L2 | - | LVL | FILE MRGOVR |
| `DSPPFM` | L2 | Job | FILE | MBR LOCK LIB DETAIL |
| `DSPPGM` | L2 | - | PGM | DETAIL |
| `DSPPOLICY` | L2 | - | - | SCOPE |
| `DSPSAVF` | L2 | - | SAVF SHA256 | IDENTITY MAPUSER |
| `DSPSBS` | L2 | - | SBS | OBJID |
| `DSPSPLF` | L2 | - | SPLF | FILE OUTQID KEY DETAIL |
| `DSPSRVPGM` | L2 | - | SRVPGM | - |
| `DSPUSRPRF` | L2 | - | USRPRF | - |
| `ENDJOB` | L3 | Job | JOB | OPTION |
| `ENDSBS` | L2 | - | SBS | - |
| `GO` | L2 | - | MENU | OBJID |
| `GRTOBJAUT` | L2 | Job | OBJ OBJTYPE | USER AUT GROUP AUTL DOMAIN REV |
| `HLDJOB` | L3 | Job | JOB | - |
| `HLDJOBQ` | L2 | - | - | JOBQ OBJID |
| `HLDOUTQ` | L2 | - | OUTQ | OUTQID |
| `HLDSPOOL` | L2 | - | SPLF | FILE |
| `L400ACKMSG` | L2 | - | MSGQ MSGKEY KEY | - |
| `L400ADDJOBQE` | L2 | - | JOBQ OBJID SBS SBSID | MAXACT |
| `L400ADDSBSD` | L2 | - | SBS OBJID | MAXACT |
| `L400AUTPLAN` | L2 | - | OBJ OP PLAN | - |
| `L400BNDSRV` | L2 | - | CONTRACT | SRVPGM BNDDIR ACTION PGM EXPORT DISPLAY |
| `L400CHGBUD` | L2 | - | SCOPE OBJ OBJID ASMB CONFIRM | UID MAXACTIVE |
| `L400CRTCLS` | L2 | - | CLS | CPUSEC MEMMB TIMEOUT RUNPTY |
| `L400CRTJOBD` | L2 | - | JOBD CLS CURLIB INLLIBL | JOBQ JOBPTY AGESTEP |
| `L400CRTJOBQ` | L2 | - | JOBQ | TEXT |
| `L400CRTRTG` | L2 | - | RTG SBS SBSID SEQ CMPVAL CLS CLSID CLSDIGEST CONFIRM | - |
| `L400CRTSBSD` | L2 | - | SBS | TEXT |
| `L400CRTWTR` | L2 | - | OUTQ WTR DEST | OBJID |
| `L400CTLCUR` | L2 | - | CURSOR ACTION REVIEW CONFIRM | - |
| `L400CTLSER` | L2 | - | SERIES ACTION REVIEW CONFIRM | - |
| `L400DLTCLS` | L2 | - | CLS OBJID DIGEST CONFIRM | - |
| `L400DLTJOBD` | L2 | - | JOBD OBJID DIGEST CONFIRM | - |
| `L400DLTJOBQ` | L2 | - | JOBQ OBJID CONFIRM | - |
| `L400DLTMSG` | L2 | - | MSGQ MSGKEY KEY | - |
| `L400DLTRTG` | L2 | - | RTG OBJID DIGEST CONFIRM | - |
| `L400DLTSBSD` | L2 | - | SBS OBJID CONFIRM | - |
| `L400DSPBUD` | L2 | - | SCOPE OBJ OBJID | UID |
| `L400DSPCLS` | L2 | - | CLS | - |
| `L400DSPCUR` | L2 | - | CURSOR | - |
| `L400DSPDEF` | L2 | - | OBJ OBJTYPE | - |
| `L400DSPDSP` | L2 | - | DSPF | - |
| `L400DSPGRANT` | L2 | - | OBJ | - |
| `L400DSPJOBD` | L2 | - | JOBD | - |
| `L400DSPJRN` | L2 | - | FILE | RCVID LIB FROMSEQ MAXENT |
| `L400DSPLEG` | L2 | - | JOB | - |
| `L400DSPMDE` | L2 | - | MSGQ MSGKEY | - |
| `L400DSPPRT` | L2 | - | PRTF | - |
| `L400DSPRTG` | L2 | - | RTG | - |
| `L400DSPSBS` | L2 | - | SBS | OBJID |
| `L400DSPSER` | L2 | - | SERIES | - |
| `L400DSPSESSIONLOG` | L2 | Job | - | SESSION FROM CLASS |
| `L400DSPWAIT` | L2 | - | JOB | - |
| `L400DSPWTR` | L2 | - | - | WTR OUTQ |
| `L400ENDWTR` | L2 | - | WTR | - |
| `L400JRNRCV` | L2 | - | FILE OP | LIB RCV RCVID CONFIRM TOFILE ATUTC FROMID MAXENT |
| `L400OPS` | L2 | - | - | OP IFC ADDRESS GATEWAY DNS REVISION CONFIRM |
| `L400PRTF` | L2 | - | PRTF OBJID DIGEST OUTQ KEY NAME TEXT | - |
| `L400RCVLEG` | L2 | - | JOB LIBID REVIEW CONFIRM | - |
| `L400RECONWTR` | L2 | - | WTR ACTION CONFIRM | - |
| `L400REVCLS` | L2 | - | FROMCLS CLS OBJID DIGEST CONFIRM | CPUSEC MEMMB TIMEOUT RUNPTY |
| `L400REVJOBD` | L2 | - | FROMJOBD JOBD OBJID DIGEST CONFIRM | CLS CLSID CLSDIGEST JOBQ QUEUEID JOBPTY CURLIB INLLIBL AGESTEP |
| `L400RMVJOBQE` | L2 | - | JOBQ OBJID | - |
| `L400RMVSBSD` | L2 | - | SBS OBJID | - |
| `L400RNMOUTQ` | L2 | - | OUTQ NEWNAME OBJID CONFIRM | - |
| `L400RTNMSG` | L2 | - | MSGQ OP KEEP OBJID | BEFORE PLAN KEY CONFIRM |
| `L400RUNWTR` | L2 | - | WTR | - |
| `L400SPOOL` | L2 | - | OUTQ KEY TEXT | OUTQID NAME |
| `L400STARTWTR` | L2 | - | WTR | - |
| `L400WAITMSG` | L2 | - | MSGQ MSGKEY | WAIT |
| `L400WRKSBS` | L2 | - | - | - |
| `OVRDBF` | L2 | - | FILE OVRSCOPE | TOFILE MBR POSITION |
| `PWRDWNSYS` | L2 | Job | - | OPTION CONFIRM |
| `RCVDTAQ` | L2 | - | DTAQ | LIB WAIT RCVFMT MAXLEN OBJID KEYHEX KEYORDER PEEK |
| `RCVJOB` | L2 | - | JOB CONFIRM | - |
| `RCVMSG` | L2 | - | MSGQ | MSGTYPE ATTENDED SEV MSGKEY RMV WAIT KEY |
| `RLSJOB` | L3 | Job | JOB | - |
| `RLSJOBQ` | L2 | - | - | JOBQ OBJID |
| `RLSOUTQ` | L2 | - | OUTQ | OUTQID |
| `RLSSPOOL` | L2 | - | SPLF | FILE |
| `RMVAUTLE` | L2 | - | AUTL USER | DOMAIN REV |
| `RMVLIBLE` | L3 | - | LIB | - |
| `RMVM` | L2 | - | FILE MBR | REVISION |
| `RNMOBJ` | L3 | - | OBJ | NEWNAME OBJTYPE NEWOBJ OBJID |
| `ROLLBACK` | L2 | - | - | - |
| `RSTLIB` | L2 | - | LIB SAVF SHA256 CONFIRM | IDENTITY MAPUSER |
| `RSTOBJ` | L2 | - | OBJ OBJTYPE SAVF SHA256 CONFIRM | IDENTITY MAPUSER |
| `RTVDTAARA` | L2 | - | DTAARA | POS LEN |
| `RUNSQL` | L2 | Job | SQL | - |
| `RVKOBJAUT` | L2 | Job | OBJ OBJTYPE | USER GROUP AUT AUTL DOMAIN REV |
| `SAVLIB` | L2 | - | LIB SAVF | - |
| `SAVOBJ` | L2 | - | OBJ OBJTYPE SAVF | - |
| `SBMJOB` | L3 | Job | CMD | JOB JOBQ JOBPTY JOBD RTGDTA AT TIMEZONE FOLD MISSED GRACE REPEAT COUNT WINDOW |
| `SIGNOFF` | L2 | - | - | - |
| `SNDDTAQ` | L2 | - | DTAQ | LIB MSG DATAHEX OBJID KEYHEX |
| `SNDPGMMSG` | L2 | - | - | TOMSGQ MSGTYPE SEV MSG KEY MSGF MSGID ARG1 ARG2 ARG3 ARG4 ARG5 ARG6 ARG7 ARG8 |
| `SNDRPY` | L2 | - | MSGQ MSGKEY RPY KEY | - |
| `STRCMTCTL` | L2 | - | - | - |
| `STRPDM` | L2 | Job | - | LIB |
| `STRSBS` | L2 | - | SBS | - |
| `STRSEU` | L2 | Job | FILE MBR | - |
| `STRSQL` | L2 | - | - | STMT |
| `WRKACTJOB` | L3 | Job | - | SBS USER JOB SEQ OBJID TYPE |
| `WRKCMD` | L3 | - | - | CMD AUTH STATUS |
| `WRKJOB` | L3 | Job | - | JOB TYPE SESSION |
| `WRKJOBQ` | L3 | Job | - | JOBQ |
| `WRKLIB` | L3 | Job | - | LIB |
| `WRKMBRPDM` | L2 | Job | FILE | MBR |
| `WRKOBJ` | L3 | - | - | OBJ FILTER OBJTYPE LIB |
| `WRKOUTQ` | L2 | - | - | OUTQ OUTQID |
| `WRKPOOL` | L2 | - | - | ACTION POOL GEN PARENT PARGEN CPUUS MEMMB HIGHMB PIDS CPUWGT IOWGT JOBQ JOB REVIEW CONFIRM |
| `WRKSAVF` | L2 | - | - | SAVF AFTER |
| `WRKSBS` | L2 | - | - | - |
| `WRKSPLF` | L2 | - | - | OUTQ SPLF JOB OUTQID |
| `WRKSYSSTS` | L3 | Job | - | - |
| `WRKSYSVAL` | L3 | - | - | - |
| `WRKUSRJOB` | L2 | - | - | USER |
| `WRKUSRPRF` | L2 | - | - | USRPRF ACTION GROUP CONFIRM |
| `WRKWTR` | L2 | - | - | WTR OUTQ |
| `WRTPFM` | L2 | Job | FILE | MBR VALUES KEY DATA RRN LIB REVISION |

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.
