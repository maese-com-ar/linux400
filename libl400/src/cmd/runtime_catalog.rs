//! Authenticated catalog, source and record parameters. Direct local commands
//! can have different defaults or a different set of supported keywords.
use super::{CommandMetadata, CommandParameter as P};

const fn field(
    name: &'static str,
    values: &'static str,
    required: bool,
    default: &'static str,
) -> P {
    P {
        name,
        type_: "CHAR",
        required,
        values,
        default,
    }
}
const POSITION: P = super::LIBLIST_PARAMS[1];
const CHECK_USER: P = super::CHECK_AUTH_PARAMS[3];
const CHECK_AUTH: P = super::CHECK_AUTH_PARAMS[4];
const LIB_FILTER: P = super::LIB_FILTER_PARAMS[0];
const LIB: P = super::LIB_PARAMS[0];
const FILE: P = super::FILE_PARAMS[0];
const TEXT: P = field("TEXT", "Description", false, "");
const OBJ: P = super::OBJ_AUTH_PARAMS[0];
const KIND: P = P {
    required: true,
    default: "",
    values: "Exact object type such as *FILE, *PGM or *LIB",
    ..super::OBJ_AUTH_PARAMS[2]
};
const MEMBER: P = field("MBR", "Member name or *FIRST", false, "*FIRST");
const MEMBER_DETAIL: P = field("DETAIL", "*DATA,*EDIT", false, "*DATA");
const SOURCE_FILTER: P = field("MBR", "Source member name, prefix* or *ALL", false, "*ALL");
const OBJ_ID: P = P {
    required: true,
    ..super::SELECTED_OBJECT_ID
};
const CONFIRM: P = field("CONFIRM", "*NO,*YES", true, "*NO");
const LIBRARY: P = field("LIB", "Library of an unqualified file", false, "");
const POWER: &[P] = &[
    super::POWER_PARAMS[0],
    P {
        required: false,
        ..CONFIRM
    },
];
const CREATE_COMMAND: &[P] = &[
    P {
        name: "CMD",
        type_: "CHAR",
        required: true,
        values: "LIB/COMMAND",
        default: "",
    },
    super::PGM_PARAMS[0],
    TEXT,
];
const CREATE_PF: &[P] = &[
    FILE,
    LIBRARY,
    super::FILE_CREATE_PARAMS[3],
    super::FILE_CREATE_PARAMS[4],
    field("UNIQUE", "*NO,*YES", false, ""),
    super::FILE_CREATE_PARAMS[9],
    super::FILE_CREATE_PARAMS[10],
    super::FILE_CREATE_PARAMS[11],
];
const CREATE_LF: &[P] = &[
    FILE,
    LIBRARY,
    super::LF_CREATE_PARAMS[2],
    field("SRCLIB", "Library of an unqualified source", false, ""),
    super::LF_CREATE_PARAMS[4],
    super::LF_CREATE_PARAMS[6],
    super::LF_CREATE_PARAMS[7],
];
const WRITE: &[P] = &[
    FILE,
    MEMBER,
    field(
        "VALUES",
        "Quoted JSON object or supply KEY and DATA",
        false,
        "",
    ),
    field("KEY", "Key for a two-column file", false, ""),
    field("DATA", "Data paired with KEY", false, ""),
    field("RRN", "Relative record number for an update", false, ""),
    LIBRARY,
    field(
        "REVISION",
        "Row revision from DSPPFM DETAIL(*EDIT), requires RRN",
        false,
        "",
    ),
];
const GRANT: &[P] = &[
    OBJ,
    KIND,
    super::GRANT_AUTH_PARAMS[6],
    super::GRANT_AUTH_PARAMS[7],
    super::GRANT_AUTH_PARAMS[8],
    super::GRANT_AUTH_PARAMS[3],
    super::AUTH_LIST_DOMAIN,
    super::AUTH_LIST_REV,
];
const REVOKE: &[P] = &[
    OBJ,
    KIND,
    super::REVOKE_AUTH_PARAMS[6],
    super::REVOKE_AUTH_PARAMS[7],
    field(
        "AUT",
        "Use *ALL for an explicit entry. Omit for a list.",
        false,
        "",
    ),
    super::REVOKE_AUTH_PARAMS[3],
    super::AUTH_LIST_DOMAIN,
    super::AUTH_LIST_REV,
];

