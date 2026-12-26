mod pool_console;
mod runtime_catalog;
mod runtime_examples;
mod runtime_jobs;
pub use runtime_jobs::{runtime_command_examples, runtime_command_metadata};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandParameter {
    pub name: &'static str,
    pub type_: &'static str,
    pub required: bool,
    pub values: &'static str,
    pub default: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMetadata {
    pub name: &'static str,
    pub text: &'static str,
    pub authority: &'static str,
    pub parameters: &'static [CommandParameter],
}

pub const COMMAND_METADATA_SCHEMA_VERSION: u32 = 128;

/// Application commands are always qualified, including when their
/// short name is also a shared command. QSYS remains the compiled catalog.
pub fn application_command(spec: &str) -> Option<(&str, &str)> {
    let (library, name) = spec.split_once('/')?;
    if matches!(library, "QSYS" | "QTEMP") || library.len() > 10 || name.len() > 10 {
        return None;
    }
    for part in [library, name] {
        if part.is_empty()
            || part.starts_with('.')
            || !part
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b"_-.@#$".contains(&b))
        {
            return None;
        }
    }
    Some((library, name))
}

pub const APPLICATION_COMMAND: CommandMetadata = CommandMetadata {
    name: "*CMD",
    text: "Call the native program bound to this command",
    authority: "*USE on library, command, CALL and program",
    parameters: &[CALL_PARAMS[1]],
};

pub fn builtin_menu(target: &str) -> bool {
    matches!(
        target,
        "MAIN"
            | "USER"
            | "ORDAPP"
            | "OFFICE"
            | "GENERAL"
            | "BACKUP"
            | "OPERATOR"
            | "FILES"
            | "PROGRAM"
            | "COMM"
            | "DEFINE"
            | "PROBLEM"
            | "MENUS"
            | "L400"
            | "CMDOBJ"
            | "CMDSQL"
            | "CMDSYS"
    )
}

impl CommandMetadata {
    pub fn linux400_level(&self) -> &'static str {
        match self.name {
            "STRPDM" | "STRSEU" | "PWRDWNSYS" => "L2",
            "GO" | "SIGNOFF" | "CRTMNU" | "DSPMNU" | "CRTSRVPGM" | "DSPSRVPGM" | "L400BNDSRV"
            | "CRTBNDDIR" | "DSPBNDDIR" | "DSPPGM" | "DSPPOLICY" | "DSPAUD" | "CRTPF" | "CRTLF"
            | "DSPPFM" | "CLRPFM" | "ADDPFM" | "WRTPFM" | "CRTDTAQ" | "SNDDTAQ" | "RCVDTAQ"
            | "DSPDTAQ" | "CRTDTAARA" | "CHGDTAARA" | "DSPDTAARA" | "CRTMSGF" | "CRTMSGQ"
            | "DLTMSGQ" | "ADDMSGD" | "DSPMSGD" | "RTVDTAARA" | "DSPOBJAUT" | "GRTOBJAUT"
            | "RVKOBJAUT" | "CHKOBJAUT" | "CRTCMD" | "STRSQL" | "RUNSQL" | "STRCMTCTL"
            | "COMMIT" | "ROLLBACK" | "DLTLIB" | "CRTOUTQ" | "CHGOBJOWN" | "DLTOUTQ"
            | "L400RNMOUTQ" | "DLTSPLF" | "CHGSPLFA" | "CPYSPLF" | "DSPFFD" | "CRTSRCPF"
            | "WRKMBRPDM" | "DLTMBR" | "CPYMBR" | "CHGMBRD" | "RMVM" | "CPYSRCF" | "CHGPFM"
            | "OVRDBF" | "DLTOVR" | "DSPOVR" | "DSPFD" | "DSPDBR" | "CRTPGM" | "CRTCMOD"
            | "CRTCLMOD" | "CRTCBLMOD" | "CRTCBLPGM" | "CRTRPGPGM" | "CALL" | "SNDPGMMSG"
            | "RCVMSG" | "DSPMSG" | "L400DSPMDE" | "SNDRPY" | "L400ACKMSG" | "L400DLTMSG"
            | "L400RTNMSG" | "L400WAITMSG" | "L400DSPGRANT" | "L400CRTWTR" | "WRKWTR"
            | "L400RUNWTR" | "L400STARTWTR" | "L400DSPDEF" | "L400DLTCLS" | "L400DLTJOBD"
            | "L400DSPLEG" | "L400RCVLEG" | "L400WRKSBS" | "L400DSPSBS" | "WRKSBS" | "DSPSBS"
            | "L400CRTSBSD" | "L400CRTJOBQ" | "L400ADDSBSD" | "L400ADDJOBQE" | "L400RMVSBSD"
            | "L400RMVJOBQE" | "L400DLTSBSD" | "L400DLTJOBQ" | "L400DSPCUR" | "L400CTLCUR"
            | "L400DSPSER" | "L400CTLSER" | "L400CHGBUD" | "L400DSPBUD" | "WRKPOOL"
            | "L400CRTRTG" | "L400DSPRTG" | "L400DLTRTG" | "L400REVCLS" | "L400REVJOBD"
            | "L400CRTCLS" | "L400DSPCLS" | "L400CRTJOBD" | "L400DSPJOBD" | "L400ENDWTR"
            | "L400DSPWTR" | "L400RECONWTR" | "L400AUTPLAN" | "L400DSPSESSIONLOG"
            | "L400DSPWAIT" | "L400DSPJRN" | "L400JRNRCV" | "CRTPRTF" | "CRTDSPF"
            | "L400DSPDSP" | "L400DSPPRT" | "L400PRTF" | "L400SPOOL" | "WRKSPLF" | "WRKOUTQ"
            | "DSPSPLF" | "DSPOUTQ" | "HLDOUTQ" | "RLSOUTQ" | "HLDSPOOL" | "RLSSPOOL"
            | "WRKUSRJOB" | "HLDJOBQ" | "RLSJOBQ" | "CHGJOBQ" | "STRSBS" | "ENDSBS" | "CHGSBSD"
            | "RCVJOB" | "DSPJOBLOG" | "CHGJOB" | "CHGSYSVAL" | "L400OPS" | "WRKUSRPRF"
            | "DSPUSRPRF" | "CRTUSRPRF" | "CRTAUTL" | "DSPAUTL" | "ADDAUTLE" | "CHGAUTLE"
            | "RMVAUTLE" | "DLTAUTL" | "CHGUSRPRF" | "DLTUSRPRF" | "WRKSAVF" | "SAVOBJ"
            | "DSPSAVF" | "RSTOBJ" | "SAVLIB" | "RSTLIB" => "L2",
            "WRKSYSSTS" | "WRKACTJOB" | "WRKJOB" | "WRKJOBQ" | "HLDJOB" | "RLSJOB" | "ENDJOB"
            | "WRKSYSVAL" | "DSPLOG" | "DSPCMD" | "WRKCMD" | "SBMJOB" | "CRTCLPGM" | "CRTLIB"
            | "WRKLIB" | "DSPLIB" | "ADDLIBLE" | "RMVLIBLE" | "CHGLIBL" | "DSPLIBL"
            | "CHGCURLIB" | "WRKOBJ" | "DSPOBJD" | "CHGOBJD" | "DLTOBJ" | "CPYOBJ" | "RNMOBJ"
            | "CHKOBJINT" => "L3",
            _ => "L0",
        }
    }

    pub fn status(&self) -> &'static str {
        match self.linux400_level() {
            "L5" => "release-gated",
            "L4" => "ibmi-shaped",
            "L3" => "operational",
            "L2" => "partial",
            "L1" => "stub-visible",
            _ => "planned",
        }
    }

    pub fn examples(&self) -> &'static [&'static str] {
        match self.name {
            "GO" => &["GO MENU(*INL)", "GO MENU(QGPL/MYTOOLS)"],
            "CRTMNU" => &[
                r#"CRTMNU MENU(QGPL/MYTOOLS) TEXT('My tools') OPTIONS('[{"number":1,"label":"Jobs","command":"WRKACTJOB"}]')"#,
            ],
            "DSPMNU" => &["DSPMNU MENU(QGPL/MYTOOLS)"],
            "WRKOBJ" => &["WRKOBJ OBJ(QSYS/WRK*) OBJTYPE(*CMD)"],
            "DSPCMD" => &["DSPCMD CMD(WRKOBJ)"],
            "DSPPOLICY" => &["DSPPOLICY SCOPE(*RUNTIME)"],
            "L400OPS" => &["L400OPS OP(STATUS)", "L400OPS OP(EVENTS)"],
            "WRKSAVF" => &["WRKSAVF", "WRKSAVF SAVF(MON1)", "WRKSAVF AFTER(MON1)"],
            "SAVOBJ" => &[
                "SAVOBJ OBJ(QGPL/BALANCE) OBJTYPE(*DTAARA) SAVF(MON1)",
                "SAVOBJ OBJ(DATA/SALES) OBJTYPE(*FILE) SAVF(TUE1)",
                "SAVOBJ OBJ(QGPL/ORDERS) OBJTYPE(*DTAQ) SAVF(WED1)",
            ],
            "SAVLIB" => &["SAVLIB LIB(DATA) SAVF(WEEK1)"],
            "CHGSYSVAL" => &["CHGSYSVAL SYSVAL(QDATEFMT) VALUE(DMY) REVISION(0)"],
            "DSPPGM" => &["DSPPGM PGM(QGPL/BOUND) DETAIL(*BINDING)"],
            "DSPAUD" => &[
                "DSPAUD SCOPE(*CATALOG) USER(*CURRENT) LIMIT(20)",
                "DSPAUD SCOPE(*CATALOG) USER(*ALL) CMD(CHGOBJD)",
            ],
            "WRKCMD" => &["WRKCMD CMD(WRK*)", "WRKCMD AUTH(*ALL)"],
            "CALL" => &["CALL PGM(QGPL/HELLO)"],
            "CRTPRTF" => &["CRTPRTF FILE(ORDAPP/REPORT) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(REPORT)"],
            "CRTDSPF" => &["CRTDSPF FILE(ORDAPP/DISPLAY) SRCFILE(ORDAPP/QDDSSRC) SRCMBR(DISPLAY)"],
            "L400DSPDSP" => &["L400DSPDSP DSPF(ORDAPP/DISPLAY)"],
            "CRTRPGPGM" => &[
                "CRTRPGPGM PGM(QGPL/INVOICE) SRCFILE(QGPL/QRPGLESRC) SRCMBR(INVOICE.RPGLE) SRCFMT(*FREE) PARMVAR(PRICE QTY) RESULTVAR(TOTAL)",
            ],
            "CRTCMOD" => &["CRTCMOD MODULE(QGPL/HELPER) SRCFILE(QGPL/QCSRC) SRCMBR(HELPER)"],
            "CRTCBLMOD" => &[
                "CRTCBLMOD MODULE(QGPL/HELPER) SRCFILE(QGPL/QCBLSRC) SRCMBR(HELPER)",
                "CRTCBLMOD MODULE(APP/SCANSQL) SRCFILE(APP/SRC) SRCMBR(SCANSQL) RCDSRCFILE(APP/SRC) RCDSRCMBR(SETUP) SRCFMT(*FREE)",
            ],
            "CRTCLMOD" => &[
                "CRTCLMOD MODULE(QGPL/HELPER) SRCFILE(QGPL/QCLSRC) SRCMBR(HELPER) ENTRY(L400CL_HELPER)",
            ],
            "CRTPGM" => {
                &["CRTPGM PGM(QGPL/HELLO) SRCFILE(QGPL/QCSRC) SRCMBR(MAIN) MODULE(QGPL/HELPER)"]
            }
            "SBMJOB" => &["SBMJOB CMD(WRKSYSSTS) JOB(MYSTS) JOBQ(QBATCH)"],
            "WRKUSRJOB" => &["WRKUSRJOB USER(*CURRENT)", "WRKUSRJOB USER(*ALL)"],
            "PWRDWNSYS" => &["PWRDWNSYS OPTION(*RESTART) CONFIRM(*YES)"],
            "CRTPF" => &["CRTPF FILE(QGPL/CUST) RCDLEN(80)"],
            "STRSQL" => &["STRSQL SELECT * FROM QGPL/CUST"],
            "RUNSQL" => &["RUNSQL SQL('SELECT 1')"],
            "STRCMTCTL" => &["STRCMTCTL"],
            "COMMIT" => &["COMMIT"],
            "ROLLBACK" => &["ROLLBACK"],
            "GRTOBJAUT" => &[
                "GRTOBJAUT OBJ(QGPL/HELLO) OBJTYPE(*PGM) USER(QPGMR) AUT(*USE)",
                "GRTOBJAUT OBJ(APP/ORDERS) OBJTYPE(*DTAQ) AUTL(SALES)",
            ],
            "CRTAUTL" => &["CRTAUTL AUTL(SALES)"],
            "DSPAUTL" => &["DSPAUTL AUTL(SALES)"],
            "ADDAUTLE" => &["ADDAUTLE AUTL(SALES) USER(OPERATOR) AUT(*USE)"],
            "CHGAUTLE" => &["CHGAUTLE AUTL(SALES) USER(OPERATOR) AUT(*CHANGE) REV(2)"],
            "RMVAUTLE" => &["RMVAUTLE AUTL(SALES) USER(OPERATOR) REV(3)"],
            "DLTAUTL" => &["DLTAUTL AUTL(SALES) REV(4) CONFIRM(*YES)"],
            "ENDJOB" => &["ENDJOB PID(1234) CONFIRM(*YES)"],
            _ => &[],
        }
    }

    pub fn parameter_names(&self) -> Vec<&'static str> {
        self.parameters
            .iter()
            .map(|parameter| parameter.name)
            .collect()
    }
}

const OVRDBF_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "program file name",
        default: "",
    },
    CommandParameter {
        name: "TOFILE",
        type_: "QUAL",
        required: false,
        values: "*FILE,library/file",
        default: "*FILE",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: false,
        values: "*FIRST,member name",
        default: "",
    },
    CommandParameter {
        name: "OVRSCOPE",
        type_: "CHAR",
        required: true,
        values: "*JOB,*CALLLVL",
        default: "",
    },
    CommandParameter {
        name: "POSITION",
        type_: "CHAR",
        required: false,
        values: "*NONE,*START,*END",
        default: "*NONE",
    },
];
const DLTOVR_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "CHAR",
        required: true,
        values: "*ALL,file names",
        default: "",
    },
    CommandParameter {
        name: "LVL",
        type_: "CHAR",
        required: true,
        values: "*JOB,*",
        default: "",
    },
];
const DSPOVR_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: false,
        values: "*ALL,file name",
        default: "*ALL",
    },
    CommandParameter {
        values: "*JOB,*,active call level",
        ..DLTOVR_PARAMS[1]
    },
    CommandParameter {
        name: "MRGOVR",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
];

const DSPFD_PARAMS: &[CommandParameter] = &[
    FILE_PARAMS[0],
    CommandParameter {
        name: "TYPE",
        type_: "CHAR",
        required: false,
        values: "*ALL,*ATR,*ACCPTH,*RCDFMT,*MBRLIST,*MBR",
        default: "*ALL",
    },
    CommandParameter {
        name: "OUTPUT",
        type_: "CHAR",
        required: false,
        values: "*",
        default: "*",
    },
];
const DSPDBR_PARAMS: &[CommandParameter] = &[
    FILE_PARAMS[0],
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: false,
        values: "*NONE,member name",
        default: "*NONE",
    },
    CommandParameter {
        name: "RCDFMT",
        type_: "NAME",
        required: false,
        values: "*NONE",
        default: "*NONE",
    },
    DSPFD_PARAMS[2],
];

