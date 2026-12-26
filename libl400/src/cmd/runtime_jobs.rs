//! Authenticated scheduler projections; direct legacy definitions stay intact.
use super::{CommandMetadata, CommandParameter, SUBMIT_JOB_PARAMS, command_metadata};

const JOB_TYPE: CommandParameter = CommandParameter {
    name: "TYPE",
    type_: "CHAR",
    required: false,
    default: "",
    values: "*BATCH or *INTERACT. Blank selects batch except JOB(*)",
};
const SESSION: CommandParameter = CommandParameter {
    name: "SESSION",
    type_: "CHAR",
    required: false,
    default: "",
    values: "optional quoted live interactive session ID",
};
const INSPECT: CommandParameter = CommandParameter {
    name: "JOB",
    type_: "CHAR",
    required: false,
    default: "*",
    values: "* for this connection, number or number/user/name",
};
const DETAIL: &[CommandParameter] = &[INSPECT, JOB_TYPE, SESSION];

const ACTIVE: &[CommandParameter] = &[
    CommandParameter {
        name: "SBS",
        type_: "CHAR",
        required: false,
        default: "*ALL",
        values: "*ALL, registered LIB/SBS or a QSYS subsystem",
    },
    CommandParameter {
        name: "USER",
        type_: "CHAR",
        required: false,
        default: "*ALL",
        values: "*ALL, *CURRENT or an authenticated profile",
    },
    CommandParameter {
        name: "JOB",
        type_: "CHAR",
        required: false,
        default: "*ALL",
        values: "*ALL, name, number or number/user/name",
    },
    CommandParameter {
        name: "SEQ",
        type_: "CHAR",
        required: false,
        default: "*JOBNBR",
        values: "*JOBNBR,*JOB,*USER,*SBS,*STATUS,*CPU,*STG",
    },
    CommandParameter {
        name: "OBJID",
        type_: "CHAR",
        required: false,
        default: "",
        values: "optional exact identity of the selected subsystem",
    },
    JOB_TYPE,
];
const NUMBER: CommandParameter = CommandParameter {
    name: "JOB",
    type_: "CHAR",
    required: true,
    values: "durable job number or number/user/name; never a process ID",
    default: "",
};
const JOB: &[CommandParameter] = &[NUMBER];
const CHANGE_PRIORITY: &[CommandParameter] = &[
    NUMBER,
    CommandParameter {
        name: "JOBPTY",
        type_: "DEC",
        required: true,
        values: "1..99; ordinary Queued/Held submission dispatch priority; RUNPTY unchanged; no series/cursor members",
        default: "",
    },
];
const JOB_LOG: &[CommandParameter] = &[
    INSPECT,
    CommandParameter {
        name: "FROM",
        type_: "DEC",
        required: false,
        values: "positive inclusive event sequence 1..18446744073709551615",
        default: "1",
    },
    CommandParameter {
        name: "MAXENT",
        type_: "DEC",
        required: false,
        values: "1..1024 events per response. Interactive pages hold up to 128",
        default: "1024",
    },
    JOB_TYPE,
    SESSION,
];
const QUEUE: CommandParameter = CommandParameter {
    name: "JOBQ",
    type_: "CHAR",
    required: false,
    values: "registered LIB/QUEUE or legacy QSYS queue name",
    default: "QBATCH",
};
const JOBQ: &[CommandParameter] = &[QUEUE];
const QUEUE_ID: CommandParameter = CommandParameter {
    name: "OBJID",
    type_: "CHAR",
    required: false,
    values: "optional reviewed current JOBQ catalog identity; quote exact case; mismatch rejects before effect",
    default: "",
};
const CONTROL_QUEUE: &[CommandParameter] = &[QUEUE, QUEUE_ID];
const MAXIMUM: CommandParameter = CommandParameter {
    name: "MAXACT",
    type_: "DEC",
    required: true,
    values: "positive u32 1..4294967295",
    default: "",
};
const SBS: CommandParameter = CommandParameter {
    name: "SBS",
    type_: "CHAR",
    required: true,
    values: "registered LIB/SBS or legacy QSYS subsystem name",
    default: "",
};
const SUBSYSTEM: &[CommandParameter] = &[SBS];
const CHANGE_QUEUE: &[CommandParameter] = &[QUEUE, MAXIMUM, QUEUE_ID];
const CHANGE_SUBSYSTEM: &[CommandParameter] = &[SBS, MAXIMUM];
const END: &[CommandParameter] = &[
    NUMBER,
    CommandParameter {
        name: "OPTION",
        type_: "CHAR",
        required: false,
        values: "*CNTRLD,*IMMED",
        default: "*CNTRLD",
    },
];
const RECONCILE: &[CommandParameter] = &[
    NUMBER,
    CommandParameter {
        name: "CONFIRM",
        type_: "CHAR",
        required: true,
        values: "*YES,*NO",
        default: "*NO",
    },
];
const fn submit_parameters() -> [CommandParameter; SUBMIT_JOB_PARAMS.len()] {
    let mut result = [SUBMIT_JOB_PARAMS[0]; SUBMIT_JOB_PARAMS.len()];
    let mut at = 0;
    while at < result.len() {
        result[at] = SUBMIT_JOB_PARAMS[at];
        at += 1;
    }
    result[0].values = "CALL PGM(...) to an existing permanent cataloged program";
    result[2].type_ = "CHAR";
    result[2].values = "LIB/QUEUE or legacy QSYS name; blank inherits JOBD queue or QBATCH";
    result[2].default = "";
    result[3].values = "1..99; blank inherits JOBD priority or 50 without JOBD";
    result[3].default = "";
    result
}
const SUBMIT: [CommandParameter; SUBMIT_JOB_PARAMS.len()] = submit_parameters();