pub(super) fn project(mut m: CommandMetadata) -> CommandMetadata {
    m.parameters = match m.name {
        "STRPDM" => {
            m.text = "Browse authorized libraries or source files";
            m.authority = "STRPDM and WRKLIB or WRKOBJ *USE";
            &[P {
                name: "LIB",
                type_: "NAME",
                values: "Library name, *CURLIB or *ALL for the library list",
                required: false,
                default: "*ALL",
            }]
        }
        "STRSEU" => {
            m.text = "Open a source member with its current revision";
            m.authority = "STRSEU and file *USE, file *CHANGE to save";
            super::SEU_PARAMS
        }
        "PWRDWNSYS" => {
            m.text = "Review installed power action and confirm on the console";
            m.authority = "Interactive QSECOFR, L400OPS and PWRDWNSYS *ALL";
            POWER
        }
        "RUNSQL" => {
            m.authority = "RUNSQL and STRSQL *USE plus data authority";
            m.parameters
        }
        "CALL" => {
            m.authority = "Program *USE. BRKPT requires program *ALL, source and DSPPGM *USE";
            m.parameters
        }
        "CRTCMD" => {
            m.text = "Bind an application command to a native program in its library";
            m.authority = "Library *CHANGE, CALL and program *USE";
            CREATE_COMMAND
        }
        "CRTLIB" => &[LIB, TEXT],
        "ADDLIBLE" => &[LIB, POSITION],
        "CHGLIBL" => &[P {
            name: "LIBL",
            type_: "LIST",
            required: true,
            values: "One to 250 distinct library names separated by spaces",
            default: "",
        }],
        "WRKLIB" => &[P {
            values: "Name, prefix*, *ALL, *ALLUSR, *CURLIB or *LIBL",
            ..LIB_FILTER
        }],
        "WRKMBRPDM" => &[FILE, SOURCE_FILTER],
        "CHGPFM" => super::MEMBER_CHANGE_PARAMS,
        "CRTPF" => CREATE_PF,
        "CRTLF" => CREATE_LF,
        "DSPPFM" => {
            m.authority = "File *USE. LOCK(*UPDATE) requires *CHANGE and commitment control";
            &[
                FILE,
                MEMBER,
                P {
                    name: "LOCK",
                    type_: "CHAR",
                    required: false,
                    values: "*NONE,*UPDATE",
                    default: "*NONE",
                },
                LIBRARY,
                MEMBER_DETAIL,
            ]
        }
        "WRTPFM" => WRITE,
        "CLRPFM" => &[FILE, MEMBER, CONFIRM, LIBRARY],
        "GRTOBJAUT" => GRANT,
        "RVKOBJAUT" => REVOKE,
        "CHKOBJAUT" => &[
            OBJ,
            KIND,
            CHECK_USER,
            P {
                values: "*USE,*CHANGE,*ALL",
                ..CHECK_AUTH
            },
        ],
        "DSPOBJAUT" => &[OBJ, KIND],
        "DSPLIB" => {
            m.text = "Display authorized objects in a library";
            &[P {
                default: "*CURLIB",
                ..LIB_FILTER
            }]
        }
        "DSPLOG" => {
            m.text = "Display installed system events";
            m.authority = "L400OPS *USE and *AUDIT or interactive QSECOFR with L400OPS *ALL";
            &[]
        }
        "DLTLIB" => {
            m.text = "Delete one reviewed empty library";
            m.authority = "QSYS and library *ALL, current identity and confirmation";
            &[LIB, OBJ_ID, CONFIRM]
        }
        _ => return m,
    };
    m
}