const POLICY_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "SCOPE",
    type_: "CHAR",
    required: false,
    values: "*RUNTIME configured service and CALL child policy; authenticated runtime required",
    default: "*RUNTIME",
}];
const AUDIT_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SCOPE",
        type_: "CHAR",
        required: false,
        values: "*CATALOG completed namespace changes; authenticated runtime required",
        default: "*CATALOG",
    },
    CommandParameter {
        name: "USER",
        type_: "CHAR",
        required: false,
        values: "*CURRENT,*ALL; selection grants no authority",
        default: "*CURRENT",
    },
    CommandParameter {
        name: "CMD",
        type_: "NAME",
        required: false,
        values: "*ALL or exact recorded command label",
        default: "*ALL",
    },
    CommandParameter {
        name: "LIMIT",
        type_: "DEC",
        required: false,
        values: "1..64 returned completed records",
        default: "20",
    },
    CommandParameter {
        name: "BEFORE",
        type_: "CHAR",
        required: false,
        values: "exclusive epoch_seconds:operation_id cursor from previous page",
        default: "",
    },
];
const NO_PARAMS: &[CommandParameter] = &[];
const USER_JOB_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "USER",
    type_: "NAME",
    required: false,
    values: "*CURRENT or *ALL or current NSS account profile; existing job authority applies",
    default: "*CURRENT",
}];
const JOB_FILTER_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "NAME",
        required: false,
        values: "subsystem name",
        default: "*ALL",
    },
    CommandParameter {
        name: "SUBSYSTEM",
        type_: "NAME",
        required: false,
        values: "subsystem name",
        default: "*ALL",
    },
    CommandParameter {
        name: "STATUS",
        type_: "CHAR",
        required: false,
        values: "*ALL,*ACTIVE,*JOBQ,*COMPLETED,*FAILED,*HELD",
        default: "*ALL",
    },
    CommandParameter {
        name: "OPTION",
        type_: "CHAR",
        required: false,
        values: "work option",
        default: "",
    },
    CommandParameter {
        name: "PID",
        type_: "DEC",
        required: false,
        values: "process id",
        default: "",
    },
    CommandParameter {
        name: "JOB",
        type_: "NAME",
        required: false,
        values: "job name",
        default: "",
    },
];
const JOB_ACTION_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOB",
        type_: "NAME",
        required: false,
        values: "job name",
        default: "",
    },
    CommandParameter {
        name: "PID",
        type_: "DEC",
        required: false,
        values: "process id",
        default: "",
    },
];
const ENDJOB_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOB",
        type_: "NAME",
        required: false,
        values: "job name",
        default: "",
    },
    CommandParameter {
        name: "PID",
        type_: "DEC",
        required: false,
        values: "process id",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
    CommandParameter {
        name: "OPTION",
        type_: "CHAR",
        required: false,
        values: "*CNTRLD,*IMMED",
        default: "*CNTRLD",
    },
];
const OBJECT_TYPES: &str = "*ALL,*PGM,*FILE,*USRPRF,*LIB,*DTAQ,*CMD,*SRVPGM,*OUTQ,*JOBQ,*SPLF,*AUTL,*SAVF,*MSGQ,*SBSD,*DTAARA,*JOBD,*CLS,*RTGE,*MSGF,*MODULE,*MENU";
const SELECTED_OBJECT_ID: CommandParameter = CommandParameter {
    name: "OBJID",
    type_: "CHAR",
    required: false,
    values: "identity from the selected catalog row",
    default: "",
};
const OBJ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: false,
        values: "*ALL or LIB/OBJ",
        default: "*ALL",
    },
    CommandParameter {
        name: "FILTER",
        type_: "NAME",
        required: false,
        values: "alternative to OBJ",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
];
const OBJ_REQUIRED_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
];
const OBJ_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
    SELECTED_OBJECT_ID,
];
const COPY_OBJ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "source object",
        default: "",
    },
    CommandParameter {
        name: "TOOBJ",
        type_: "NAME",
        required: true,
        values: "target object",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "source library",
        default: "",
    },
    CommandParameter {
        name: "TOLIB",
        type_: "NAME",
        required: false,
        values: "target library",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "DATA",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*YES",
    },
    SELECTED_OBJECT_ID,
];
const CHANGE_OBJ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "object text",
        default: "",
    },
    CommandParameter {
        name: "OBJATTR",
        type_: "CHAR",
        required: false,
        values: "object attribute",
        default: "",
    },
    SELECTED_OBJECT_ID,
];
const OBJ_AUTH_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
];
const OBJ_INTEGRITY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: OBJECT_TYPES,
        default: "*ALL",
    },
    CommandParameter {
        name: "REPAIR",
        type_: "CHAR",
        required: false,
        values: "*NO",
        default: "*NO",
    },
    SELECTED_OBJECT_ID,
];
const AUTH_LIST_DOMAIN: CommandParameter = CommandParameter {
    name: "DOMAIN",
    type_: "CHAR",
    required: false,
    values: "*DATABASE for SQL lists, omit for catalog",
    default: "",
};
const AUTH_LIST_NAME: CommandParameter = CommandParameter {
    name: "AUTL",
    type_: "NAME",
    required: true,
    values: "list in QSYS or the database domain",
    default: "",
};
const AUTH_LIST_USER: CommandParameter = CommandParameter {
    name: "USER",
    type_: "NAME",
    required: true,
    values: "local profile",
    default: "",
};
const AUTH_LIST_REV: CommandParameter = CommandParameter {
    name: "REV",
    type_: "DEC",
    required: false,
    values: "current DSPAUTL revision",
    default: "",
};
const AUTH_LIST_ENTRY: &[CommandParameter] = &[
    AUTH_LIST_NAME,
    AUTH_LIST_DOMAIN,
    AUTH_LIST_USER,
    CommandParameter {
        name: "AUT",
        type_: "CHAR",
        required: true,
        values: "*USE,*CHANGE,*EXCLUDE",
        default: "*USE",
    },
    AUTH_LIST_REV,
];
const GRANT_AUTH_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: "*PGM,*FILE,*DTAQ,*DTAARA,*CMD,*LIB,*OUTQ,*AUTL,*ALL",
        default: "*ALL",
    },
    CommandParameter {
        required: false,
        values: "list, exclusive with USER or GROUP",
        ..AUTH_LIST_NAME
    },
    AUTH_LIST_DOMAIN,
    AUTH_LIST_REV,
    CommandParameter {
        name: "USER",
        type_: "NAME",
        required: false,
        values: "user profile",
        default: "",
    },
    CommandParameter {
        name: "AUT",
        type_: "CHAR",
        required: false,
        values: "*USE,*CHANGE,*ALL,*EXCLUDE,*AUTL",
        default: "",
    },
    CommandParameter {
        name: "GROUP",
        type_: "NAME",
        required: false,
        values: "NSS group; exclusive with USER",
        default: "",
    },
];
const REVOKE_AUTH_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: "*PGM,*FILE,*DTAQ,*DTAARA,*CMD,*LIB,*OUTQ,*AUTL,*ALL",
        default: "*ALL",
    },
    CommandParameter {
        required: false,
        values: "list, exclusive with USER or GROUP",
        ..AUTH_LIST_NAME
    },
    AUTH_LIST_DOMAIN,
    AUTH_LIST_REV,
    CommandParameter {
        name: "USER",
        type_: "NAME",
        required: false,
        values: "user profile",
        default: "",
    },
    CommandParameter {
        name: "GROUP",
        type_: "NAME",
        required: false,
        values: "group name or *GID:number; exclusive with USER",
        default: "",
    },
    CommandParameter {
        name: "AUT",
        type_: "CHAR",
        required: false,
        values: "*ALL",
        default: "*ALL",
    },
];
const CHECK_AUTH_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "LIB/OBJ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: "*PGM,*FILE,*DTAQ,*CMD,*LIB,*OUTQ,*ALL",
        default: "*ALL",
    },
    CommandParameter {
        name: "USER",
        type_: "NAME",
        required: false,
        values: "user profile",
        default: "*CURRENT",
    },
    CommandParameter {
        name: "AUT",
        type_: "CHAR",
        required: false,
        values: "*USE,*CHANGE,*ALL,*EXCLUDE",
        default: "*USE",
    },
];
const LIB_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "LIB",
    type_: "NAME",
    required: true,
    values: "library name",
    default: "",
}];
const LIB_FILTER_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "LIB",
    type_: "NAME",
    required: false,
    values: "library name, *ALL, *ALLUSR",
    default: "*ALL",
}];
const LIBLIST_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "",
    },
    CommandParameter {
        name: "POSITION",
        type_: "CHAR",
        required: false,
        values: "*FIRST,*LAST",
        default: "*FIRST",
    },
];
const RENAME_OBJ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "NAME",
        required: true,
        values: "current object name",
        default: "",
    },
    CommandParameter {
        name: "NEWNAME",
        type_: "NAME",
        required: false,
        values: "legacy generic rename; OUTQ uses NEWOBJ",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: false,
        values: "*OUTQ selects authenticated empty-queue rename",
        default: "",
    },
    CommandParameter {
        name: "NEWOBJ",
        type_: "NAME",
        required: false,
        values: "required for *OUTQ; same-library new name",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        values: "identity from the selected catalog row",
        default: "",
    },
];
const OWNER_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "QUAL",
        required: true,
        values: "explicit LIB/OUTQ; synthetic fixture only",
        default: "",
    },
    CommandParameter {
        name: "OBJTYPE",
        type_: "CHAR",
        required: true,
        values: "*OUTQ",
        default: "",
    },
    CommandParameter {
        name: "NEWOWN",
        type_: "NAME",
        required: true,
        values: "cataloged current NSS user profile",
        default: "",
    },
    CommandParameter {
        name: "CUROWNAUT",
        type_: "CHAR",
        required: false,
        values: "*REVOKE,*SAME",
        default: "*REVOKE",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        values: "optional reviewed queue identity",
        default: "",
    },
];
const PGM_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "PGM",
    type_: "NAME",
    required: true,
    values: "LIB/PGM",
    default: "",
}];
const CALL_PARAMS: &[CommandParameter] = &[
    PGM_PARAMS[0],
    CommandParameter {
        name: "PARM",
        type_: "CHAR",
        required: false,
        values: "UTF-8 character argument list",
        default: "",
    },
    CommandParameter {
        name: "DSPMODE",
        type_: "CHAR",
        required: false,
        values: "*NONE,*CHANNEL (display or RPG inspection)",
        default: "*NONE",
    },
    CommandParameter {
        name: "BRKPT",
        type_: "CHAR",
        required: false,
        values: "*ENTRY or up to 16 statement lines (RPG, DSPMODE(*CHANNEL))",
        default: "",
    },
];
const CLPGM_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "PGM",
        type_: "NAME",
        required: true,
        values: "LIB/PGM",
        default: "",
    },
    CommandParameter {
        name: "SRCFILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "SRCMBR",
        type_: "NAME",
        required: true,
        values: "member name",
        default: "",
    },
    CommandParameter {
        name: "REPLACE",
        type_: "CHAR",
        required: false,
        values: "*NO,*YES",
        default: "*NO",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "program description",
        default: "",
    },
    CommandParameter {
        name: "OUTPUT",
        type_: "CHAR",
        required: false,
        values: "*NONE,*PRINT (held compiler result listing)",
        default: "*NONE",
    },
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: false,
        values: "LIB/OUTQ required with OUTPUT(*PRINT)",
        default: "",
    },
    CommandParameter {
        name: "INCSRCFILE",
        type_: "NAME",
        required: false,
        values: "LIB/SRCFILE; C/COBOL only",
        default: "",
    },
    CommandParameter {
        name: "INCSRCMBR",
        type_: "CHAR",
        required: false,
        values: "1..8 explicit member names; requires INCSRCFILE",
        default: "",
    },
];
const RPGPGM_PARAMS: &[CommandParameter] = &[
    CLPGM_PARAMS[0],
    CLPGM_PARAMS[1],
    CLPGM_PARAMS[2],
    CLPGM_PARAMS[3],
    CLPGM_PARAMS[4],
    CLPGM_PARAMS[5],
    CLPGM_PARAMS[6],
    CommandParameter {
        name: "SRCFMT",
        type_: "CHAR",
        required: false,
        values: "*FREE or *COLUMN (standalone D, fixed C and column-limited free statements)",
        default: "*FREE",
    },
    CommandParameter {
        name: "PARMVAR",
        type_: "CHAR",
        required: false,
        values: "*NONE or 1..64 ordered distinct global/qualified field names for text arguments",
        default: "*NONE",
    },
    CommandParameter {
        name: "RESULTVAR",
        type_: "CHAR",
        required: false,
        values: "*NONE or 1..64 ordered distinct global/qualified field names for text result messages",
        default: "*NONE",
    },
    CommandParameter {
        name: "RCDSRCFILE",
        type_: "QUAL",
        required: false,
        values: "authorized LIB/SRC RPGREC1 config; free RPG DCL-F only, no report/modules/includes",
        default: "",
    },
    CommandParameter {
        name: "RCDSRCMBR",
        type_: "NAME",
        required: false,
        values: "record JSON layout/targets/arguments; requires RCDSRCFILE",
        default: "",
    },
    REPORT_PARAMS[0],
    REPORT_PARAMS[1],
];
const REPORT_PARAMS: [CommandParameter; 2] = [
    CommandParameter {
        name: "RPTSRCFILE",
        type_: "QUAL",
        required: false,
        values: "authorized LIB/SRC configuration; PRTFPGM1 C/free COBOL or PRTFPGM2 free RPG; no SQL/modules/includes",
        default: "",
    },
    CommandParameter {
        name: "RPTSRCMBR",
        type_: "NAME",
        required: false,
        values: "report JSON member; requires RPTSRCFILE; key first, then declared RPG parameters",
        default: "",
    },
];
const fn c_program_parameters() -> [CommandParameter; CLPGM_PARAMS.len() + 3] {
    let mut result = [CLPGM_PARAMS[0]; CLPGM_PARAMS.len() + 3];
    let mut index = 0;
    while index < CLPGM_PARAMS.len() {
        result[index] = CLPGM_PARAMS[index];
        index += 1;
    }
    result[index] = CommandParameter {
        name: "MODULE",
        type_: "CHAR",
        required: false,
        values: "1..8 explicit LIB/MODULE C or CL text-v1 dependencies; main source required",
        default: "",
    };
    result[index + 1] = REPORT_PARAMS[0];
    result[index + 2] = REPORT_PARAMS[1];
    result
}
const CPGM_PARAMS: [CommandParameter; CLPGM_PARAMS.len() + 3] = c_program_parameters();
const fn c_module_parameters() -> [CommandParameter; CLPGM_PARAMS.len()] {
    let mut result = [CLPGM_PARAMS[0]; CLPGM_PARAMS.len()];
    let mut index = 0;
    while index < result.len() {
        result[index] = CLPGM_PARAMS[index];
        index += 1;
    }
    result[0] = CommandParameter {
        name: "MODULE",
        type_: "QUAL",
        required: true,
        values: "LIB/MODULE; native C relocatable, not callable",
        default: "",
    };
    result
}
const CMOD_PARAMS: [CommandParameter; CLPGM_PARAMS.len()] = c_module_parameters();
const CLMOD_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        values: "LIB/MODULE; CL text-v1 relocatable, not callable",
        ..CMOD_PARAMS[0]
    },
    CLPGM_PARAMS[1],
    CLPGM_PARAMS[2],
    CommandParameter {
        name: "ENTRY",
        type_: "CHAR",
        required: true,
        values: "explicit L400CL_ uppercase C entry, max63bytes",
        default: "",
    },
    CLPGM_PARAMS[3],
    CLPGM_PARAMS[4],
    CLPGM_PARAMS[5],
    CLPGM_PARAMS[6],
];
const CBL_BASE_PARAMS: &[CommandParameter] = &[
    CLPGM_PARAMS[0],
    CLPGM_PARAMS[1],
    CLPGM_PARAMS[2],
    CLPGM_PARAMS[3],
    CLPGM_PARAMS[4],
    CLPGM_PARAMS[5],
    CLPGM_PARAMS[6],
    CLPGM_PARAMS[7],
    CLPGM_PARAMS[8],
    CommandParameter {
        name: "SRCFMT",
        type_: "CHAR",
        required: false,
        values: "*FREE,*FIXED",
        default: "*FREE",
    },
];
const fn cobol_module_parameters() -> [CommandParameter; CBL_BASE_PARAMS.len() + 3] {
    let mut result = [CBL_BASE_PARAMS[0]; CBL_BASE_PARAMS.len() + 3];
    let mut i = 0;
    while i < CBL_BASE_PARAMS.len() {
        result[i] = CBL_BASE_PARAMS[i];
        i += 1;
    }
    result[0] = CommandParameter {
        values: "LIB/MODULE; native GnuCOBOL relocatable, not callable",
        ..CMOD_PARAMS[0]
    };
    result[i] = CommandParameter {
        name: "SQLPREFIX",
        type_: "CHAR",
        required: false,
        values: "*NONE or explicit COBSQL2 prefix1..14; free subset, borrowed ABI1 SQL context required",
        default: "*NONE",
    };
    result[i + 1] = CommandParameter {
        name: "RCDSRCFILE",
        type_: "QUAL",
        required: false,
        values: "authorized LIB/SRC COBRECSQL1 config; native module with caller Context2, no static program binding",
        default: "",
    };
    result[i + 2] = CommandParameter {
        name: "RCDSRCMBR",
        type_: "NAME",
        required: false,
        values: "explicit COBRECSQL1 configuration member; requires RCDSRCFILE",
        default: "",
    };
    result
}
const CBLMOD_PARAMS: [CommandParameter; CBL_BASE_PARAMS.len() + 3] = cobol_module_parameters();
const fn cobol_program_parameters() -> [CommandParameter; CBL_BASE_PARAMS.len() + 4] {
    let mut result = [CBL_BASE_PARAMS[0]; CBL_BASE_PARAMS.len() + 4];
    let mut i = 0;
    while i < CBL_BASE_PARAMS.len() {
        result[i] = CBL_BASE_PARAMS[i];
        i += 1;
    }
    result[i] = CommandParameter {
        name: "MODULE",
        type_: "CHAR",
        required: false,
        values: "1..8 explicit LIB/MODULE C, CL or native COBOL dependencies; COBOL main required",
        default: "",
    };
    result[i + 1] = CommandParameter {
        name: "SQLPREFIX",
        type_: "CHAR",
        required: false,
        values: "*NONE or explicit COBSQL2 free prefix; inherited authenticated job SQL, no includes/modules",
        default: "*NONE",
    };
    result[i + 2] = REPORT_PARAMS[0];
    result[i + 3] = REPORT_PARAMS[1];
    result
}
const CBLPGM_PARAMS: [CommandParameter; CBL_BASE_PARAMS.len() + 4] = cobol_program_parameters();
const MENU_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MENU",
        type_: "QUAL",
        required: true,
        values: "built-in, *INL or [library/]menu",
        default: "MAIN",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        values: "optional persistent identity",
        default: "",
    },
];
const SEU_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "QGPL/QCLSRC",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: true,
        values: "member name",
        default: "",
    },
];
const SQL_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "STMT",
    type_: "CHAR",
    required: false,
    values: "SQL statement",
    default: "",
}];
const FILE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: false,
        values: "member name",
        default: "PF_MEMBER",
    },
];
const SOURCE_FILE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "description",
        default: "",
    },
];
const SOURCE_MEMBER_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: true,
        values: "member",
        default: "",
    },
    CommandParameter {
        name: "SRCTYPE",
        type_: "CHAR",
        required: false,
        values: "source type for SRC files",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "description for SRC files",
        default: "",
    },
];
const FILE_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*CURLIB",
    },
    CommandParameter {
        name: "RCDLEN",
        type_: "DEC",
        required: false,
        values: "record length",
        default: "80",
    },
    CommandParameter {
        name: "FIELDS",
        type_: "CHAR",
        required: false,
        values: "field definition list",
        default: "",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: false,
        values: "key field",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "description",
        default: "",
    },
    CommandParameter {
        name: "RETAIN",
        type_: "DEC",
        required: false,
        values: "retention days",
        default: "7",
    },
    CommandParameter {
        name: "ROUTING",
        type_: "CHAR",
        required: false,
        values: "routing name",
        default: "QBATCH",
    },
    CommandParameter {
        name: "STATUS",
        type_: "CHAR",
        required: false,
        values: "service: *READY,*HELD; *SAVED local only",
        default: "*READY",
    },
    CommandParameter {
        name: "DDS",
        type_: "CHAR",
        required: false,
        values: "DDS source; runtime PostgreSQL profile",
        default: "",
    },
    CommandParameter {
        name: "SRCFILE",
        type_: "NAME",
        required: false,
        values: "source file; requires SRCMBR",
        default: "",
    },
    CommandParameter {
        name: "SRCMBR",
        type_: "NAME",
        required: false,
        values: "DDS member",
        default: "",
    },
];
const LF_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*CURLIB",
    },
    CommandParameter {
        name: "SRCFILE",
        type_: "NAME",
        required: false,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "SRCLIB",
        type_: "NAME",
        required: false,
        values: "source library",
        default: "*LIBL",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: false,
        values: "key expression",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "description",
        default: "",
    },
    CommandParameter {
        name: "DDS",
        type_: "CHAR",
        required: false,
        values: "DDS source with PFILE; runtime PostgreSQL profile",
        default: "",
    },
    CommandParameter {
        name: "SRCMBR",
        type_: "NAME",
        required: false,
        values: "DDS member of SRCFILE",
        default: "",
    },
];
const FILE_CONFIRM_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: false,
        values: "member name",
        default: "PF_MEMBER",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
];
const WRITE_FILE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: false,
        values: "member name",
        default: "PF_MEMBER",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: false,
        values: "record key",
        default: "",
    },
    CommandParameter {
        name: "DATA",
        type_: "CHAR",
        required: true,
        values: "record data",
        default: "",
    },
];
const MEMBER_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: true,
        values: "member name",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
    CommandParameter {
        name: "REVISION",
        type_: "CHAR",
        required: false,
        values: "selected member revision",
        default: "",
    },
];
const MEMBER_COPY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: true,
        values: "source member",
        default: "",
    },
    CommandParameter {
        name: "TOMBR",
        type_: "NAME",
        required: true,
        values: "target member",
        default: "",
    },
    CommandParameter {
        name: "TOFILE",
        type_: "CHAR",
        required: false,
        values: "destination source file",
        default: "",
    },
    CommandParameter {
        name: "REVISION",
        type_: "CHAR",
        required: false,
        values: "source member revision",
        default: "",
    },
];
const MEMBER_CHANGE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "MBR",
        type_: "NAME",
        required: true,
        values: "member name",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "member text",
        default: "",
    },
    CommandParameter {
        name: "SRCTYPE",
        type_: "CHAR",
        required: false,
        values: "source type, *SAME, *NONE",
        default: "",
    },
    CommandParameter {
        name: "REVISION",
        type_: "CHAR",
        required: false,
        values: "selected member revision",
        default: "",
    },
];
const SOURCE_COPY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "FROMFILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "TOFILE",
        type_: "NAME",
        required: true,
        values: "LIB/FILE",
        default: "",
    },
    CommandParameter {
        name: "FROMMBR",
        type_: "NAME",
        required: true,
        values: "source member",
        default: "",
    },
    CommandParameter {
        name: "TOMBR",
        type_: "NAME",
        required: false,
        values: "target member",
        default: "*FROMMBR",
    },
    CommandParameter {
        name: "MBROPT",
        type_: "CHAR",
        required: false,
        values: "*REPLACE,*ADD",
        default: "*REPLACE",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "*SAME,*FROMMBR",
        default: "*SAME",
    },
    CommandParameter {
        name: "SRCTYPE",
        type_: "CHAR",
        required: false,
        values: "*SAME,*FROMMBR",
        default: "*SAME",
    },
    CommandParameter {
        name: "REVISION",
        type_: "CHAR",
        required: false,
        values: "source revision",
        default: "",
    },
    CommandParameter {
        name: "TOREVISION",
        type_: "CHAR",
        required: false,
        values: "target revision or *NEW",
        default: "",
    },
];
const DTAQ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAQ",
        type_: "NAME",
        required: true,
        values: "LIB/DTAQ",
        default: "",
    },
    CommandParameter {
        name: "MSG",
        type_: "CHAR",
        required: false,
        values: "message text",
        default: "",
    },
];
const DTAQ_REVIEW_ID: CommandParameter = CommandParameter {
    name: "OBJID",
    type_: "CHAR",
    required: false,
    values: "reviewed stable queue ID; L400 extension",
    default: "",
};
const DTAQ_KEY: CommandParameter = CommandParameter {
    name: "KEYHEX",
    type_: "CHAR",
    required: false,
    values: "exact binary key, 1..256 bytes in hexadecimal; keyed queues require it",
    default: "",
};
const DTAQ_DISPLAY_PARAMS: &[CommandParameter] = &[
    DTAQ_PARAMS[0],
    DTAQ_CREATE_PARAMS[1],
    DTAQ_KEY,
    CommandParameter {
        name: "KEYORDER",
        type_: "CHAR",
        required: false,
        values: "EQ,NE,LT,LE,GT,GE; ascending binary keys",
        default: "",
    },
];
const DTAQ_SEND_PARAMS: &[CommandParameter] = &[
    DTAQ_PARAMS[0],
    DTAQ_CREATE_PARAMS[1],
    CommandParameter {
        values: "UTF-8 text; exactly one of MSG or DATAHEX",
        ..DTAQ_PARAMS[1]
    },
    CommandParameter {
        name: "DATAHEX",
        type_: "CHAR",
        required: false,
        values: "0..64512 FIFO, 1..64512 keyed binary bytes; exclusive with MSG",
        default: "",
    },
    DTAQ_REVIEW_ID,
    DTAQ_KEY,
];
const DTAQ_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAQ",
        type_: "NAME",
        required: true,
        values: "LIB/DTAQ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*CURLIB",
    },
    CommandParameter {
        name: "SEQ",
        type_: "CHAR",
        required: false,
        values: "*FIFO,*KEYED (sled only)",
        default: "*FIFO",
    },
    CommandParameter {
        name: "KEYLEN",
        type_: "INT",
        required: false,
        values: "required for *KEYED, 1..256 bytes; immutable",
        default: "",
    },
    CommandParameter {
        name: "MAXLEN",
        type_: "INT",
        required: false,
        values: "optional immutable sled entry limit, 1..64512 bytes; omitted preserves legacy",
        default: "",
    },
    CommandParameter {
        name: "MAXENTRIES",
        type_: "INT",
        required: false,
        values: "optional immutable sled live-entry capacity, 1..4096; omitted preserves legacy",
        default: "",
    },
    CommandParameter {
        name: "MAXBYTES",
        type_: "INT",
        required: false,
        values: "optional immutable live-payload bytes, 1..8388608; requires explicit MAXENTRIES",
        default: "",
    },
];
const DTAQ_RECEIVE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAQ",
        type_: "NAME",
        required: true,
        values: "LIB/DTAQ",
        default: "",
    },
    CommandParameter {
        name: "LIB",
        type_: "NAME",
        required: false,
        values: "library name",
        default: "*LIBL",
    },
    CommandParameter {
        name: "WAIT",
        type_: "DEC",
        required: false,
        values: "seconds",
        default: "0",
    },
    CommandParameter {
        name: "RCVFMT",
        type_: "CHAR",
        required: false,
        values: "*HEX binary FIFO/keyed receipt; keyed requires KEYHEX, supports KEYORDER/PEEK; WAIT0..30, OBJID only WAIT0",
        default: "",
    },
    CommandParameter {
        name: "MAXLEN",
        type_: "DEC",
        required: false,
        values: "0..64512 bytes with RCVFMT(*HEX); oversized selected entry preserved without skipping",
        default: "",
    },
    DTAQ_REVIEW_ID,
    DTAQ_KEY,
    CommandParameter {
        name: "KEYORDER",
        type_: "CHAR",
        required: false,
        values: "EQ,NE,LT,LE,GT,GE; lowest qualifying binary key then FIFO",
        default: "",
    },
    CommandParameter {
        name: "PEEK",
        type_: "CHAR",
        required: false,
        values: "*YES non-consuming exact-key view, *NO consume; extension",
        default: "*NO",
    },
];
const LEGACY_RECOVERY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOB",
        type_: "DEC",
        required: true,
        values: "positive durable job number",
        default: "",
    },
    CommandParameter {
        name: "LIBID",
        type_: "CHAR",
        required: true,
        values: "reviewed current QSYS ID",
        default: "",
    },
    CommandParameter {
        name: "REVIEW",
        type_: "CHAR",
        required: true,
        values: "exact record review digest from L400DSPLEG",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*NO|*YES",
        default: "*NO",
    },
];
const BATCH_SBS_DISPLAY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT (registered exact identity)",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        values: "reviewed persistent ID",
        default: "",
    },
];
const BATCH_SBS_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "",
        default: "",
    },
];
const BATCH_SBS_ADD_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
    CommandParameter {
        name: "MAXACT",
        type_: "UINT",
        required: false,
        values: "1..64",
        default: "1",
    },
];
const BATCH_SBS_REMOVE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
];
const BATCH_SBS_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "",
    },
];
const BATCH_QUEUE_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOBQ",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "",
        default: "",
    },
];
const BATCH_QUEUE_ADD_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOBQ",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
    CommandParameter {
        name: "SBS",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "SBSID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent subsystem ID",
        default: "",
    },
    CommandParameter {
        name: "MAXACT",
        type_: "UINT",
        required: false,
        values: "1..64",
        default: "1",
    },
];
const BATCH_QUEUE_REMOVE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOBQ",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
];
const BATCH_QUEUE_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOBQ",
        type_: "QUALIFIED",
        required: true,
        values: "LIBRARY/OBJECT; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "Reviewed persistent ID",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "",
    },
];