pub(super) const CHGJOB: CommandMetadata = CommandMetadata {
    name: "CHGJOB",
    text: "Change an ordinary pending job's dispatch priority, retaining submission order and bounded aging credit",
    authority: "own job or current JOBQ *ALL",
    parameters: CHANGE_PRIORITY,
};
pub(super) const HLDJOBQ: CommandMetadata = CommandMetadata {
    name: "HLDJOBQ",
    text: "Hold durable queue dispatch; existing jobs retain their lifecycle",
    authority: "JOBQ *ALL or *JOBCTL with JOBQ *CHANGE",
    parameters: CONTROL_QUEUE,
};
pub(super) const RLSJOBQ: CommandMetadata = CommandMetadata {
    name: "RLSJOBQ",
    text: "Release durable queue dispatch",
    authority: "JOBQ *ALL or *JOBCTL with JOBQ *CHANGE",
    parameters: CONTROL_QUEUE,
};
pub(super) const CHGJOBQ: CommandMetadata = CommandMetadata {
    name: "CHGJOBQ",
    text: "Change durable queue maximum active jobs",
    authority: "current JOBQ *ALL",
    parameters: CHANGE_QUEUE,
};
pub(super) const STRSBS: CommandMetadata = CommandMetadata {
    name: "STRSBS",
    text: "Enable durable subsystem dispatch",
    authority: "current SBSD *ALL",
    parameters: SUBSYSTEM,
};
pub(super) const ENDSBS: CommandMetadata = CommandMetadata {
    name: "ENDSBS",
    text: "Disable durable subsystem dispatch; existing jobs are preserved",
    authority: "current SBSD *ALL",
    parameters: SUBSYSTEM,
};
pub(super) const CHGSBSD: CommandMetadata = CommandMetadata {
    name: "CHGSBSD",
    text: "Change durable subsystem maximum active jobs",
    authority: "current SBSD *ALL",
    parameters: CHANGE_SUBSYSTEM,
};
pub(super) const RCVJOB: CommandMetadata = CommandMetadata {
    name: "RCVJOB",
    text: "Acknowledge a reviewed interrupted attempt; inspect effects, never replay",
    authority: "current JOBQ *ALL + CONFIRM(*YES)",
    parameters: RECONCILE,
};
pub(super) const DSPJOBLOG: CommandMetadata = CommandMetadata {
    name: "DSPJOBLOG",
    text: "Display authorized durable job output and paged command history",
    authority: "own job or current JOBQ *ALL",
    parameters: JOB_LOG,
};