const CMD_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "CMD",
    type_: "NAME",
    required: true,
    values: "command name",
    default: "",
}];
const WRKCMD_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "CMD",
        type_: "NAME",
        required: false,
        values: "command pattern",
        default: "*ALL",
    },
    CommandParameter {
        name: "AUTH",
        type_: "CHAR",
        required: false,
        values: "*USE,*CHANGE,*ALL",
        default: "*ALL",
    },
    CommandParameter {
        name: "STATUS",
        type_: "CHAR",
        required: false,
        values: "*ALL,L0,L1,L2,L3,L4,L5,planned,stub-visible,partial,operational,ibmi-shaped,release-gated",
        default: "*ALL",
    },
];
const SAVE_NAME: CommandParameter = CommandParameter {
    name: "SAVF",
    type_: "NAME",
    required: true,
    values: "local save name, up to 10 letters or digits",
    default: "",
};
const SAVE_LIBRARY: CommandParameter = CommandParameter {
    name: "LIB",
    type_: "NAME",
    required: true,
    values: "permanent application or data library with supported objects",
    default: "",
};
const SAVE_IDENTITY: CommandParameter = CommandParameter {
    name: "IDENTITY",
    type_: "CHAR",
    required: false,
    values: "*SAMEBOOT|*REVALIDATE|*MAPUID (requires MAPUSER)",
    default: "*SAMEBOOT",
};
const SAVE_MAPPING: CommandParameter = CommandParameter {
    name: "MAPUSER",
    type_: "CHAR",
    required: false,
    values: "PROFILE:OLDUID:NEWUID for a private *USE or *CHANGE grant",
    default: "",
};
const SAVE_CONFIRM: CommandParameter = CommandParameter {
    name: "CONFIRM",
    type_: "CHAR",
    required: true,
    values: "*YES",
    default: "",
};
const SAVE_TARGET: CommandParameter = CommandParameter {
    name: "OBJ",
    type_: "QUAL",
    required: true,
    values: "permanent LIB/OBJECT",
    default: "",
};
const SAVE_KIND: CommandParameter = CommandParameter {
    name: "OBJTYPE",
    type_: "CHAR",
    required: true,
    values: "*DTAARA|*DTAQ|*FILE (PostgreSQL PF)",
    default: "",
};
const SAVE_HASH: CommandParameter = CommandParameter {
    name: "SHA256",
    type_: "CHAR",
    required: true,
    values: "64 hex digits from trusted save receipt",
    default: "",
};
const PROFILE_TARGET: CommandParameter = CommandParameter {
    name: "USRPRF",
    type_: "NAME",
    required: true,
    values: "installed operator",
    default: "",
};
const PROFILE_CONFIRM: CommandParameter = CommandParameter {
    name: "CONFIRM",
    type_: "CHAR",
    required: true,
    values: "*YES",
    default: "",
};
const PROFILE_UID: CommandParameter = CommandParameter {
    name: "UID",
    type_: "DEC",
    required: true,
    values: "current UID in WRKUSRPRF",
    default: "",
};
const USER_PROFILE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "USRPRF",
        type_: "NAME",
        required: false,
        values: "user profile",
        default: "*ALL",
    },
    CommandParameter {
        name: "ACTION",
        type_: "CHAR",
        required: false,
        values: "*LIST,*DISPLAY,*CREATE (F6 on the installed console)",
        default: "*LIST",
    },
    CommandParameter {
        name: "GROUP",
        type_: "NAME",
        required: false,
        values: "F6 only, application group or *NONE",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "F6 only, confirm with F10 on the local console",
        default: "",
    },
];
const WRITER_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: true,
        values: "LIB/OUTQ with current *ALL; explicit synthetic fixture only",
        default: "",
    },
    CommandParameter {
        name: "WTR",
        type_: "NAME",
        required: true,
        values: "immutable writer name",
        default: "",
    },
    CommandParameter {
        name: "DEST",
        type_: "NAME",
        required: true,
        values: "opaque synthetic destination label; no path/network",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        values: "reviewed OUTQ identity; mismatch rejects configuration",
        default: "",
    },
];
const WRITER_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "WTR",
    type_: "NAME",
    required: true,
    values: "writer name; owner plus current OUTQ *ALL for control",
    default: "",
}];
const WRITER_QUERY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "WTR",
        type_: "NAME",
        required: false,
        values: "writer name",
        default: "",
    },
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: false,
        values: "LIB/OUTQ with current *ALL",
        default: "",
    },
];
const WRITER_RECON_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "WTR",
        type_: "NAME",
        required: true,
        values: "interrupted synthetic writer",
        default: "",
    },
    CommandParameter {
        name: "ACTION",
        type_: "CHAR",
        required: true,
        values: "DELIVERED requires exact private effect receipt; CANCEL does not undo output",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const SERVICE_OUTQ_ID: CommandParameter = CommandParameter {
    name: "OUTQID",
    type_: "CHAR",
    required: false,
    values: "original object ID with one qualified OUTQ",
    default: "",
};
const SERVICE_WORK_OUTQ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "CHAR",
        required: false,
        values: "*ALL, LIB/*ALL or LIB/OUTQ",
        default: "*ALL",
    },
    SERVICE_OUTQ_ID,
];
const SERVICE_OUTQ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: true,
        values: "LIB/OUTQ; current authority required",
        default: "",
    },
    SERVICE_OUTQ_ID,
];
const SERVICE_SPLF_LIST_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: false,
        values: "LIB/OUTQ",
        default: "",
    },
    CommandParameter {
        name: "SPLF",
        type_: "DEC",
        required: false,
        values: "positive durable spool number",
        default: "",
    },
    CommandParameter {
        name: "JOB",
        type_: "CHAR",
        required: false,
        values: "number or number/user/name with current job and queue authority",
        default: "",
    },
    SERVICE_OUTQ_ID,
];
const SERVICE_SPOOL_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: true,
        values: "LIB/OUTQ with current *CHANGE",
        default: "",
    },
    CommandParameter {
        name: "OUTQID",
        type_: "CHAR",
        required: false,
        values: "require the original DSPOUTQ object ID at admission",
        default: "",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: true,
        values: "idempotence key, 1..128 graphic ASCII bytes",
        default: "",
    },
    CommandParameter {
        name: "NAME",
        type_: "NAME",
        required: false,
        values: "spool label",
        default: "QPRINT",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: true,
        values: "1..65536 UTF-8 bytes; no source path or destination",
        default: "",
    },
];
const OUTQ_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: true,
        values: "explicit LIB/OUTQ with library *CHANGE, new queue public *EXCLUDE",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "description up to 256 bytes",
        default: "",
    },
];
const OUTQ_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "NAME",
        required: true,
        values: "explicit LIB/OUTQ; unregistered synthetic queue only",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "reviewed current OUTQ identity",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const OUTQ_RENAME_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OUTQ",
        type_: "QUAL",
        required: true,
        values: "explicit LIB/OUTQ; empty synthetic queue",
        default: "",
    },
    CommandParameter {
        name: "NEWNAME",
        type_: "NAME",
        required: true,
        values: "new unqualified name in the same library",
        default: "",
    },
    OUTQ_DELETE_PARAMS[1],
    OUTQ_DELETE_PARAMS[2],
];
const SPLF_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SPLF",
        type_: "NAME",
        required: true,
        values: "configured service: positive durable number; legacy local: file id",
        default: "",
    },
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: false,
        values: "legacy local only; configured service rejects FILE",
        default: "",
    },
];
const SPLF_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SPLF",
        type_: "NAME",
        required: true,
        values: "configured service: positive durable number; legacy local: file id",
        default: "",
    },
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: false,
        values: "legacy local only; configured service rejects FILE",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: false,
        values: "*YES,*NO",
        default: "*NO",
    },
];
const SPLF_CHANGE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SPLF",
        type_: "NAME",
        required: true,
        values: "configured service: positive durable number; legacy local: file id",
        default: "",
    },
    CommandParameter {
        name: "FILE",
        type_: "NAME",
        required: false,
        values: "legacy local only; configured service rejects FILE",
        default: "",
    },
    CommandParameter {
        name: "STATUS",
        type_: "CHAR",
        required: false,
        values: "service: *READY,*HELD, exclusive with OUTQ or RTNDAYS; *SAVED local only",
        default: "",
    },
    CommandParameter {
        name: "STATE",
        type_: "CHAR",
        required: false,
        values: "legacy local only; configured service rejects STATE",
        default: "",
    },
    CommandParameter {
        name: "OUTQ",
        type_: "QUAL",
        required: false,
        values: "authenticated service: LIB/OUTQ for ready/held output, exclusive with STATUS or RTNDAYS",
        default: "",
    },
    CommandParameter {
        name: "RTNDAYS",
        type_: "INT",
        required: false,
        values: "authenticated service: minimum preservation in days (1..3650), extend only, exclusive with STATUS or OUTQ",
        default: "",
    },
];
const POWER_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OPTION",
        type_: "CHAR",
        required: false,
        values: "*CNTRLD,*RESTART",
        default: "*CNTRLD",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const SUBMIT_JOB_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "CMD",
        type_: "CHAR",
        required: true,
        values: "command string",
        default: "",
    },
    CommandParameter {
        name: "JOB",
        type_: "NAME",
        required: false,
        values: "job name",
        default: "QBATCH",
    },
    CommandParameter {
        name: "JOBQ",
        type_: "CHAR",
        required: false,
        values: "job queue",
        default: "QBATCH",
    },
    CommandParameter {
        name: "JOBPTY",
        type_: "INT",
        required: false,
        values: "1-99 (smaller runs first)",
        default: "50",
    },
    CommandParameter {
        name: "JOBD",
        type_: "QUAL",
        required: false,
        values: "immutable LIB/JOBD; authenticated identity remains caller",
        default: "",
    },
    CommandParameter {
        name: "RTGDTA",
        type_: "CHAR",
        required: false,
        values: "opt-in exact ASCII 1..80; requires JOBD; no routing steps",
        default: "",
    },
    CommandParameter {
        name: "AT",
        type_: "CHAR",
        required: false,
        values: "YYYY-MM-DDTHH:MM:SS; single occurrence",
        default: "",
    },
    CommandParameter {
        name: "TIMEZONE",
        type_: "CHAR",
        required: false,
        values: "explicit system IANA zone; required with AT",
        default: "",
    },
    CommandParameter {
        name: "FOLD",
        type_: "CHAR",
        required: false,
        values: "*REJECT|*FIRST|*LAST for repeated local hour; omitted rejects ambiguity",
        default: "",
    },
    CommandParameter {
        name: "MISSED",
        type_: "CHAR",
        required: false,
        values: "*RUNONCE|*SKIP; required with AT",
        default: "",
    },
    CommandParameter {
        name: "GRACE",
        type_: "INT",
        required: false,
        values: "0..86400 seconds; required with AT",
        default: "",
    },
    CommandParameter {
        name: "REPEAT",
        type_: "CHAR",
        required: false,
        values: "*DAILY,*WEEKLY; civil recurrence; finite series admits atomically",
        default: "",
    },
    CommandParameter {
        name: "COUNT",
        type_: "CHAR",
        required: false,
        values: "2..32 finite or *UNBOUNDED with explicit WINDOW(1..32); required with REPEAT",
        default: "",
    },
    CommandParameter {
        name: "WINDOW",
        type_: "INT",
        required: false,
        values: "1..32; required only with COUNT(*UNBOUNDED)",
        default: "",
    },
];

const BUDGET_REFERENCE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SCOPE",
        type_: "ENUM",
        required: true,
        values: "*JOBQ|*SBS|*USRPRF",
        default: "*JOBQ",
    },
    CommandParameter {
        name: "OBJ",
        type_: "QUAL",
        required: true,
        values: "registered LIB/object; profiles remain QSYS",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "reviewed persistent identity",
        default: "",
    },
    CommandParameter {
        name: "UID",
        type_: "INT",
        required: false,
        values: "reviewed NSS UID; required to change a profile budget",
        default: "",
    },
];
const CURSOR_DISPLAY_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "CURSOR",
    type_: "INT",
    required: true,
    values: "original durable cursor number",
    default: "",
}];
const CURSOR_CONTROL_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "CURSOR",
        type_: "INT",
        required: true,
        values: "original durable cursor number",
        default: "",
    },
    CommandParameter {
        name: "ACTION",
        type_: "CHAR",
        required: true,
        values: "*HOLD,*RELEASE,*CANCEL",
        default: "",
    },
    CommandParameter {
        name: "REVIEW",
        type_: "CHAR",
        required: true,
        values: "exact current cursor review token",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const SERIES_DISPLAY_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "SERIES",
    type_: "INT",
    required: true,
    values: "original first durable number",
    default: "",
}];
const SERIES_CONTROL_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SERIES",
        type_: "INT",
        required: true,
        values: "original first durable number",
        default: "",
    },
    CommandParameter {
        name: "ACTION",
        type_: "CHAR",
        required: true,
        values: "*HOLD,*RELEASE,*CANCEL",
        default: "",
    },
    CommandParameter {
        name: "REVIEW",
        type_: "CHAR",
        required: true,
        values: "exact current series review token",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const BUDGET_CHANGE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "SCOPE",
        type_: "ENUM",
        required: true,
        values: "*JOBQ|*SBS|*USRPRF",
        default: "*JOBQ",
    },
    CommandParameter {
        name: "OBJ",
        type_: "QUAL",
        required: true,
        values: "registered LIB/object; profiles remain QSYS",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "reviewed persistent identity",
        default: "",
    },
    CommandParameter {
        name: "ASMB",
        type_: "CHAR",
        required: true,
        values: "declared class virtual caps MiB 64..1048576 or *NONE; not RSS",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "ENUM",
        required: true,
        values: "*YES",
        default: "*NO",
    },
    CommandParameter {
        name: "UID",
        type_: "INT",
        required: false,
        values: "reviewed NSS UID; required to change a profile budget",
        default: "",
    },
    CommandParameter {
        name: "MAXACTIVE",
        type_: "CHAR",
        required: false,
        values: "profile active-attempt ceiling: *KEEP|*NONE|1..1024",
        default: "*KEEP",
    },
];
const ROUTING_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "RTG",
        type_: "QUAL",
        required: true,
        values: "new LIB/RTG",
        default: "",
    },
    CommandParameter {
        name: "SBS",
        type_: "QUAL",
        required: true,
        values: "registered LIB/SBS; non-QSYS requires registry17",
        default: "",
    },
    CommandParameter {
        name: "SBSID",
        type_: "CHAR",
        required: true,
        values: "reviewed persistent subsystem ID",
        default: "",
    },
    CommandParameter {
        name: "SEQ",
        type_: "INT",
        required: true,
        values: "L400 sequence 1..9999",
        default: "",
    },
    CommandParameter {
        name: "CMPVAL",
        type_: "CHAR",
        required: true,
        values: "exact ASCII 1..80 or *ANY",
        default: "",
    },
    CommandParameter {
        name: "CLS",
        type_: "QUAL",
        required: true,
        values: "reviewed LIB/CLS",
        default: "",
    },
    CommandParameter {
        name: "CLSID",
        type_: "CHAR",
        required: true,
        values: "reviewed class ID",
        default: "",
    },
    CommandParameter {
        name: "CLSDIGEST",
        type_: "CHAR",
        required: true,
        values: "reviewed class SHA256",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "ENUM",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const ROUTING_REFERENCE_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "RTG",
    type_: "QUAL",
    required: true,
    values: "explicit LIB/RTG",
    default: "",
}];
const ROUTING_DELETE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "RTG",
        type_: "QUAL",
        required: true,
        values: "explicit LIB/RTG",
        default: "",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: true,
        values: "reviewed routing ID",
        default: "",
    },
    CommandParameter {
        name: "DIGEST",
        type_: "CHAR",
        required: true,
        values: "reviewed routing SHA256",
        default: "",
    },
    CommandParameter {
        name: "CONFIRM",
        type_: "ENUM",
        required: true,
        values: "*YES",
        default: "*NO",
    },
];
const CLASS_REFERENCE_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "CLS",
    type_: "QUAL",
    required: true,
    values: "explicit LIB/CLS",
    default: "",
}];
const CLASS_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "CLS",
        type_: "QUAL",
        required: true,
        values: "explicit LIB/CLS",
        default: "",
    },
    CommandParameter {
        name: "CPUSEC",
        type_: "INT",
        required: false,
        values: "Linux RLIMIT_CPU seconds 1..20; termination, not IBM hold",
        default: "20",
    },
    CommandParameter {
        name: "MEMMB",
        type_: "INT",
        required: false,
        values: "Linux virtual-address-space MiB 64..2048",
        default: "2048",
    },
    CommandParameter {
        name: "TIMEOUT",
        type_: "INT",
        required: false,
        values: "Linux elapsed CALL deadline seconds 1..120 (legacy class1/2 max30)",
        default: "30",
    },
    CommandParameter {
        name: "RUNPTY",
        type_: "CHAR",
        required: false,
        values: "1 highest..99 lowest or *INHERIT; Linux fair nice0..19, no privileged boost",
        default: "*INHERIT",
    },
];
const JOBD_REFERENCE_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "JOBD",
    type_: "QUAL",
    required: true,
    values: "explicit LIB/JOBD",
    default: "",
}];
const JOBD_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "JOBD",
        type_: "QUAL",
        required: true,
        values: "explicit LIB/JOBD",
        default: "",
    },
    CommandParameter {
        name: "CLS",
        type_: "QUAL",
        required: true,
        values: "immutable class reference",
        default: "",
    },
    CommandParameter {
        name: "JOBQ",
        type_: "CHAR",
        required: false,
        values: "authorized LIB/QUEUE (payload5) or legacy QSYS queue name",
        default: "QBATCH",
    },
    CommandParameter {
        name: "JOBPTY",
        type_: "INT",
        required: false,
        values: "dispatch priority 1..99",
        default: "50",
    },
    CommandParameter {
        name: "CURLIB",
        type_: "NAME",
        required: true,
        values: "authorized persistent current library",
        default: "",
    },
    CommandParameter {
        name: "INLLIBL",
        type_: "CHAR",
        required: true,
        values: "unique authorized persistent libraries; no QTEMP",
        default: "",
    },
    CommandParameter {
        name: "AGESTEP",
        type_: "CHAR",
        required: false,
        values: "eligible dispatches per priority point: 1..1000 or *NONE",
        default: "*NONE",
    },
];
const MESSAGE_FILE_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGF",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "0..256 UTF-8 bytes",
        default: "",
    },
];
const MESSAGE_FILE_ADD_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGF",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "MSGID",
        type_: "CHAR",
        required: true,
        values: "AAA0000",
        default: "",
    },
    CommandParameter {
        name: "MSGTYPE",
        type_: "CHAR",
        required: true,
        values: "*INQ *INFO *DIAG",
        default: "",
    },
    CommandParameter {
        name: "MSG",
        type_: "CHAR",
        required: true,
        values: "Message text; {1}..{8} with PARMS; double braces for literal braces",
        default: "",
    },
    CommandParameter {
        name: "PARMS",
        type_: "DEC",
        required: false,
        values: "0..8 declared text variables",
        default: "0",
    },
    CommandParameter {
        name: "SEV",
        type_: "DEC",
        required: false,
        values: "0..99 explicit local severity; default0",
        default: "0",
    },
];
const MESSAGE_FILE_DISPLAY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGF",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "MSGID",
        type_: "CHAR",
        required: false,
        values: "AAA0000; omitted lists all",
        default: "",
    },
];
const DATA_AREA_CREATE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAARA",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "TYPE",
        type_: "CHAR",
        required: true,
        values: "*CHAR,*LGL,*DEC",
        default: "",
    },
    CommandParameter {
        name: "LEN",
        type_: "DEC",
        required: true,
        values: "CHAR:1..2000; LGL:1; DEC:precision1..63 scale0..precision (both required)",
        default: "",
    },
    CommandParameter {
        name: "VALUE",
        type_: "CHAR",
        required: false,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "TEXT",
        type_: "CHAR",
        required: false,
        values: "",
        default: "",
    },
];
const DATA_AREA_READ_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAARA",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "POS",
        type_: "DEC",
        required: false,
        values: "1..2000",
        default: "1",
    },
    CommandParameter {
        name: "LEN",
        type_: "DEC",
        required: false,
        values: "1..2000",
        default: "",
    },
];
const DATA_AREA_CHANGE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "DTAARA",
        type_: "QUAL",
        required: true,
        values: "",
        default: "",
    },
    CommandParameter {
        name: "POS",
        type_: "DEC",
        required: false,
        values: "1..2000",
        default: "1",
    },
    CommandParameter {
        name: "LEN",
        type_: "DEC",
        required: false,
        values: "1..2000",
        default: "",
    },
    CommandParameter {
        name: "VALUE",
        type_: "CHAR",
        required: true,
        values: "",
        default: "",
    },
];