pub fn runtime_command_metadata(name: &str) -> Option<CommandMetadata> {
    let mut metadata = *command_metadata(name)?;
    match metadata.name {
        "L400DSPSESSIONLOG" => {
            metadata.text = "Discover own histories containing CLASS observations, then inspect a selected session; matching-session ordinal FROM in inventory, event sequence FROM in exact view";
        }
        "WRKSYSSTS" => {
            metadata.text = "Display authenticated runtime configuration and authorized stored job states; host measurements unavailable";
            metadata.authority = "current CMD USE; current queue/subsystem pins and USE; own UID/profile or queue ALL";
        }
        "WRKACTJOB" => {
            metadata.text = "Work with active batch jobs or live interactive connections";
            metadata.authority = "own UID/profile for interactive jobs. Batch requires own job or JOBQ *ALL and selected subsystem *USE";
            metadata.parameters = ACTIVE;
        }
        "WRKJOB" => {
            metadata.text = "Display the current interactive job or one selected job";
            metadata.authority =
                "own UID/profile for interactive jobs. Batch requires own job or current JOBQ *ALL";
            metadata.parameters = DETAIL;
        }
        "DSPJOBLOG" => {
            metadata.text = "Display batch output and history or interactive command observations";
            metadata.authority = "own UID/profile and L400DSPSESSIONLOG *USE for interactive jobs. Batch requires own job or current JOBQ *ALL";
        }
        "HLDJOB" | "RLSJOB" => {
            metadata.text = match metadata.name {
                "HLDJOB" => "Hold an authorized durable job by number",
                _ => "Release an authorized durable job by number",
            };
            metadata.authority = "own job or current JOBQ *ALL";
            metadata.parameters = JOB;
        }
        "ENDJOB" => {
            metadata.text = "End an authorized durable job by number";
            metadata.authority = "own job or current JOBQ *ALL";
            metadata.parameters = END;
        }
        "WRKJOBQ" => {
            metadata.text = "Display registered durable queue dispatch configuration";
            metadata.authority = "current JOBQ *USE";
            metadata.parameters = JOBQ;
        }
        "SBMJOB" => {
            metadata.text = "Submit an existing cataloged CALL program durably; blank queue and priority inherit JOBD";
            metadata.parameters = &SUBMIT;
        }
        _ => {}
    }
    Some(super::runtime_catalog::project(metadata))
}
pub fn runtime_command_examples(name: &str) -> &'static [&'static str] {
    match name.trim().to_ascii_uppercase().as_str() {
        "CRTPF" => &["CRTPF FILE(APP/ORDERS) FIELDS(ID:INT,NAME:CHAR:32) KEY(ID)"],
        "STRSQL" => &["STRSQL SELECT * FROM app.orders"],
        "CHGJOB" => &["CHGJOB JOB(1) JOBPTY(10)"],
        "WRKACTJOB" => &[
            "WRKACTJOB",
            "WRKACTJOB SBS(QBATCHSBS) USER(*CURRENT) SEQ(*CPU)",
            "WRKACTJOB TYPE(*INTERACT) USER(*CURRENT) SEQ(*STATUS)",
        ],
        "WRKJOB" => &["WRKJOB JOB(1)", "WRKJOB JOB(*)"],
        "HLDJOB" => &["HLDJOB JOB(1)"],
        "RLSJOB" => &["RLSJOB JOB(1)"],
        "ENDJOB" => &["ENDJOB JOB(1) OPTION(*CNTRLD)"],
        "WRKJOBQ" => &["WRKJOBQ JOBQ(QBATCH)"],
        "HLDJOBQ" => &["HLDJOBQ JOBQ(QBATCH)"],
        "RLSJOBQ" => &["RLSJOBQ JOBQ(QBATCH)"],
        "CHGJOBQ" => &["CHGJOBQ JOBQ(QBATCH) MAXACT(1)"],
        "STRSBS" => &["STRSBS SBS(QBATCHSBS)"],
        "ENDSBS" => &["ENDSBS SBS(QBATCHSBS)"],
        "CHGSBSD" => &["CHGSBSD SBS(QBATCHSBS) MAXACT(1)"],
        "RCVJOB" => &["RCVJOB JOB(1) CONFIRM(*YES)"],
        "L400DSPSESSIONLOG" => &[
            "L400DSPSESSIONLOG SESSION(*ALL) CLASS(*ERROR)",
            "L400DSPSESSIONLOG SESSION(*ALL) CLASS(*PENDING) FROM(1)",
            "L400DSPSESSIONLOG SESSION(*CURRENT) CLASS(*ERROR)",
        ],
        "DSPJOBLOG" => &[
            "DSPJOBLOG JOB(1)",
            "DSPJOBLOG JOB(*) FROM(1) MAXENT(32)",
            "DSPJOBLOG JOB(1) FROM(1025) MAXENT(128)",
        ],
        "SBMJOB" => &["SBMJOB CMD(CALL PGM(QGPL/MYPGM)) JOB(MYJOB)"],
        other => {
            let examples = command_metadata(other).map_or(&[][..], CommandMetadata::examples);
            if examples.is_empty() {
                super::runtime_examples::additional(other)
            } else {
                examples
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn queue_controls_share_optional_reviewed_identity_without_changing_defaults() {
        for name in ["HLDJOBQ", "RLSJOBQ", "CHGJOBQ"] {
            let metadata = super::runtime_command_metadata(name).unwrap();
            let identity = metadata
                .parameters
                .iter()
                .find(|p| p.name == "OBJID")
                .unwrap();
            assert!(!identity.required && identity.default.is_empty());
            assert_eq!(metadata.parameters[0].default, "QBATCH");
        }
        assert_eq!(
            super::runtime_command_metadata("WRKJOBQ")
                .unwrap()
                .parameters
                .len(),
            1
        );
    }
    #[test]
    fn pending_priority_command_uses_the_shared_scheduler_contract() {
        let metadata = super::runtime_command_metadata("CHGJOB")
            .expect("pending job priority command missing");
        assert_eq!(
            metadata
                .parameters
                .iter()
                .map(|p| p.name)
                .collect::<Vec<_>>(),
            ["JOB", "JOBPTY"]
        );
        assert!(
            metadata
                .parameters
                .iter()
                .all(|p| p.required && p.default.is_empty())
        );
        assert!(metadata.parameters[0].values.contains("never a process ID"));
        assert!(metadata.parameters[1].values.contains("1..99"));
        assert_eq!(metadata.linux400_level(), "L2");
    }

    use super::*;
    #[test]
    fn runtime_identity_and_submit_defaults_do_not_change_legacy_contracts() {
        assert!(
            command_metadata("WRKACTJOB")
                .unwrap()
                .parameter_names()
                .contains(&"PID")
        );
        assert_eq!(
            runtime_command_metadata("WRKACTJOB")
                .unwrap()
                .parameter_names(),
            ["SBS", "USER", "JOB", "SEQ", "OBJID", "TYPE"]
        );
        assert!(
            command_metadata("ENDJOB")
                .unwrap()
                .parameter_names()
                .contains(&"CONFIRM")
        );
        let runtime = runtime_command_metadata("ENDJOB").unwrap();
        assert_eq!(runtime.parameter_names(), ["JOB", "OPTION"]);
        assert!(runtime.parameters[0].required);
        assert_eq!(runtime.parameters[0].type_, "CHAR");
        assert_eq!(runtime.parameters[1].default, "*CNTRLD");
        assert!(command_metadata("ENDJOB").unwrap().examples()[0].contains("PID("));
        assert!(!runtime_command_examples("ENDJOB")[0].contains("PID("));
        let submit = runtime_command_metadata("SBMJOB").unwrap();
        for (name, legacy) in [("JOBQ", "QBATCH"), ("JOBPTY", "50")] {
            assert_eq!(
                command_metadata("SBMJOB")
                    .unwrap()
                    .parameters
                    .iter()
                    .find(|p| p.name == name)
                    .unwrap()
                    .default,
                legacy
            );
            assert_eq!(
                submit
                    .parameters
                    .iter()
                    .find(|p| p.name == name)
                    .unwrap()
                    .default,
                ""
            );
        }
        let invoke = runtime_command_metadata("CALL").unwrap();
        assert_eq!(command_metadata("CALL").unwrap().authority, "*USE");
        assert_eq!(
            invoke.parameter_names(),
            ["PGM", "PARM", "DSPMODE", "BRKPT"]
        );
        assert!(invoke.authority.contains("BRKPT requires program *ALL"));
        assert_eq!(
            runtime_command_metadata("DSPPGM"),
            command_metadata("DSPPGM").copied()
        );
        assert!(runtime_command_metadata("UNKNOWNL400COMMAND").is_none());
    }
}