const INQUIRY_SEND_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "TOMSGQ",
        type_: "QUAL",
        required: false,
        values: "library/queue; required for queued messages; forbidden for *ESCAPE",
        default: "",
    },
    CommandParameter {
        name: "MSGTYPE",
        type_: "CHAR",
        required: false,
        values: "*INQ *INFO *DIAG *ESCAPE; *ESCAPE requires MSGF/MSGID, no TOMSGQ/KEY",
        default: "",
    },
    CommandParameter {
        name: "SEV",
        type_: "DEC",
        required: false,
        values: "0..99 inline only; omitted is0; MSGF uses its definition",
        default: "",
    },
    CommandParameter {
        name: "MSG",
        type_: "CHAR",
        required: false,
        values: "1..4096 UTF-8 bytes; required with MSGTYPE unless MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: false,
        values: "1..128 ASCII; required for queued messages; forbidden for *ESCAPE",
        default: "",
    },
    CommandParameter {
        name: "MSGF",
        type_: "QUAL",
        required: false,
        values: "authorized catalog; pair with MSGID instead of MSG; MSGTYPE only for *ESCAPE",
        default: "",
    },
    CommandParameter {
        name: "MSGID",
        type_: "CHAR",
        required: false,
        values: "AAA0000; requires MSGF; *ESCAPE requires literal CPF0001..CPF9999",
        default: "",
    },
    CommandParameter {
        name: "ARG1",
        type_: "CHAR",
        required: false,
        values: "Variable 1 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG2",
        type_: "CHAR",
        required: false,
        values: "Variable 2 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG3",
        type_: "CHAR",
        required: false,
        values: "Variable 3 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG4",
        type_: "CHAR",
        required: false,
        values: "Variable 4 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG5",
        type_: "CHAR",
        required: false,
        values: "Variable 5 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG6",
        type_: "CHAR",
        required: false,
        values: "Variable 6 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG7",
        type_: "CHAR",
        required: false,
        values: "Variable 7 text; supply in order for MSGF/MSGID",
        default: "",
    },
    CommandParameter {
        name: "ARG8",
        type_: "CHAR",
        required: false,
        values: "Variable 8 text; supply in order for MSGF/MSGID",
        default: "",
    },
];
const MESSAGE_RECEIVE_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGTYPE",
        type_: "CHAR",
        required: false,
        values: "*ALL|*INFO|*DIAG|*INQ",
        default: "*ALL",
    },
    CommandParameter {
        name: "ATTENDED",
        type_: "CHAR",
        required: false,
        values: "*ALL|*YES|*NO",
        default: "*ALL",
    },
    CommandParameter {
        name: "SEV",
        type_: "INT",
        required: false,
        values: "minimum inclusive decimal0..99; filtered reception is non-consuming",
        default: "0",
    },
    CommandParameter {
        name: "MSGQ",
        type_: "QUAL",
        required: true,
        values: "authorized *MSGQ",
        default: "",
    },
    CommandParameter {
        name: "MSGKEY",
        type_: "CHAR",
        required: false,
        values: "*FIRST or positive durable number",
        default: "*FIRST",
    },
    CommandParameter {
        name: "RMV",
        type_: "ENUM",
        required: false,
        values: "*NO|*YES",
        default: "*NO",
    },
    CommandParameter {
        name: "WAIT",
        type_: "INT",
        required: false,
        values: "0..30 seconds for message arrival, not reply",
        default: "0",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: false,
        values: "Required with RMV(*YES) and explicit MSGKEY; attended receipt key, no payload deletion",
        default: "",
    },
];

const INQUIRY_DISPLAY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGTYPE",
        type_: "CHAR",
        required: false,
        values: "*ALL|*INFO|*DIAG|*INQ",
        default: "*ALL",
    },
    CommandParameter {
        name: "ATTENDED",
        type_: "CHAR",
        required: false,
        values: "*ALL|*YES|*NO",
        default: "*ALL",
    },
    CommandParameter {
        name: "SEV",
        type_: "INT",
        required: false,
        values: "minimum inclusive decimal0..99; filtered reception is non-consuming",
        default: "0",
    },
    CommandParameter {
        name: "MSGQ",
        type_: "QUAL",
        required: true,
        values: "library/queue",
        default: "",
    },
    CommandParameter {
        name: "MSGKEY",
        type_: "DEC",
        required: false,
        values: "optional durable inquiry number",
        default: "",
    },
    CommandParameter {
        name: "STATUS",
        type_: "CHAR",
        required: false,
        values: "*ALL|*PENDING|*ANSWERED",
        default: "*ALL",
    },
];
const INQUIRY_REPLY_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGQ",
        type_: "QUAL",
        required: true,
        values: "library/queue",
        default: "",
    },
    CommandParameter {
        name: "MSGKEY",
        type_: "DEC",
        required: true,
        values: "durable inquiry number",
        default: "",
    },
    CommandParameter {
        name: "RPY",
        type_: "CHAR",
        required: true,
        values: "1..2048 UTF-8 bytes",
        default: "",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: true,
        values: "1..128 ASCII idempotency key",
        default: "",
    },
];
const MESSAGE_ACK_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGQ",
        type_: "QUAL",
        required: true,
        values: "library/queue",
        default: "",
    },
    CommandParameter {
        name: "MSGKEY",
        type_: "DEC",
        required: true,
        values: "durable number; inquiries need reply, deletion also needs attendance",
        default: "",
    },
    CommandParameter {
        name: "KEY",
        type_: "CHAR",
        required: true,
        values: "1..128 ASCII operation key; preserve for retry",
        default: "",
    },
];
const INQUIRY_WAIT_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "MSGQ",
        type_: "QUAL",
        required: true,
        values: "library/queue",
        default: "",
    },
    CommandParameter {
        name: "MSGKEY",
        type_: "DEC",
        required: true,
        values: "durable inquiry number",
        default: "",
    },
    CommandParameter {
        name: "WAIT",
        type_: "DEC",
        required: false,
        values: "0..30 seconds",
        default: "0",
    },
];

const GRANT_INSPECTION_PARAMS: &[CommandParameter] = &[CommandParameter {
    name: "OBJ",
    type_: "OBJ",
    required: true,
    values: "library/MSGQ",
    default: "",
}];
const AUTH_PLAN_PARAMS: &[CommandParameter] = &[
    CommandParameter {
        name: "OBJ",
        type_: "OBJ",
        required: true,
        values: "library/MSGQ",
        default: "",
    },
    CommandParameter {
        name: "OP",
        type_: "CHAR",
        required: true,
        values: "PREPARE DISPLAY (no activation)",
        default: "",
    },
    CommandParameter {
        name: "PLAN",
        type_: "CHAR",
        required: true,
        values: "immutable key: 1..64 ASCII letters/digits/_/-",
        default: "",
    },
];

pub const COMMAND_METADATA: &[CommandMetadata] = &[
    CommandMetadata {
        name: "CRTBNDDIR",
        text: "Create immutable local *FILE/BNDDIR with pinned service identities/bytes/contracts",
        authority: "CMD USE + library CHANGE + service USE/EXECUTE",
        parameters: &[
            CommandParameter {
                name: "BNDDIR",
                type_: "QUAL",
                required: true,
                values: "new explicit permanent LIB/NAME; local *FILE/BNDDIR",
                default: "",
            },
            CommandParameter {
                name: "ENTRY",
                type_: "CHAR",
                required: true,
                values: "1..8 distinct explicit LIB/SRVPGM references",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "up to256 bytes without controls",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "DSPBNDDIR",
        text: "Display stored local binding directory pins; no live version adoption",
        authority: "CMD USE + library USE + directory USE",
        parameters: &[CommandParameter {
            name: "BNDDIR",
            type_: "QUAL",
            required: true,
            values: "explicit permanent local *FILE/BNDDIR",
            default: "",
        }],
    },
    CommandMetadata {
        name: "CRTSRVPGM",
        text: "Create local service from SRVPKG, SRVIMG or SRVRES3 data; no replacement or approval",
        authority: "CMD USE + library CHANGE + package USE",
        parameters: &[
            CommandParameter {
                name: "SRVPGM",
                type_: "QUAL",
                required: true,
                values: "new explicit permanent LIB/NAME",
                default: "",
            },
            CommandParameter {
                name: "FROMFILE",
                type_: "QUAL",
                required: true,
                values: "authorized *FILE/SRVPKG, SRVIMG or SRVRES3; metadata only",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "up to 256 bytes without controls",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "DSPSRVPGM",
        text: "Display exact local service contract and construction package; no activation",
        authority: "CMD USE + library USE + service USE",
        parameters: &[CommandParameter {
            name: "SRVPGM",
            type_: "QUAL",
            required: true,
            values: "explicit permanent LIB/NAME",
            default: "",
        }],
    },
    CommandMetadata {
        name: "L400BNDSRV",
        text: "Validate service plan or explicitly admit/revoke reviewed resource3 services or bind application metadata",
        authority: "CMD USE + service USE/EXECUTE; ADMIT/REVOKE also ALL/Admin; PGM target library CHANGE/Add",
        parameters: &[
            CommandParameter {
                name: "SRVPGM",
                type_: "QUAL",
                required: false,
                values: "explicit permanent LIB/NAME",
                default: "",
            },
            CommandParameter {
                name: "BNDDIR",
                type_: "QUAL",
                required: false,
                values: "explicit immutable local directory, exclusive with SRVPGM",
                default: "",
            },
            CommandParameter {
                name: "CONTRACT",
                type_: "CHAR",
                required: true,
                values: "exact SHA256 of full Descriptor or directory manifest; selects exactly one SRVPGM/BNDDIR",
                default: "",
            },
            CommandParameter {
                name: "ACTION",
                type_: "CHAR",
                required: false,
                values: "*CHECK *ADMIT *REVOKE *PGM (SRVRES3 only except CHECK)",
                default: "*CHECK",
            },
            CommandParameter {
                name: "PGM",
                type_: "QUAL",
                required: false,
                values: "new explicit permanent LIB/NAME for ACTION(*PGM)",
                default: "",
            },
            CommandParameter {
                name: "EXPORT",
                type_: "CHAR",
                required: false,
                values: "exact resource3 export for ACTION(*PGM)",
                default: "",
            },
            CommandParameter {
                name: "DISPLAY",
                type_: "CHAR",
                required: false,
                values: "Explicit local Layout JSON for ACTION(*PGM), no authority or SFLCTL inference",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400JRNRCV",
        text: "Manage sealed PF journal receivers and recover committed rows to a new QTEMP file",
        authority: "Permanent PF *ALL. End commitment control for changes. RECOVER requires CRTPF and QTEMP *CHANGE",
        parameters: &[
            CommandParameter {
                name: "FILE",
                type_: "CHAR",
                required: true,
                values: "permanent PostgreSQL PF",
                default: "",
            },
            CommandParameter {
                name: "LIB",
                type_: "CHAR",
                required: false,
                values: "library, *CURLIB or *LIBL",
                default: "*LIBL",
            },
            CommandParameter {
                name: "OP",
                type_: "CHAR",
                required: true,
                values: "CREATE,LIST,HISTORY,POINTS,RECOVER,DELETE",
                default: "",
            },
            CommandParameter {
                name: "RCV",
                type_: "NAME",
                required: false,
                values: "per-PF receiver name for CREATE, POINTS, RECOVER or DELETE",
                default: "",
            },
            CommandParameter {
                name: "RCVID",
                type_: "UINT",
                required: false,
                values: "exact reviewed receiver ID for POINTS, RECOVER or DELETE",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: false,
                values: "RECOVER and DELETE require *YES",
                default: "",
            },
            CommandParameter {
                name: "TOFILE",
                type_: "CHAR",
                required: false,
                values: "new QTEMP/name for RECOVER only",
                default: "",
            },
            CommandParameter {
                name: "ATUTC",
                type_: "CHAR",
                required: false,
                values: "inclusive YYYY-MM-DDTHH:MM:SS.ffffffZ for RECOVER. Omit to use the sealed snapshot",
                default: "",
            },
            CommandParameter {
                name: "FROMID",
                type_: "UINT",
                required: false,
                values: "positive inclusive ID for LIST, HISTORY or POINTS",
                default: "",
            },
            CommandParameter {
                name: "MAXENT",
                type_: "UINT",
                required: false,
                values: "1..128 for LIST, HISTORY or POINTS",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400DSPJRN",
        text: "Inspect committed PostgreSQL PF journal metadata; allocation sequence is not a recovery watermark",
        authority: "Current permanent PF *ALL; no record images or inferred historical Unix identity",
        parameters: &[
            CommandParameter {
                name: "RCVID",
                type_: "UINT",
                required: false,
                values: "sealed receiver ID; omitted selects live committed journal",
                default: "",
            },
            CommandParameter {
                name: "FILE",
                type_: "CHAR",
                required: true,
                values: "permanent PostgreSQL PF; qualified or library list",
                default: "",
            },
            CommandParameter {
                name: "LIB",
                type_: "CHAR",
                required: false,
                values: "library, *CURLIB or *LIBL",
                default: "*LIBL",
            },
            CommandParameter {
                name: "FROMSEQ",
                type_: "UINT",
                required: false,
                values: "1..9223372036854775807 inclusive allocation sequence",
                default: "1",
            },
            CommandParameter {
                name: "MAXENT",
                type_: "UINT",
                required: false,
                values: "1..128",
                default: "128",
            },
        ],
    },
    CommandMetadata {
        name: "L400DSPSESSIONLOG",
        text: "Discover own durable interactive histories or read command observations; not process liveness or effect receipts",
        authority: "Current authenticated NSS UID/profile must match historical owner",
        parameters: &[
            CommandParameter {
                name: "SESSION",
                type_: "CHAR",
                required: false,
                values: "*CURRENT|*ALL own history inventory|exact authenticated session ID",
                default: "*CURRENT",
            },
            CommandParameter {
                name: "FROM",
                type_: "UINT",
                required: false,
                values: "positive event sequence; SESSION(*ALL): positive row ordinal in a fresh view",
                default: "1",
            },
            CommandParameter {
                name: "CLASS",
                type_: "CHAR",
                required: false,
                values: "*ALL|*INFO|*ERROR|*PENDING|*INTENT",
                default: "*ALL",
            },
        ],
    },
    CommandMetadata {
        name: "L400DSPWAIT",
        text: "Inspect revalidated batch wait state without inquiry payload or action",
        authority: "Job visibility + current JOBQ/SBSD *USE + own MSGQ send or other-job MSGQ read",
        parameters: &[CommandParameter {
            name: "JOB",
            type_: "UINT",
            required: true,
            values: "positive durable job number",
            default: "",
        }],
    },
    CommandMetadata {
        name: "L400DSPGRANT",
        text: "Inspect MSGQ stored grants and current bindings without mutation",
        authority: "MSGQ *ALL + library *USE",
        parameters: GRANT_INSPECTION_PARAMS,
    },
    CommandMetadata {
        name: "L400AUTPLAN",
        text: "Prepare or inspect immutable authority representation proposal; no activation",
        authority: "MSGQ *ALL + original plan author + library *USE",
        parameters: AUTH_PLAN_PARAMS,
    },
    CommandMetadata {
        name: "SNDPGMMSG",
        text: "Queue a message with explicit queue/key, or raise call-local MSGF *ESCAPE",
        authority: "Queue:*OBJOPR+*ADD; escape:CMD/MSGF/library *USE",
        parameters: INQUIRY_SEND_PARAMS,
    },
    CommandMetadata {
        name: "RCVMSG",
        text: "Receive a message; explicit keyed terminal consumption marks attended and preserves history",
        authority: "*OBJOPR+*READ + library *USE; RMV(*YES) also *USE+*DELETE",
        parameters: MESSAGE_RECEIVE_PARAMS,
    },
    CommandMetadata {
        name: "DSPMSG",
        text: "Display authorized messages without consumption",
        authority: "*OBJOPR+*READ",
        parameters: INQUIRY_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPMDE",
        text: "Read captured source and decision actors of one current message",
        authority: "CMD USE + current MSGQ Read and library USE; no new grant",
        parameters: &[
            CommandParameter {
                name: "MSGQ",
                type_: "QUAL",
                required: true,
                values: "current library/queue",
                default: "",
            },
            CommandParameter {
                name: "MSGKEY",
                type_: "DEC",
                required: true,
                values: "canonical positive durable number; live messages only",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "SNDRPY",
        text: "Reply to authenticated inquiry",
        authority: "*USE+*ADD",
        parameters: INQUIRY_REPLY_PARAMS,
    },
    CommandMetadata {
        name: "DLTMSGQ",
        text: "Delete a reviewed persistent MSGQ only without history or wait references",
        authority: "MSGQ *ALL + library *CHANGE",
        parameters: &[
            CommandParameter {
                name: "MSGQ",
                type_: "QUAL",
                required: true,
                values: "persistent message queue",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "exact reviewed queue ID",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*YES",
                default: "*NO",
            },
        ],
    },
    CommandMetadata {
        name: "CRTMSGQ",
        text: "Create a private persistent authenticated message queue",
        authority: "Persistent library *CHANGE",
        parameters: &[
            CommandParameter {
                name: "MSGQ",
                type_: "QUAL",
                required: true,
                values: "persistent LIB/MSGQ or current library",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "0..256 UTF-8 bytes",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400RTNMSG",
        text: "Review/apply attended history retention by count and optional ACK time",
        authority: "*ALL queue + *USE library",
        parameters: &[
            CommandParameter {
                name: "MSGQ",
                type_: "QUAL",
                required: true,
                values: "authorized message queue",
                default: "",
            },
            CommandParameter {
                name: "OP",
                type_: "CHAR",
                required: true,
                values: "*PLAN or *APPLY",
                default: "",
            },
            CommandParameter {
                name: "KEEP",
                type_: "UINT",
                required: true,
                values: "0..64 newest attended messages",
                default: "",
            },
            CommandParameter {
                name: "BEFORE",
                type_: "UINT",
                required: false,
                values: "exclusive UNIX milliseconds of ACK; unknown times protected",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "reviewed persistent queue ID",
                default: "",
            },
            CommandParameter {
                name: "PLAN",
                type_: "CHAR",
                required: false,
                values: "exact plan SHA256 required for apply",
                default: "",
            },
            CommandParameter {
                name: "KEY",
                type_: "CHAR",
                required: false,
                values: "idempotency key required for apply",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: false,
                values: "*YES required for apply",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400DLTMSG",
        text: "Administratively remove attended message/reply content; retain audit/dedup",
        authority: "*ALL",
        parameters: MESSAGE_ACK_PARAMS,
    },
    CommandMetadata {
        name: "L400ACKMSG",
        text: "Confirm receipt; mark attended and preserve message/reply history",
        authority: "*USE+*DELETE",
        parameters: MESSAGE_ACK_PARAMS,
    },
    CommandMetadata {
        name: "L400WAITMSG",
        text: "Wait for own durable inquiry result without queue read",
        authority: "*OBJOPR+*ADD + sender identity",
        parameters: INQUIRY_WAIT_PARAMS,
    },
    CommandMetadata {
        name: "CRTMSGF",
        text: "Create private static message catalog; bounded Linux/400 subset",
        authority: "library *CHANGE",
        parameters: MESSAGE_FILE_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "ADDMSGD",
        text: "Append immutable static message definition; no substitution",
        authority: "library *USE + MSGF *CHANGE",
        parameters: MESSAGE_FILE_ADD_PARAMS,
    },
    CommandMetadata {
        name: "DSPMSGD",
        text: "Display current authorized message definitions",
        authority: "library *USE + MSGF *USE",
        parameters: MESSAGE_FILE_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "CRTDTAARA",
        text: "Create authenticated character or logical data area",
        authority: "*CHANGE",
        parameters: DATA_AREA_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "CHGDTAARA",
        text: "Change authenticated data area range",
        authority: "*CHANGE",
        parameters: DATA_AREA_CHANGE_PARAMS,
    },
    CommandMetadata {
        name: "DSPDTAARA",
        text: "Display authenticated data area",
        authority: "*USE",
        parameters: DATA_AREA_READ_PARAMS,
    },
    CommandMetadata {
        name: "RTVDTAARA",
        text: "Retrieve authenticated data area range",
        authority: "*USE",
        parameters: DATA_AREA_READ_PARAMS,
    },
    CommandMetadata {
        name: "WRKSYSSTS",
        text: "Work with system status",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "WRKACTJOB",
        text: "Work with active jobs",
        authority: "*USE",
        parameters: JOB_FILTER_PARAMS,
    },
    CommandMetadata {
        name: "WRKUSRJOB",
        text: "Work with authorized durable user jobs; authenticated runtime required",
        authority: "own job or current JOBQ *ALL; selection grants no authority",
        parameters: USER_JOB_PARAMS,
    },
    CommandMetadata {
        name: "WRKJOB",
        text: "Work with job detail",
        authority: "*USE",
        parameters: JOB_ACTION_PARAMS,
    },
    CommandMetadata {
        name: "WRKJOBQ",
        text: "Work with job queues",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    pool_console::WRKPOOL,
    runtime_jobs::HLDJOBQ,
    runtime_jobs::RLSJOBQ,
    runtime_jobs::CHGJOBQ,
    runtime_jobs::CHGJOB,
    runtime_jobs::STRSBS,
    runtime_jobs::ENDSBS,
    runtime_jobs::CHGSBSD,
    runtime_jobs::RCVJOB,
    runtime_jobs::DSPJOBLOG,
    CommandMetadata {
        name: "HLDJOB",
        text: "Hold job",
        authority: "*CHANGE",
        parameters: JOB_ACTION_PARAMS,
    },
    CommandMetadata {
        name: "RLSJOB",
        text: "Release job",
        authority: "*CHANGE",
        parameters: JOB_ACTION_PARAMS,
    },
    CommandMetadata {
        name: "ENDJOB",
        text: "End job",
        authority: "*CHANGE",
        parameters: ENDJOB_PARAMS,
    },
    CommandMetadata {
        name: "WRKSYSVAL",
        text: "Work with system values",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "L400OPS",
        text: "Installed services, network and operator history",
        authority: "*USE status, scoped special authorities to inspect, QSECOFR *ALL to change",
        parameters: &[
            CommandParameter {
                name: "OP",
                type_: "CHAR",
                required: false,
                values: "STATUS EVENTS SUPPORT STARTSSH ENDSSH SETNET ACCEPTNET CANCELNET",
                default: "STATUS",
            },
            CommandParameter {
                name: "IFC",
                type_: "CHAR",
                required: false,
                values: "SETNET interface from L400OPS OP(STATUS)",
                default: "",
            },
            CommandParameter {
                name: "ADDRESS",
                type_: "CHAR",
                required: false,
                values: "SETNET static IPv4 with prefix length",
                default: "",
            },
            CommandParameter {
                name: "GATEWAY",
                type_: "CHAR",
                required: false,
                values: "SETNET gateway IPv4 or *NONE",
                default: "",
            },
            CommandParameter {
                name: "DNS",
                type_: "CHAR",
                required: false,
                values: "SETNET resolver IPv4 or *NONE",
                default: "",
            },
            CommandParameter {
                name: "REVISION",
                type_: "DEC",
                required: false,
                values: "Current network revision for SETNET, ACCEPTNET or CANCELNET",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: false,
                values: "*YES to confirm a change, leave blank to inspect",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "CHGSYSVAL",
        text: "Change a system value using the current WRKSYSVAL revision",
        authority: "interactive service owner and command *ALL",
        parameters: &[
            CommandParameter {
                name: "SYSVAL",
                type_: "CHAR",
                required: true,
                values: "QSYSNAME QDATEFMT QTIMZON QSTGLOWLMT",
                default: "",
            },
            CommandParameter {
                name: "VALUE",
                type_: "CHAR",
                required: true,
                values: "System name, ISO/DMY/MDY, UTC or +/-HHMM, or 1..50 percent",
                default: "",
            },
            CommandParameter {
                name: "REVISION",
                type_: "DEC",
                required: true,
                values: "Current nonnegative WRKSYSVAL revision",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "DSPLOG",
        text: "Display log",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "DSPCMD",
        text: "Display command metadata",
        authority: "*USE",
        parameters: CMD_PARAMS,
    },
    CommandMetadata {
        name: "WRKCMD",
        text: "Work with command objects",
        authority: "*USE",
        parameters: WRKCMD_PARAMS,
    },
    CommandMetadata {
        name: "CRTCMD",
        text: "Create command object",
        authority: "*ALL",
        parameters: &[
            CommandParameter {
                name: "CMD",
                type_: "NAME",
                required: true,
                values: "LIB/CMD or CMD",
                default: "",
            },
            CommandParameter {
                name: "LIB",
                type_: "NAME",
                required: false,
                values: "library name",
                default: "QSYS",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "description",
                default: "User command",
            },
        ],
    },
    CommandMetadata {
        name: "WRKSAVF",
        text: "List private save files for verification or recovery",
        authority: "interactive service owner with *ALL",
        parameters: &[
            CommandParameter {
                name: "SAVF",
                type_: "NAME",
                required: false,
                values: "*ALL or a local save name",
                default: "*ALL",
            },
            CommandParameter {
                name: "AFTER",
                type_: "NAME",
                required: false,
                values: "start after this name when SAVF is *ALL",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "SAVOBJ",
        text: "Save a data area, data queue or physical file with its authorities",
        authority: "interactive service owner with *ALL",
        parameters: &[SAVE_TARGET, SAVE_KIND, SAVE_NAME],
    },
    CommandMetadata {
        name: "DSPSAVF",
        text: "Verify a local save against the original SHA256 receipt",
        authority: "interactive service owner with *ALL or *SAVSYS for strict checks",
        parameters: &[SAVE_NAME, SAVE_HASH, SAVE_IDENTITY, SAVE_MAPPING],
    },
    CommandMetadata {
        name: "RSTOBJ",
        text: "Restore one absent area, queue or physical file into its original library",
        authority: "interactive service owner with *ALL",
        parameters: &[
            SAVE_TARGET,
            SAVE_KIND,
            SAVE_NAME,
            SAVE_HASH,
            SAVE_IDENTITY,
            SAVE_MAPPING,
            SAVE_CONFIRM,
        ],
    },
    CommandMetadata {
        name: "SAVLIB",
        text: "Save an application or data library including programs and sources",
        authority: "interactive service owner with *ALL",
        parameters: &[SAVE_LIBRARY, SAVE_NAME],
    },
    CommandMetadata {
        name: "RSTLIB",
        text: "Restore all supported members into the original empty library",
        authority: "interactive service owner with *ALL",
        parameters: &[
            SAVE_LIBRARY,
            SAVE_NAME,
            SAVE_HASH,
            SAVE_IDENTITY,
            SAVE_MAPPING,
            SAVE_CONFIRM,
        ],
    },
    CommandMetadata {
        name: "DSPUSRPRF",
        text: "Display profile, special authorities, revision and last decision",
        authority: "interactive QSECOFR or *SECADM for a named non-admin profile",
        parameters: &[PROFILE_TARGET],
    },
    CommandMetadata {
        name: "CRTUSRPRF",
        text: "Create local operator using WRKUSRPRF F6",
        authority: "installed interactive QSECOFR and command *ALL",
        parameters: &[PROFILE_TARGET, USER_PROFILE_PARAMS[2], PROFILE_CONFIRM],
    },
    CommandMetadata {
        name: "CHGUSRPRF",
        text: "Change initial menu, status, special authorities or password (F7)",
        authority: "interactive *CURRENT for INLMNU or administrator and command *ALL",
        parameters: &[
            CommandParameter {
                values: "installed operator or *CURRENT for INLMNU",
                ..PROFILE_TARGET
            },
            PROFILE_UID,
            CommandParameter {
                name: "STATUS",
                type_: "CHAR",
                required: false,
                values: "*DISABLED|*ENABLED",
                default: "",
            },
            CommandParameter {
                name: "ACTION",
                type_: "CHAR",
                required: false,
                values: "*PASSWORD (F7 only, instead of STATUS)",
                default: "",
            },
            CommandParameter {
                name: "SPCAUT",
                type_: "CHAR",
                required: false,
                values: "*NONE or space-separated *AUDIT *JOBCTL *SPLCTL *SECADM *SERVICE *IOSYSCFG *SAVSYS",
                default: "",
            },
            CommandParameter {
                name: "REVISION",
                type_: "DEC",
                required: false,
                values: "current DSPUSRPRF revision for SPCAUT only",
                default: "",
            },
            CommandParameter {
                name: "INLMNU",
                type_: "QUAL",
                required: false,
                values: "MAIN, built-in or library/menu as a separate operation",
                default: "",
            },
            PROFILE_CONFIRM,
        ],
    },
    CommandMetadata {
        name: "DLTUSRPRF",
        text: "Retire disabled operator permanently and reserve its UID",
        authority: "installed interactive QSECOFR and command *ALL",
        parameters: &[PROFILE_TARGET, PROFILE_UID, PROFILE_CONFIRM],
    },
    CommandMetadata {
        name: "WRKUSRPRF",
        text: "Work with installed terminal profiles",
        authority: "installed interactive QSECOFR and command *ALL",
        parameters: USER_PROFILE_PARAMS,
    },
    CommandMetadata {
        name: "L400CRTWTR",
        text: "Configure writer in explicit synthetic fixture",
        authority: "*ALL",
        parameters: WRITER_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400RUNWTR",
        text: "Perform one synthetic dispatch with revalidation before effect",
        authority: "*ALL",
        parameters: WRITER_PARAMS,
    },
    CommandMetadata {
        name: "L400STARTWTR",
        text: "Start session-owned continuous synthetic writer; no restart adoption",
        authority: "*ALL",
        parameters: WRITER_PARAMS,
    },
    CommandMetadata {
        name: "L400ENDWTR",
        text: "Request controlled stop of authenticated synthetic worker",
        authority: "*ALL",
        parameters: WRITER_PARAMS,
    },
    CommandMetadata {
        name: "WRKWTR",
        text: "Work with authenticated synthetic writers",
        authority: "*ALL",
        parameters: WRITER_QUERY_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPWTR",
        text: "Inspect authorized durable writer metadata",
        authority: "*ALL",
        parameters: WRITER_QUERY_PARAMS,
    },
    CommandMetadata {
        name: "L400RECONWTR",
        text: "Reconcile interrupted synthetic effect explicitly; no replay",
        authority: "*ALL",
        parameters: WRITER_RECON_PARAMS,
    },
    CommandMetadata {
        name: "CRTPRTF",
        text: "Create canonical PRTF from an authorized source member; no replacement",
        authority: "CMD USE + library CHANGE + source USE",
        parameters: &[
            CommandParameter {
                name: "FILE",
                type_: "QUAL",
                required: true,
                values: "explicit new LIB/FILE",
                default: "",
            },
            CommandParameter {
                name: "SRCFILE",
                type_: "QUAL",
                required: true,
                values: "authorized catalog SRC file",
                default: "",
            },
            CommandParameter {
                name: "SRCMBR",
                type_: "NAME",
                required: true,
                values: "bounded UTF-8 DDS member; supported subset",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "up to 256 bytes without controls",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "CRTDSPF",
        text: "Create canonical DSPF from an authorized source member; no replacement",
        authority: "CMD USE + library CHANGE + source USE",
        parameters: &[
            CommandParameter {
                name: "FILE",
                type_: "QUAL",
                required: true,
                values: "explicit new LIB/FILE",
                default: "",
            },
            CommandParameter {
                name: "SRCFILE",
                type_: "QUAL",
                required: true,
                values: "authorized catalog SRC file",
                default: "",
            },
            CommandParameter {
                name: "SRCMBR",
                type_: "NAME",
                required: true,
                values: "bounded UTF-8 DDS member; supported subset",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: false,
                values: "up to 256 bytes without controls",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400DSPDSP",
        text: "Read an authorized canonical catalog DSPF",
        authority: "CMD USE + library/object USE",
        parameters: &[CommandParameter {
            name: "DSPF",
            type_: "QUAL",
            required: true,
            values: "catalog *FILE with L400FMTFILE1 DSPF payload",
            default: "",
        }],
    },
    CommandMetadata {
        name: "L400DSPPRT",
        text: "Read an authorized canonical catalog PRTF",
        authority: "CMD USE + library/object USE",
        parameters: &[CommandParameter {
            name: "PRTF",
            type_: "QUAL",
            required: true,
            values: "catalog *FILE with L400FMTFILE1 PRTF payload",
            default: "",
        }],
    },
    CommandMetadata {
        name: "L400PRTF",
        text: "Admit rendered report with current PRTF identity/content and OUTQ authority",
        authority: "CMD USE + library/PRTF USE + existing OUTQ CHANGE",
        parameters: &[
            CommandParameter {
                name: "PRTF",
                type_: "QUAL",
                required: true,
                values: "reviewed catalog PRTF",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "captured PRTF identity",
                default: "",
            },
            CommandParameter {
                name: "DIGEST",
                type_: "CHAR",
                required: true,
                values: "captured canonical PRTF SHA256",
                default: "",
            },
            CommandParameter {
                name: "OUTQ",
                type_: "QUAL",
                required: true,
                values: "current authorized OUTQ",
                default: "",
            },
            CommandParameter {
                name: "KEY",
                type_: "CHAR",
                required: true,
                values: "stable caller key",
                default: "",
            },
            CommandParameter {
                name: "NAME",
                type_: "NAME",
                required: true,
                values: "spool label",
                default: "",
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: true,
                values: "rendered report1..65536bytes; not server-side DDS execution",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400SPOOL",
        text: "Admit authenticated inline spool; no print/export",
        authority: "*CHANGE",
        parameters: SERVICE_SPOOL_PARAMS,
    },
    CommandMetadata {
        name: "DSPOUTQ",
        text: "Authenticated spool/queue subset; no writer activation",
        authority: "*USE",
        parameters: SERVICE_OUTQ_PARAMS,
    },
    CommandMetadata {
        name: "HLDOUTQ",
        text: "Authenticated spool/queue subset; no writer activation",
        authority: "OUTQ *ALL or *SPLCTL with OUTQ *CHANGE",
        parameters: SERVICE_OUTQ_PARAMS,
    },
    CommandMetadata {
        name: "RLSOUTQ",
        text: "Authenticated spool/queue subset; no writer activation",
        authority: "OUTQ *ALL or *SPLCTL with OUTQ *CHANGE",
        parameters: SERVICE_OUTQ_PARAMS,
    },
    CommandMetadata {
        name: "HLDSPOOL",
        text: "Authenticated spool/queue subset; no writer activation",
        authority: "*CHANGE",
        parameters: SPLF_PARAMS,
    },
    CommandMetadata {
        name: "RLSSPOOL",
        text: "Authenticated spool/queue subset; no writer activation",
        authority: "*CHANGE",
        parameters: SPLF_PARAMS,
    },
    CommandMetadata {
        name: "WRKSPLF",
        text: "List authorized durable spool; local backend remains separate",
        authority: "*USE",
        parameters: SERVICE_SPLF_LIST_PARAMS,
    },
    CommandMetadata {
        name: "WRKOUTQ",
        text: "Work with authorized output queues and visible file counts",
        authority: "*USE",
        parameters: SERVICE_WORK_OUTQ_PARAMS,
    },
    CommandMetadata {
        name: "CRTOUTQ",
        text: "Create private local output queue",
        authority: "*CHANGE",
        parameters: OUTQ_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400RNMOUTQ",
        text: "Rename reviewed empty synthetic OUTQ within its library; preserve ownership and durable references",
        authority: "OUTQ *ALL + library *CHANGE, current peer/NSS and synthetic fixture",
        parameters: OUTQ_RENAME_PARAMS,
    },
    CommandMetadata {
        name: "CHGOBJOWN",
        text: "Transfer synthetic OUTQ ownership directly, IBM CUROWNAUT semantics; immutable writer actors",
        authority: "object *OBJEXIST, new profile *ADD, old profile *DLT; legacy conservative aggregates",
        parameters: OWNER_PARAMS,
    },
    CommandMetadata {
        name: "DLTOUTQ",
        text: "Delete reviewed unregistered synthetic output queue",
        authority: "*ALL",
        parameters: OUTQ_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "DSPSPLF",
        text: "Display spool file",
        authority: "*USE",
        parameters: &[
            SPLF_PARAMS[0],
            SPLF_PARAMS[1],
            CommandParameter {
                name: "OUTQID",
                type_: "CHAR",
                required: false,
                values: "with KEY, verify original and current queue identity",
                default: "",
            },
            CommandParameter {
                name: "KEY",
                type_: "CHAR",
                required: false,
                values: "with OUTQID, verify this user's original admission",
                default: "",
            },
            CommandParameter {
                name: "DETAIL",
                type_: "CHAR",
                required: false,
                values: "*RETENTION (authenticated service only, exclusive with KEY and OUTQID)",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "CPYSPLF",
        text: "Copy one authenticated spooled file to a keyed physical file",
        authority: "*CHANGE",
        parameters: &[
            CommandParameter {
                name: "SPLF",
                type_: "CHAR",
                required: true,
                values: "positive durable number of a readable spooled file",
                default: "",
            },
            CommandParameter {
                name: "TOFILE",
                type_: "QUAL",
                required: true,
                values: "LIB/PF with CHAR fields SPLF(20) unique key, SHA256(64), PAYLOAD(65536)",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "CHGSPLFA",
        text: "Change spool file attributes",
        authority: "*CHANGE",
        parameters: SPLF_CHANGE_PARAMS,
    },
    CommandMetadata {
        name: "DLTSPLF",
        text: "Delete spool file",
        authority: "*CHANGE",
        parameters: SPLF_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "PWRDWNSYS",
        text: "Power down system",
        authority: "*ALL",
        parameters: POWER_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPDEF",
        text: "Inspect immutable definition identity",
        authority: "*USE",
        parameters: &[
            CommandParameter {
                name: "OBJ",
                type_: "QUALIFIED",
                required: true,
                values: "LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "OBJTYPE",
                type_: "CHAR",
                required: true,
                values: "*CLS|*JOBD",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400DLTCLS",
        text: "Delete exactly reviewed unused definition preserving history",
        authority: "*ALL object + *CHANGE library",
        parameters: &[
            CommandParameter {
                name: "CLS",
                type_: "QUALIFIED",
                required: true,
                values: "LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "reviewed persistent ID",
                default: "",
            },
            CommandParameter {
                name: "DIGEST",
                type_: "CHAR",
                required: true,
                values: "reviewed payload digest",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*NO|*YES",
                default: "*NO",
            },
        ],
    },
    CommandMetadata {
        name: "L400DLTJOBD",
        text: "Delete exactly reviewed unused definition preserving history",
        authority: "*ALL object + *CHANGE library",
        parameters: &[
            CommandParameter {
                name: "JOBD",
                type_: "QUALIFIED",
                required: true,
                values: "LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "reviewed persistent ID",
                default: "",
            },
            CommandParameter {
                name: "DIGEST",
                type_: "CHAR",
                required: true,
                values: "reviewed payload digest",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*NO|*YES",
                default: "*NO",
            },
        ],
    },
    CommandMetadata {
        name: "L400DSPLEG",
        text: "Review an original-owner legacy job without identity adoption",
        authority: "Original job UID/profile + current QSYS *ALL",
        parameters: &[CommandParameter {
            name: "JOB",
            type_: "UINT",
            required: true,
            values: "positive durable job number",
            default: "",
        }],
    },
    CommandMetadata {
        name: "L400RCVLEG",
        text: "Acknowledge exactly reviewed legacy uncertainty without replay",
        authority: "Original job UID/profile + current QSYS *ALL",
        parameters: LEGACY_RECOVERY_PARAMS,
    },
    CommandMetadata {
        name: "WRKSBS",
        text: "Display authorized pinned subsystem registry",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "DSPSBS",
        text: "Display reviewed subsystem and authorized queue associations",
        authority: "*USE",
        parameters: BATCH_SBS_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "L400WRKSBS",
        text: "Display authorized pinned subsystem registry",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPSBS",
        text: "Display reviewed subsystem and authorized queue associations",
        authority: "*USE",
        parameters: BATCH_SBS_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "L400CRTSBSD",
        text: "Create unregistered QSYS subsystem object",
        authority: "*CHANGE",
        parameters: BATCH_SBS_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400CRTJOBQ",
        text: "Create unregistered QSYS job queue object",
        authority: "*CHANGE",
        parameters: BATCH_QUEUE_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400ADDSBSD",
        text: "Register reviewed subsystem stopped",
        authority: "*ALL",
        parameters: BATCH_SBS_ADD_PARAMS,
    },
    CommandMetadata {
        name: "L400ADDJOBQE",
        text: "Register reviewed job queue held with pinned subsystem",
        authority: "*ALL",
        parameters: BATCH_QUEUE_ADD_PARAMS,
    },
    CommandMetadata {
        name: "L400RMVSBSD",
        text: "Detach stopped subsystem with no durable references",
        authority: "*ALL",
        parameters: BATCH_SBS_REMOVE_PARAMS,
    },
    CommandMetadata {
        name: "L400RMVJOBQE",
        text: "Detach held queue with no job history",
        authority: "*ALL",
        parameters: BATCH_QUEUE_REMOVE_PARAMS,
    },
    CommandMetadata {
        name: "L400DLTSBSD",
        text: "Delete reviewed detached subsystem object",
        authority: "*ALL",
        parameters: BATCH_SBS_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "L400DLTJOBQ",
        text: "Delete reviewed detached job queue object",
        authority: "*ALL",
        parameters: BATCH_QUEUE_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPCUR",
        text: "Review durable civil cursor and original authority",
        authority: "Current original queue and subsystem *ALL",
        parameters: CURSOR_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "L400CTLCUR",
        text: "Control exactly reviewed durable cursor generation",
        authority: "Current original queue and subsystem *ALL",
        parameters: CURSOR_CONTROL_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPSER",
        text: "Review entire durable series",
        authority: "Current queue and subsystem *ALL",
        parameters: SERIES_DISPLAY_PARAMS,
    },
    CommandMetadata {
        name: "L400CTLSER",
        text: "Control exactly reviewed pending series members",
        authority: "Current queue and subsystem *ALL",
        parameters: SERIES_CONTROL_PARAMS,
    },
    CommandMetadata {
        name: "L400CHGBUD",
        text: "Set reviewed declared class AS admission budget",
        authority: "*ALL",
        parameters: BUDGET_CHANGE_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPBUD",
        text: "Inspect operator-only declared resource reservations",
        authority: "*ALL",
        parameters: BUDGET_REFERENCE_PARAMS,
    },
    CommandMetadata {
        name: "L400CRTRTG",
        text: "Create reviewed immutable Linux/400 routing rule",
        authority: "*ALL",
        parameters: ROUTING_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPRTG",
        text: "Review authorized routing rule and exact dependencies",
        authority: "*USE",
        parameters: ROUTING_REFERENCE_PARAMS,
    },
    CommandMetadata {
        name: "L400DLTRTG",
        text: "Delete reviewed unused routing rule",
        authority: "*ALL",
        parameters: ROUTING_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "L400REVCLS",
        text: "Create a reviewed immutable definition revision with lineage",
        authority: "*USE source/dependencies + *CHANGE destination library",
        parameters: &[
            CommandParameter {
                name: "FROMCLS",
                type_: "QUALIFIED",
                required: true,
                values: "reviewed source LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "CLS",
                type_: "QUALIFIED",
                required: true,
                values: "distinct unused destination LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "reviewed source persistent ID",
                default: "",
            },
            CommandParameter {
                name: "DIGEST",
                type_: "CHAR",
                required: true,
                values: "reviewed source payload hash",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*NO|*YES",
                default: "*NO",
            },
            CommandParameter {
                name: "CPUSEC",
                type_: "UINT",
                required: false,
                values: "1..20, inherit if omitted",
                default: "",
            },
            CommandParameter {
                name: "MEMMB",
                type_: "UINT",
                required: false,
                values: "64..2048, inherit if omitted",
                default: "",
            },
            CommandParameter {
                name: "TIMEOUT",
                type_: "UINT",
                required: false,
                values: "1..120 Linux seconds, inherit if omitted",
                default: "",
            },
            CommandParameter {
                name: "RUNPTY",
                type_: "CHAR",
                required: false,
                values: "1..99 or *INHERIT; omitted keeps source class setting",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400REVJOBD",
        text: "Create a reviewed immutable definition revision with lineage",
        authority: "*USE source/dependencies + *CHANGE destination library",
        parameters: &[
            CommandParameter {
                name: "FROMJOBD",
                type_: "QUALIFIED",
                required: true,
                values: "reviewed source LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "JOBD",
                type_: "QUALIFIED",
                required: true,
                values: "distinct unused destination LIB/OBJECT",
                default: "",
            },
            CommandParameter {
                name: "OBJID",
                type_: "CHAR",
                required: true,
                values: "reviewed source persistent ID",
                default: "",
            },
            CommandParameter {
                name: "DIGEST",
                type_: "CHAR",
                required: true,
                values: "reviewed source payload hash",
                default: "",
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*NO|*YES",
                default: "*NO",
            },
            CommandParameter {
                name: "CLS",
                type_: "QUALIFIED",
                required: false,
                values: "explicit replacement class",
                default: "",
            },
            CommandParameter {
                name: "CLSID",
                type_: "CHAR",
                required: false,
                values: "required with CLS",
                default: "",
            },
            CommandParameter {
                name: "CLSDIGEST",
                type_: "CHAR",
                required: false,
                values: "required with CLS",
                default: "",
            },
            CommandParameter {
                name: "JOBQ",
                type_: "CHAR",
                required: false,
                values: "explicit LIB/QUEUE or legacy QSYS name; reviewed QUEUEID required",
                default: "",
            },
            CommandParameter {
                name: "QUEUEID",
                type_: "CHAR",
                required: false,
                values: "required with JOBQ",
                default: "",
            },
            CommandParameter {
                name: "JOBPTY",
                type_: "UINT",
                required: false,
                values: "1..99, inherit if omitted",
                default: "",
            },
            CommandParameter {
                name: "CURLIB",
                type_: "NAME",
                required: false,
                values: "persistent current library",
                default: "",
            },
            CommandParameter {
                name: "INLLIBL",
                type_: "LIST",
                required: false,
                values: "unique persistent initial library list",
                default: "",
            },
            CommandParameter {
                name: "AGESTEP",
                type_: "CHAR",
                required: false,
                values: "eligible dispatches per priority point: 1..1000 or *NONE; omitted keeps source",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "L400CRTCLS",
        text: "Create bounded Linux execution class",
        authority: "*CHANGE",
        parameters: CLASS_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPCLS",
        text: "Display authorized immutable execution class",
        authority: "*USE",
        parameters: CLASS_REFERENCE_PARAMS,
    },
    CommandMetadata {
        name: "L400CRTJOBD",
        text: "Create immutable authenticated batch defaults",
        authority: "*CHANGE",
        parameters: JOBD_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "L400DSPJOBD",
        text: "Display authorized immutable job description",
        authority: "*USE",
        parameters: JOBD_REFERENCE_PARAMS,
    },
    CommandMetadata {
        name: "SBMJOB",
        text: "Submit job",
        authority: "*CHANGE",
        parameters: SUBMIT_JOB_PARAMS,
    },
    CommandMetadata {
        name: "WRKOBJ",
        text: "Work with objects",
        authority: "*USE",
        parameters: OBJ_PARAMS,
    },
    CommandMetadata {
        name: "DSPOBJD",
        text: "Display object description",
        authority: "*USE",
        parameters: OBJ_REQUIRED_PARAMS,
    },
    CommandMetadata {
        name: "DSPOBJAUT",
        text: "Display object authority",
        authority: "*USE",
        parameters: OBJ_AUTH_PARAMS,
    },
    CommandMetadata {
        name: "CRTAUTL",
        text: "Create authorization list",
        authority: "QSYS *ALL",
        parameters: &[AUTH_LIST_NAME, AUTH_LIST_DOMAIN],
    },
    CommandMetadata {
        name: "DSPAUTL",
        text: "Display list entries and secured objects",
        authority: "*USE",
        parameters: &[AUTH_LIST_NAME, AUTH_LIST_DOMAIN],
    },
    CommandMetadata {
        name: "ADDAUTLE",
        text: "Add user to authorization list",
        authority: "*ALL",
        parameters: AUTH_LIST_ENTRY,
    },
    CommandMetadata {
        name: "CHGAUTLE",
        text: "Change authorization list entry",
        authority: "*ALL",
        parameters: AUTH_LIST_ENTRY,
    },
    CommandMetadata {
        name: "RMVAUTLE",
        text: "Remove authorization list entry",
        authority: "*ALL",
        parameters: &[
            AUTH_LIST_NAME,
            AUTH_LIST_DOMAIN,
            AUTH_LIST_USER,
            AUTH_LIST_REV,
        ],
    },
    CommandMetadata {
        name: "DLTAUTL",
        text: "Delete unattached authorization list",
        authority: "QSYS and list *ALL",
        parameters: &[
            AUTH_LIST_NAME,
            AUTH_LIST_DOMAIN,
            CommandParameter {
                required: true,
                ..AUTH_LIST_REV
            },
            CommandParameter {
                name: "CONFIRM",
                type_: "CHAR",
                required: true,
                values: "*YES,*NO",
                default: "*NO",
            },
        ],
    },
    CommandMetadata {
        name: "GRTOBJAUT",
        text: "Grant object authority",
        authority: "*ALL",
        parameters: GRANT_AUTH_PARAMS,
    },
    CommandMetadata {
        name: "RVKOBJAUT",
        text: "Revoke object authority",
        authority: "*ALL",
        parameters: REVOKE_AUTH_PARAMS,
    },
    CommandMetadata {
        name: "CHKOBJAUT",
        text: "Check object authority",
        authority: "*USE",
        parameters: CHECK_AUTH_PARAMS,
    },
    CommandMetadata {
        name: "CHKOBJINT",
        text: "Check object integrity",
        authority: "*USE",
        parameters: OBJ_INTEGRITY_PARAMS,
    },
    CommandMetadata {
        name: "DSPPGM",
        text: "Display captured program build records; no live dependency resolution",
        authority: "current program *ALL and library *USE",
        parameters: &[
            CommandParameter {
                name: "PGM",
                type_: "QUAL",
                required: true,
                values: "explicit LIB/PGM constructor-backed program",
                default: "",
            },
            CommandParameter {
                name: "DETAIL",
                type_: "CHAR",
                required: false,
                values: "*BINDING; captured static records, not current dependencies",
                default: "*BINDING",
            },
        ],
    },
    CommandMetadata {
        name: "DSPPOLICY",
        text: "Display configured runtime and CALL child policy",
        authority: "current QSYS/DSPPOLICY *USE",
        parameters: POLICY_PARAMS,
    },
    CommandMetadata {
        name: "DSPAUD",
        text: "Display completed catalog changes through authenticated runtime",
        authority: "own actor UID, QSYS *ALL or *AUDIT for USER(*ALL)",
        parameters: AUDIT_PARAMS,
    },
    CommandMetadata {
        name: "CRTLIB",
        text: "Create library",
        authority: "*CHANGE",
        parameters: LIB_PARAMS,
    },
    CommandMetadata {
        name: "WRKLIB",
        text: "Work with libraries",
        authority: "*USE",
        parameters: LIB_FILTER_PARAMS,
    },
    CommandMetadata {
        name: "DSPLIB",
        text: "Display library",
        authority: "*USE",
        parameters: LIB_FILTER_PARAMS,
    },
    CommandMetadata {
        name: "DLTLIB",
        text: "Delete library",
        authority: "*ALL",
        parameters: LIB_PARAMS,
    },
    CommandMetadata {
        name: "ADDLIBLE",
        text: "Add library list entry",
        authority: "*USE",
        parameters: LIB_PARAMS,
    },
    CommandMetadata {
        name: "RMVLIBLE",
        text: "Remove library list entry",
        authority: "*USE",
        parameters: LIB_PARAMS,
    },
    CommandMetadata {
        name: "CHGLIBL",
        text: "Change library list",
        authority: "*USE",
        parameters: LIBLIST_PARAMS,
    },
    CommandMetadata {
        name: "DSPLIBL",
        text: "Display library list",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "CHGCURLIB",
        text: "Change current library",
        authority: "*USE",
        parameters: LIB_PARAMS,
    },
    CommandMetadata {
        name: "RNMOBJ",
        text: "Rename object",
        authority: "*ALL",
        parameters: RENAME_OBJ_PARAMS,
    },
    CommandMetadata {
        name: "DLTOBJ",
        text: "Delete object",
        authority: "*ALL",
        parameters: OBJ_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "CPYOBJ",
        text: "Copy object",
        authority: "*CHANGE",
        parameters: COPY_OBJ_PARAMS,
    },
    CommandMetadata {
        name: "CHGOBJD",
        text: "Change object description",
        authority: "*ALL",
        parameters: CHANGE_OBJ_PARAMS,
    },
    CommandMetadata {
        name: "CRTPGM",
        text: "Create C program from source and optional static C/CL modules (Linux/400)",
        authority: "*CHANGE",
        parameters: &CPGM_PARAMS,
    },
    CommandMetadata {
        name: "CRTCMOD",
        text: "Create non-executable native C module from source (Linux/400)",
        authority: "*CHANGE",
        parameters: &CMOD_PARAMS,
    },
    CommandMetadata {
        name: "CRTCLMOD",
        text: "Create non-executable CL text-v1 module from authorized source",
        authority: "*CHANGE",
        parameters: CLMOD_PARAMS,
    },
    CommandMetadata {
        name: "CRTCLPGM",
        text: "Create CL program",
        authority: "*CHANGE",
        parameters: CLPGM_PARAMS,
    },
    CommandMetadata {
        name: "CRTRPGPGM",
        text: "Create native RPG program from authorized source (free/column subset)",
        authority: "*CHANGE",
        parameters: RPGPGM_PARAMS,
    },
    CommandMetadata {
        name: "CRTCBLPGM",
        text: "Create COBOL program from source and explicit static native modules",
        authority: "*CHANGE",
        parameters: &CBLPGM_PARAMS,
    },
    CommandMetadata {
        name: "CRTCBLMOD",
        text: "Create non-executable native COBOL module from authorized sources",
        authority: "*CHANGE",
        parameters: &CBLMOD_PARAMS,
    },
    CommandMetadata {
        name: "CALL",
        text: "Call program",
        authority: "*USE",
        parameters: CALL_PARAMS,
    },
    CommandMetadata {
        name: "CRTMNU",
        text: "Create a private navigation menu",
        authority: "*CHANGE",
        parameters: &[
            CommandParameter {
                values: "library/menu",
                default: "",
                ..MENU_PARAMS[0]
            },
            CommandParameter {
                name: "TEXT",
                type_: "CHAR",
                required: true,
                values: "title up to 40 characters",
                default: "",
            },
            CommandParameter {
                name: "OPTIONS",
                type_: "CHAR",
                required: true,
                values: "JSON array of 1 to 11 number, label and command entries",
                default: "",
            },
        ],
    },
    CommandMetadata {
        name: "DSPMNU",
        text: "Display a menu definition",
        authority: "*USE",
        parameters: MENU_PARAMS,
    },
    CommandMetadata {
        name: "GO",
        text: "Show menu",
        authority: "*USE",
        parameters: MENU_PARAMS,
    },
    CommandMetadata {
        name: "SIGNOFF",
        text: "Sign off",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "STRPDM",
        text: "Start PDM",
        authority: "*USE",
        parameters: NO_PARAMS,
    },
    CommandMetadata {
        name: "STRSEU",
        text: "Start SEU",
        authority: "*USE",
        parameters: SEU_PARAMS,
    },
    CommandMetadata {
        name: "STRCMTCTL",
        text: "Start commitment control for the current database job",
        authority: "*USE",
        parameters: &[],
    },
    CommandMetadata {
        name: "COMMIT",
        text: "Commit pending record and SQL changes in this job",
        authority: "*USE",
        parameters: &[],
    },
    CommandMetadata {
        name: "ROLLBACK",
        text: "Roll back pending record and SQL changes in this job",
        authority: "*USE",
        parameters: &[],
    },
    CommandMetadata {
        name: "RUNSQL",
        text: "Run one SQL statement in the current database job",
        authority: "*USE",
        parameters: &[CommandParameter {
            name: "SQL",
            type_: "CHAR",
            required: true,
            values: "Quoted SQL statement",
            default: "",
        }],
    },
    CommandMetadata {
        name: "STRSQL",
        text: "Start SQL",
        authority: "*USE",
        parameters: SQL_PARAMS,
    },
    CommandMetadata {
        name: "DSPPFM",
        text: "Display physical file member",
        authority: "*USE",
        parameters: FILE_PARAMS,
    },
    CommandMetadata {
        name: "OVRDBF",
        text: "Override with database file",
        authority: "*USE",
        parameters: OVRDBF_PARAMS,
    },
    CommandMetadata {
        name: "DLTOVR",
        text: "Delete file overrides",
        authority: "*USE",
        parameters: DLTOVR_PARAMS,
    },
    CommandMetadata {
        name: "DSPOVR",
        text: "Display file overrides",
        authority: "*USE",
        parameters: DSPOVR_PARAMS,
    },
    CommandMetadata {
        name: "DSPFD",
        text: "Display file description",
        authority: "*USE",
        parameters: DSPFD_PARAMS,
    },
    CommandMetadata {
        name: "DSPDBR",
        text: "Display database relations",
        authority: "*USE",
        parameters: DSPDBR_PARAMS,
    },
    CommandMetadata {
        name: "DSPFFD",
        text: "Display file field description",
        authority: "*USE",
        parameters: &[FILE_PARAMS[0]],
    },
    CommandMetadata {
        name: "WRKMBRPDM",
        text: "Work with members using PDM",
        authority: "*USE",
        parameters: FILE_PARAMS,
    },
    CommandMetadata {
        name: "RMVM",
        text: "Remove source member",
        authority: "*ALL",
        parameters: &[
            MEMBER_DELETE_PARAMS[0],
            MEMBER_DELETE_PARAMS[1],
            MEMBER_DELETE_PARAMS[3],
        ],
    },
    CommandMetadata {
        name: "CHGPFM",
        text: "Change source member",
        authority: "*CHANGE",
        parameters: MEMBER_CHANGE_PARAMS,
    },
    CommandMetadata {
        name: "CPYSRCF",
        text: "Copy source file member",
        authority: "*CHANGE",
        parameters: SOURCE_COPY_PARAMS,
    },
    CommandMetadata {
        name: "DLTMBR",
        text: "Delete physical file member",
        authority: "*ALL",
        parameters: MEMBER_DELETE_PARAMS,
    },
    CommandMetadata {
        name: "CPYMBR",
        text: "Copy physical file member",
        authority: "*CHANGE",
        parameters: MEMBER_COPY_PARAMS,
    },
    CommandMetadata {
        name: "CHGMBRD",
        text: "Change member description",
        authority: "*CHANGE",
        parameters: MEMBER_CHANGE_PARAMS,
    },
    CommandMetadata {
        name: "CRTSRCPF",
        text: "Create source physical file",
        authority: "*CHANGE",
        parameters: SOURCE_FILE_PARAMS,
    },
    CommandMetadata {
        name: "CRTPF",
        text: "Create physical file",
        authority: "*CHANGE",
        parameters: FILE_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "CRTLF",
        text: "Create logical file",
        authority: "*CHANGE",
        parameters: LF_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "CLRPFM",
        text: "Clear physical file member",
        authority: "*ALL",
        parameters: FILE_CONFIRM_PARAMS,
    },
    CommandMetadata {
        name: "ADDPFM",
        text: "Add physical file member",
        authority: "*CHANGE",
        parameters: SOURCE_MEMBER_PARAMS,
    },
    CommandMetadata {
        name: "WRTPFM",
        text: "Write physical file member record",
        authority: "*CHANGE",
        parameters: WRITE_FILE_PARAMS,
    },
    CommandMetadata {
        name: "CRTDTAQ",
        text: "Create data queue",
        authority: "*CHANGE",
        parameters: DTAQ_CREATE_PARAMS,
    },
    CommandMetadata {
        name: "SNDDTAQ",
        text: "Send data queue message",
        authority: "*CHANGE",
        parameters: DTAQ_SEND_PARAMS,
    },
    CommandMetadata {
        name: "RCVDTAQ",
        text: "Receive data queue message",
        authority: "*CHANGE",
        parameters: DTAQ_RECEIVE_PARAMS,
    },
    CommandMetadata {
        name: "DSPDTAQ",
        text: "Display data queue",
        authority: "*USE",
        parameters: DTAQ_DISPLAY_PARAMS,
    },
];

pub fn command_metadata(name: &str) -> Option<&'static CommandMetadata> {
    let name = name.trim().to_uppercase();
    COMMAND_METADATA
        .iter()
        .find(|metadata| metadata.name == name.as_str())
}

pub fn format_command_params(metadata: &CommandMetadata) -> String {
    metadata
        .parameters
        .iter()
        .map(|param| {
            format!(
                "{}:{}:{}:{}:{}",
                param.name,
                param.type_,
                if param.required {
                    "required"
                } else {
                    "optional"
                },
                param.values,
                param.default
            )
        })
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(test)]
mod tests {
    use super::{COMMAND_METADATA, command_metadata};
    use std::collections::HashSet;

    const DISPATCHED_COMMANDS: &[&str] = &[
        "CHGJOB",
        "WRKSYSSTS",
        "WRKACTJOB",
        "WRKUSRJOB",
        "WRKJOB",
        "WRKJOBQ",
        "WRKPOOL",
        "WRKSBS",
        "DSPSBS",
        "L400WRKSBS",
        "L400DSPSBS",
        "L400DSPCUR",
        "L400CTLCUR",
        "L400DSPSER",
        "L400CTLSER",
        "L400CHGBUD",
        "L400DSPBUD",
        "L400CRTRTG",
        "L400DSPRTG",
        "L400DLTRTG",
        "L400REVCLS",
        "L400REVJOBD",
        "L400DSPDEF",
        "L400DLTCLS",
        "L400DLTJOBD",
        "L400DSPLEG",
        "L400RCVLEG",
        "HLDJOB",
        "RLSJOB",
        "ENDJOB",
        "WRKSYSVAL",
        "CHGSYSVAL",
        "L400OPS",
        "DSPLOG",
        "DSPCMD",
        "WRKCMD",
        "CRTCMD",
        "WRKUSRPRF",
        "DSPUSRPRF",
        "CRTUSRPRF",
        "CHGUSRPRF",
        "DLTUSRPRF",
        "WRKSAVF",
        "SAVOBJ",
        "DSPSAVF",
        "RSTOBJ",
        "SAVLIB",
        "RSTLIB",
        "WRKSPLF",
        "WRKOUTQ",
        "CRTOUTQ",
        "DLTOUTQ",
        "L400RNMOUTQ",
        "CHGOBJOWN",
        "DSPSPLF",
        "CPYSPLF",
        "CHGSPLFA",
        "DLTSPLF",
        "PWRDWNSYS",
        "SBMJOB",
        "WRKOBJ",
        "DLTOBJ",
        "CPYOBJ",
        "DSPOBJD",
        "CHGOBJD",
        "DSPOBJAUT",
        "CRTAUTL",
        "DSPAUTL",
        "ADDAUTLE",
        "CHGAUTLE",
        "RMVAUTLE",
        "DLTAUTL",
        "GRTOBJAUT",
        "RVKOBJAUT",
        "CHKOBJAUT",
        "CHKOBJINT",
        "DSPPGM",
        "DSPPOLICY",
        "DSPAUD",
        "CRTLIB",
        "WRKLIB",
        "DSPLIB",
        "DLTLIB",
        "ADDLIBLE",
        "RMVLIBLE",
        "CHGLIBL",
        "DSPLIBL",
        "CHGCURLIB",
        "RNMOBJ",
        "CRTPGM",
        "CRTCMOD",
        "CRTCLMOD",
        "CRTCBLMOD",
        "CRTCLPGM",
        "CRTCBLPGM",
        "CRTRPGPGM",
        "CALL",
        "CRTMNU",
        "DSPMNU",
        "GO",
        "SIGNOFF",
        "STRPDM",
        "STRSEU",
        "STRSQL",
        "RUNSQL",
        "STRCMTCTL",
        "COMMIT",
        "ROLLBACK",
        "WRKMBRPDM",
        "DLTMBR",
        "CPYMBR",
        "CHGMBRD",
        "CRTPF",
        "CRTLF",
        "DSPPFM",
        "CLRPFM",
        "ADDPFM",
        "WRTPFM",
        "CRTDTAQ",
        "SNDDTAQ",
        "RCVDTAQ",
        "DSPDTAQ",
    ];

    #[test]
    fn metadata_covers_all_dispatched_commands() {
        for command in DISPATCHED_COMMANDS {
            assert!(
                command_metadata(command).is_some(),
                "missing command metadata for {command}"
            );
        }
    }

    #[test]
    fn command_metadata_names_are_unique() {
        let mut names = HashSet::new();
        for metadata in COMMAND_METADATA {
            assert!(
                names.insert(metadata.name),
                "duplicate command metadata for {}",
                metadata.name
            );
        }
    }

    #[test]
    fn stable_status_is_not_used_for_sub_operational_commands() {
        for metadata in COMMAND_METADATA {
            assert_ne!(
                metadata.status(),
                "stable",
                "COMMAND_METADATA must use Linux/400 maturity status for {}",
                metadata.name
            );
            if metadata.status() == "operational" {
                assert_eq!(metadata.linux400_level(), "L3");
            }
        }
    }
}
